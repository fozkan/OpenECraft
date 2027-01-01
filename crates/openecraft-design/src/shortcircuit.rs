//! Short-circuit currents and protection coordination of the mains (IEC 60909-0,
//! IEC 60364-4-41, -4-43) for radial networks: the source from the short-circuit
//! currents at the supply point or from the transformer and the network upstream,
//! the cables from the supply to each protective device and on to the end of its
//! circuit, the contribution of asynchronous motors. Checked are the highest
//! short-circuit current and its peak at each device against the breaking and making
//! capacity (or the back-up protection of the device upstream), the lowest fault
//! current at the end of its circuit against the disconnection time of table 41.1
//! (second fault in IT systems), the energy let through against the short-circuit
//! withstand of the cables (k²S²) and the selectivity of each device with the one
//! upstream: from the manufacturer's tables, the pre-arcing energy of fuses or the
//! time-current curves. A check that lacks data (a breaking or making capacity, the
//! let-through energy, the length or cross-section of a cable) is not verified, which is an
//! error; the defaults a result rests on are listed as assumptions.

use openecraft_i18n::{tr, tr_const};
use crate::electrical::{circuits, Circuit, Coordination, Earthing, Feed, Supply};
use crate::model::*;
use crate::netlist::{Connection, Netlist};
use crate::parts::FnKind;
use crate::protection::{Protection, NO_TRIP};
use crate::issue::{Issue, IssueText, Severity, Verdict};
use std::collections::{BTreeMap, BTreeSet, HashMap};

mod cables;

/// Voltage factors of IEC 60909-0 for low voltage (tolerance ±10 %).
pub const C_MAX: f32 = 1.1;
pub const C_MIN: f32 = 0.95;
/// Highest permitted touch voltage, V AC (IEC 60364-4-41, 411.5.3).
const TOUCH_VOLTAGE: f32 = 50.0;
/// Reactance of a conductor, Ω/m.
const X_CABLE: f32 = 0.08e-3;
/// Locked-rotor to rated current and peak factor of low-voltage motors
/// (IEC 60909-0, 3.8.2: ILR / IrM = 5, RM / XM = 0.42).
const MOTOR_ILR: f32 = 5.0;
const KAPPA_MOTOR: f32 = 1.3;

/// Factor n = Icm / Icu of a circuit breaker by its breaking capacity, kA (IEC 60947-2, table 2): the lowest
/// making capacity the standard asks for, and the peak factor at the power factor that belongs to the current.
/// The values are from memory: a person has to compare them with the standard.
pub fn making_factor(ka: f32) -> f32 {
    match ka {
        x if x <= 6.0 => 1.5,
        x if x <= 10.0 => 1.7,
        x if x <= 20.0 => 2.0,
        x if x <= 50.0 => 2.1,
        _ => 2.2,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Z {
    r: f32,
    x: f32,
}

impl Z {
    fn abs(self) -> f32 {
        self.r.hypot(self.x)
    }

    fn add(self, o: Z) -> Z {
        Z { r: self.r + o.r, x: self.x + o.x }
    }

    fn scale(self, f: f32) -> Z {
        Z { r: self.r * f, x: self.x * f }
    }

    /// Impedance of magnitude `abs` with this R/X.
    fn with_rx(abs: f32, rx: f32) -> Z {
        let x = abs / (1.0 + rx * rx).sqrt();
        Z { r: x * rx, x }
    }

    /// Peak factor κ (IEC 60909-0, equation 55).
    fn kappa(self) -> f32 {
        if self.x <= 0.0 {
            return 1.02;
        }
        1.02 + 0.98 * (-3.0 * self.r / self.x).exp()
    }
}

/// Impedances of the supply at the incoming terminals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// Positive-sequence impedance (highest short-circuit current), Ω.
    z: Z,
    /// Line-to-PE loop impedance (lowest fault current), Ω.
    z_loop: Z,
    /// Highest three-phase short-circuit current, A.
    pub ik3: f32,
    /// Lowest line-to-PE fault current, A.
    pub ik1: f32,
}

impl Source {
    pub fn of(s: &Supply) -> Source {
        let (z, z_loop) = match &s.transformer {
            Some(t) if t.power > 0.0 && t.uk > 0.0 => {
                let un2 = s.voltage * s.voltage;
                let zq = if t.network > 0.0 { C_MAX * un2 / (t.network * 1e6) } else { 0.0 };
                let zq = Z { r: 0.0995 * zq, x: 0.995 * zq };
                let sr = t.power * 1000.0;
                let zt = t.uk / 100.0 * un2 / sr;
                let rt = (t.load_losses() * un2 / (sr * sr)).min(zt);
                let zt = Z { r: rt, x: (zt * zt - rt * rt).max(0.0).sqrt() };
                // Correction factor of the transformer (equation 12a).
                let kt = 0.95 * C_MAX / (1.0 + 0.6 * zt.x / (un2 / sr));
                // Zero sequence of a Dyn transformer about its positive sequence; the
                // network upstream has none.
                (zq.add(zt.scale(kt)), zq.add(zt).scale(2.0).add(zt).scale(1.0 / 3.0))
            }
            _ => {
                let rx = if s.rx > 0.0 { s.rx } else { 0.1 };
                let z = Z::with_rx(C_MAX * s.voltage / (3f32.sqrt() * s.ik_max.max(0.01) * 1000.0), rx);
                (z, if s.ik_min > 0.0 { Z::with_rx(C_MIN * s.u0() / (s.ik_min * 1000.0), rx) } else { z.scale(2.0) })
            }
        };
        let ik3 = match &s.transformer {
            Some(t) if t.power > 0.0 && t.uk > 0.0 => C_MAX * s.voltage / (3f32.sqrt() * z.abs()),
            _ => s.ik_max.max(0.01) * 1000.0,
        };
        Source { z, z_loop, ik3, ik1: C_MIN * s.u0() / z_loop.abs() }
    }
}

/// The short-circuit currents at a point of the mains, A.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Highest three-phase short-circuit current.
    pub ik_max: f32,
    /// Its peak (κ from R/X).
    pub ip: f32,
    /// Lowest line-to-PE fault current.
    pub ik_min: f32,
}

impl Source {
    /// The currents behind a cable of `length` m and `mm2` from the supply point, its
    /// protective conductor of the same cross-section (TN and TT systems); at the
    /// supply point itself without a length. The highest current with the conductors
    /// at 20 °C, the lowest with them at operating temperature, as [`faults`] has them.
    pub fn behind(&self, s: &Supply, conditions: &crate::electrical::Conditions, length: f32, mm2: f32) -> Point {
        let run = Run { per_mm2: length.max(0.0) / mm2.max(1e-3), length: length.max(0.0) };
        let z = self.z.add(run.z(conditions.material.rho20()));
        let ik_max = self.ik3 * self.z.abs() / z.abs();
        let cable_loop = run.z(conditions.rho_hot()).scale(2.0);
        Point { ik_max, ip: 2f32.sqrt() * z.kappa() * ik_max, ik_min: C_MIN * s.u0() / self.z_loop.add(cable_loop).abs() }
    }
}

/// Longest disconnection time of a final circuit (IEC 60364-4-41, table 41.1, AC) by
/// the line-to-earth voltage.
pub fn final_disconnection(u0: f32, tt: bool) -> f32 {
    let band = [132.0, 253.0, 440.0].iter().filter(|b| u0 > **b).count();
    if tt {
        [0.3, 0.2, 0.07, 0.04][band]
    } else {
        [0.8, 0.4, 0.2, 0.1][band]
    }
}

/// Short-circuit data of a circuit.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub device: String,
    pub target: (usize, u64),
    pub protection: Protection,
    /// Highest short-circuit current at the device, A.
    pub ik_max: f32,
    /// Peak short-circuit current at the device, A.
    pub ip: f32,
    /// The peak the making capacity is compared with, A: `ip`, but while the R/X of the supply is only the preset
    /// at most the one at the power factor that belongs to `ik_max` ([`making_factor`]).
    pub ip_making: f32,
    /// Part of `ik_max` fed by motors, A.
    pub ik_motors: f32,
    /// Cables from the supply to the device.
    pub feeders: Vec<String>,
    /// Cable at the end of the circuit (highest impedance from the device on, over the cables in series),
    /// empty: none.
    pub cable: String,
    pub cross_section: f32,
    /// Highest short-circuit current at the end of the circuit, A.
    pub ik_max_end: f32,
    /// Lowest fault current at the end of the circuit (line to PE; IT system: the
    /// second fault), A.
    pub ik_min_end: f32,
    /// IT system: the disconnection is checked for the second fault.
    pub second_fault: bool,
    /// The device upstream protects this one where its breaking capacity is too low
    /// (manufacturer's table).
    pub backup: Option<String>,
    /// Longest permitted disconnection time, s.
    pub limit: Option<f32>,
    /// Current that disconnects within the limit, A.
    pub trip_current: f32,
    /// Longest disconnection time at the lowest fault current, s.
    pub time: f32,
    /// The lowest fault current lies beyond the curve of a fuse: it disconnects in
    /// less than `time`, the shortest time of the curve.
    pub beyond_curve: bool,
    /// Rated residual current of a residual current device protecting the circuit, mA.
    pub residual: Option<f32>,
    /// That residual current device, where its rated residual current is assumed.
    pub assumed_rcd: Option<String>,
    /// TT system without a residual current device: the earth fault loop is unknown.
    pub needs_rcd: bool,
    /// TT system with a residual current device: the earth resistance given (`None`: not given) and the highest
    /// one permitted, Ω (IEC 60364-4-41, 411.5.3: RA × IΔn ≤ 50 V).
    pub earth: Option<(Option<f32>, f32)>,
    /// What each cable of the circuit has to withstand.
    pub thermal: Vec<Thermal>,
    /// The cables of the circuit and of the way to it of which the drawing does not tell how they lie to
    /// the others (in parallel or in a ring): the currents behind them are not known.
    pub unordered: Vec<String>,
    /// The part states no tripping characteristic: C is assumed.
    pub assumed_characteristic: bool,
    /// The devices upstream without protection data: the way from the supply is not known.
    pub unknown_upstream: Vec<String>,
    /// The cables of the circuit and of the way to it that lack data for the calculation.
    pub cables_without_data: Vec<CableGap>,
}

/// The energy a protective device lets through into a cable, and what the cable withstands.
#[derive(Clone, Debug, PartialEq)]
pub struct Thermal {
    /// Its tag; empty: the wires of this cross-section that rely on an overload relay behind them
    /// ([`crate::sizing::relay_wires`]).
    pub cable: String,
    pub mm2: f32,
    /// Energy let through, A²s: the higher one of the highest fault current at the start of the cable and
    /// the lowest at its end.
    pub energy: Option<f32>,
    /// k²S², A²s.
    pub withstands: f32,
    /// `energy` covers both currents; without it only a failure is certain.
    pub complete: bool,
}

impl Thermal {
    /// The cable withstands the energy (`None`: no data).
    pub fn verdict(&self) -> Option<bool> {
        match self.energy {
            Some(e) if e > self.withstands => Some(false),
            Some(_) if self.complete => Some(true),
            _ => None,
        }
    }
}

/// A cable that lacks data for the short-circuit calculation.
#[derive(Clone, Debug, PartialEq)]
pub struct CableGap {
    pub cable: String,
    /// The length is missing.
    pub length: bool,
    /// The cross-section is missing or cannot be read.
    pub cross_section: bool,
}

impl Fault {
    /// Breaking capacity at least the short-circuit current, or back-up protection
    /// by the device upstream (`None`: no data).
    pub fn breaks(&self) -> Option<bool> {
        if self.backup.is_some() {
            return Some(true);
        }
        self.protection.breaking.map(|b| b * 1000.0 + 0.5 >= self.ik_max)
    }

    /// Making capacity at least the peak short-circuit current (`None`: no data).
    pub fn makes(&self) -> Option<bool> {
        if self.backup.is_some() {
            return Some(true);
        }
        self.making().map(|m| m * 1000.0 + 0.5 >= self.ip_making)
    }

    /// Making capacity, kA: as the part states it, else the lowest one the standard asks for at its breaking
    /// capacity ([`making_factor`]). None for a fuse, which closes on no fault.
    pub fn making(&self) -> Option<f32> {
        let derived = || self.protection.breaking.filter(|_| !self.protection.characteristic.is_fuse()).map(|b| b * making_factor(b));
        self.protection.making.or_else(derived)
    }

    /// Disconnects in time with the data there is ([`Fault::disconnection`]).
    pub fn disconnects(&self) -> bool {
        !self.needs_rcd && self.earth.is_none_or(|(ra, max)| ra.is_none_or(|ra| ra <= max)) && (self.limit.is_none() || self.residual.is_some() || self.limit.is_some_and(|l| self.time <= l))
    }

    /// Disconnects in time (`None`: a cable lacks data; the impedance it adds only lowers the current).
    pub fn disconnection(&self) -> Option<bool> {
        let earth = self.earth.is_none_or(|e| e.0.is_some());
        let known = earth && (self.residual.is_some() || self.current_known());
        if self.disconnects() { known.then_some(true) } else { Some(false) }
    }

    /// No cable or device on the way of the fault current lacks data: the lowest one is not lower than calculated.
    fn current_known(&self) -> bool {
        self.cables_without_data.is_empty() && self.unknown_upstream.is_empty() && self.unordered.is_empty()
    }

    /// Every cable withstands the energy let through (`None`: no data, or no cable).
    pub fn withstands(&self) -> Option<bool> {
        let all: Vec<Option<bool>> = self.thermal.iter().map(Thermal::verdict).collect();
        if all.contains(&Some(false)) {
            return Some(false);
        }
        (!all.is_empty() && !all.contains(&None) && self.unordered.is_empty()).then_some(true)
    }

    /// The cable that withstands the least of what it has to.
    pub fn weakest(&self) -> Option<&Thermal> {
        let load = |t: &Thermal| t.energy.map_or(-1.0, |e| e / t.withstands);
        self.thermal.iter().max_by(|a, b| load(a).total_cmp(&load(b)))
    }

    /// The data the checks need and nobody gave.
    pub fn missing(&self) -> Vec<IssueText> {
        let mut out = Vec::new();
        if self.breaks().is_none() {
            out.push(IssueText::new(tr_const!("{}: not verified, breaking capacity missing"), &[&self.device]));
        }
        // One finding for the device, with all its cables.
        let open = || self.thermal.iter().filter(|t| t.verdict().is_none());
        let cables: Vec<&str> = open().map(|t| t.cable.as_str()).filter(|c| !c.is_empty()).collect();
        if !cables.is_empty() {
            out.push(IssueText::new(tr_const!("{}: not verified, let-through energy for cable {} missing"), &[&self.device, &cables.join(", ")]));
        }
        let wires: Vec<String> = open().filter(|t| t.cable.is_empty()).map(|t| t.mm2.to_string()).collect();
        if !wires.is_empty() {
            out.push(IssueText::new(tr_const!("{}: not verified, let-through energy for the wires of {} mm² missing"), &[&self.device, &wires.join(", ")]));
        }
        if !self.unordered.is_empty() {
            out.push(IssueText::new(tr_const!("{}: not verified, the drawing does not tell how cable {} lies to the other cables of the circuit (in parallel or in a ring)"), &[&self.device, &self.unordered.join(", ")]));
        }
        if let Some((None, max)) = self.earth {
            out.push(IssueText::new(tr_const!("{}: not verified, earth resistance RA of the TT system missing, at most {} Ω are permitted"), &[&self.device, &format!("{max:.0}")]));
        }
        for up in &self.unknown_upstream {
            out.push(IssueText::new(tr_const!("{}: not verified, no protection data of {} upstream"), &[&self.device, up]));
        }
        for c in &self.cables_without_data {
            if c.length {
                out.push(IssueText::new(tr_const!("{}: not verified, length of cable {} missing"), &[&self.device, &c.cable]));
            }
            if c.cross_section {
                out.push(IssueText::new(tr_const!("{}: not verified, cross-section of cable {} missing or unreadable"), &[&self.device, &c.cable]));
            }
        }
        out
    }

    /// The defaults the result rests on.
    pub fn assumptions(&self) -> Vec<IssueText> {
        let mut out = Vec::new();
        if self.assumed_characteristic {
            out.push(IssueText::new(tr_const!("{}: characteristic C assumed, its part states none"), &[&self.device]));
        }
        if let (None, None, Some(b), Some(m)) = (&self.backup, self.protection.making, self.protection.breaking, self.making()) {
            out.push(IssueText::new(tr_const!("{}: making capacity {} kA assumed from its breaking capacity {} kA with the factor {} of IEC 60947-2"), &[&self.device, &format!("{m:.1}"), &b, &making_factor(b)]));
        }
        if crate::parts::is_invented(&self.protection.part) {
            out.push(IssueText::new(tr_const!("{}: calculated with the example values of the invented part {}"), &[&self.device, &self.protection.part]));
        }
        if let Some(rcd) = &self.assumed_rcd {
            out.push(IssueText::new(tr_const!("{}: rated residual current 30 mA assumed, its data states none"), &[rcd]));
        }
        out
    }

    pub fn verdict(&self) -> Verdict {
        let checks = [self.breaks(), self.makes(), self.disconnection(), self.withstands()];
        Verdict::of(checks.contains(&Some(false)), !self.missing().is_empty())
    }
}

/// The supply is described by a short-circuit current that is still the one a new project has.
pub fn supply_assumed(prj: &Project) -> bool {
    let s = &prj.electrical.supply;
    s.transformer.is_none() && s.ik_max == Supply::default().ik_max
}

/// What the results of the whole project rest on and nobody stated: the data of the supply and, with
/// `cables`, the protective conductors of the cables.
pub fn assumptions(prj: &Project, cables: bool) -> Vec<IssueText> {
    let s = &prj.electrical.supply;
    let mut out = Vec::new();
    if supply_assumed(prj) {
        out.push(IssueText::new(tr_const!("Short-circuit current at the supply point: the preset {} kA is assumed"), &[&s.ik_max]));
    }
    if s.transformer.is_none() {
        if s.rx <= 0.0 || s.rx == Supply::default().rx {
            out.push(IssueText::new(tr_const!("R/X of the supply: the preset {} is assumed"), &[&Supply::default().rx]));
        }
        if s.ik_min <= 0.0 {
            out.push(IssueText::new(tr_const!("Lowest fault current at the supply point: not given, derived from the highest one with twice its impedance"), &[]));
        }
    }
    if cables {
        out.push(IssueText::new(tr_const!("Protective conductors of the cables: assumed as thick as the phase conductors"), &[]));
    }
    out
}

/// Cable runs in series: Σ length / mm² and Σ length, m.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Run {
    per_mm2: f32,
    length: f32,
}

impl Run {
    fn of(cb: &Cable, mm2: f32) -> Run {
        Run { per_mm2: cb.length / mm2, length: cb.length }
    }

    fn add(self, o: Run) -> Run {
        Run { per_mm2: self.per_mm2 + o.per_mm2, length: self.length + o.length }
    }

    /// Impedance of one conductor at the resistivity `rho`.
    fn z(self, rho: f32) -> Z {
        Z { r: rho * self.per_mm2, x: X_CABLE * self.length }
    }
}

/// Cables with a core on one of the nets, sorted by their tag: also those only a wire names, where the
/// drawing does not tell which connection it belongs to.
fn all_cables_at<'a>(prj: &'a Project, nl: &Netlist, conns: &[Connection], nets: &BTreeSet<usize>) -> Vec<&'a Cable> {
    // Goes through all connections, for each circuit: none once the check that asks is cancelled.
    if crate::cancel::cancelled() {
        return Vec::new();
    }
    let mut tags: Vec<&str> = conns
        .iter()
        .filter(|k| !k.cable.is_empty())
        .filter(|k| [k.a, k.b].iter().any(|p| nl.pin_net.get(&(prj.pages[p.page].symbols[p.sym].id, p.pin)).is_some_and(|n| nets.contains(n))))
        .map(|k| k.cable.as_str())
        .collect();
    let wires = prj.pages.iter().flat_map(|p| &p.wires).filter(|w| !w.cable.is_empty());
    tags.extend(wires.filter(|w| nl.wire_net.get(&w.id).is_some_and(|n| nets.contains(n))).map(|w| w.cable.as_str()));
    tags.sort();
    tags.dedup();
    tags.into_iter().filter_map(|t| prj.cable(t)).collect()
}

/// The cables with a length and a cross-section (mm²).
fn with_data<'a>(cables: &[&'a Cable]) -> Vec<(&'a Cable, f32)> {
    cables.iter().filter_map(|&cb| crate::production::cross_section_mm2(&cb.cross_section).filter(|a| *a > 0.0 && cb.length > 0.0).map(|a| (cb, a))).collect()
}

/// What a cable lacks for the calculation, `None`: nothing.
fn gap(cb: &Cable) -> Option<CableGap> {
    let g = CableGap { cable: cb.tag.clone(), length: cb.length <= 0.0, cross_section: crate::production::cross_section_mm2(&cb.cross_section).is_none() };
    (g.length || g.cross_section).then_some(g)
}

/// A cable behind a protective device.
struct Behind<'a> {
    cable: &'a Cable,
    mm2: f32,
    /// The cables between the device and its start.
    before: Run,
}

impl Behind<'_> {
    /// The way from the device to its end.
    fn to_end(&self) -> Run {
        self.before.add(Run::of(self.cable, self.mm2))
    }
}

/// The way from the supply to a protective device and the cables of its circuit.
#[derive(Default)]
struct Way<'a> {
    run: Run,
    /// The cables from the supply to the device with their cross-section and the circuit they belong to.
    feeders: Vec<(&'a Cable, f32, usize)>,
    /// The cables of the circuit behind the device.
    behind: Vec<Behind<'a>>,
    /// The cables of both that lack data.
    gaps: Vec<CableGap>,
    /// The cables of both of which it is not known how they lie to the others ([`cables`]).
    unordered: Vec<String>,
}

/// The cables from the supply to each protective device and those behind it, added up where they lie
/// in series.
fn ways<'a>(prj: &'a Project, nl: &Netlist, conns: &[Connection], cs: &[Circuit]) -> Vec<Way<'a>> {
    let all: Vec<Vec<&Cable>> = cs.iter().map(|c| all_cables_at(prj, nl, conns, &c.nets)).collect();
    let orders = cables::Orders::new(prj, nl, conns, cs);
    let orders: Vec<cables::Order> = cs.iter().zip(&all).map(|(c, all)| if all.is_empty() { cables::Order::default() } else { orders.of(&c.device) }).collect();
    let index: HashMap<&str, usize> = prj.cables.iter().enumerate().rev().map(|(i, c)| (c.tag.as_str(), i)).collect();
    let lies = |circuit: usize, cb: &Cable| index.get(cb.tag.as_str()).and_then(|i| orders[circuit].cables.get(i)).and_then(Option::as_ref);
    let run = |on: &BTreeSet<usize>| with_data(&on.iter().map(|&c| &prj.cables[c]).collect::<Vec<_>>()).iter().fold(Run::default(), |sum, (cb, mm2)| sum.add(Run::of(cb, *mm2)));
    (0..cs.len())
        .map(|i| {
            let mut way = Way { gaps: all[i].iter().filter_map(|cb| gap(cb)).collect(), ..Default::default() };
            for (cable, mm2) in with_data(&all[i]) {
                match lies(i, cable) {
                    Some(before) => way.behind.push(Behind { cable, mm2, before: run(before) }),
                    None => way.unordered.push(cable.tag.clone()),
                }
            }
            let (mut at, mut depth) = (i, 0);
            while let (Some(up), true) = (cs[at].parent, depth < cs.len()) {
                match orders[up].circuits.get(&at) {
                    Some(Some(on)) => {
                        let mut on: Vec<&Cable> = on.iter().map(|&c| &prj.cables[c]).collect();
                        // The first one from the device has the fewest before it.
                        on.sort_by_key(|cb| lies(up, cb).map_or(0, BTreeSet::len));
                        for (k, (cb, mm2)) in with_data(&on).into_iter().enumerate() {
                            way.run = way.run.add(Run::of(cb, mm2));
                            way.feeders.insert(k, (cb, mm2, up));
                        }
                        for g in on.iter().filter_map(|cb| gap(cb)) {
                            if !way.gaps.contains(&g) {
                                way.gaps.push(g);
                            }
                        }
                    }
                    _ => {
                        let unknown: Vec<&&Cable> = all[up].iter().filter(|cb| lies(up, cb).is_none()).collect();
                        let named = if unknown.is_empty() { all[up].iter().collect() } else { unknown };
                        way.unordered.extend(named.into_iter().map(|cb| cb.tag.clone()));
                    }
                }
                at = up;
                depth += 1;
            }
            way.unordered.sort();
            way.unordered.dedup();
            way
        })
        .collect()
}

/// A cable on the way from the supply to a protective device: its tag, length (m),
/// cross-section (mm²), the protective device upstream feeding through it and the
/// number of phases it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct FeederCable {
    pub tag: String,
    pub length: f32,
    pub mm2: f32,
    pub device: String,
    pub phases: usize,
}

/// Reactance of a cable per metre, Ω (IEC 60909: 0.08 mΩ/m).
pub const CABLE_REACTANCE: f32 = X_CABLE;

/// The cables from the supply to each protective device of the mains (by its tag),
/// the one nearest the supply first.
pub fn feeder_cables(prj: &Project, nl: &Netlist, conns: &[Connection]) -> std::collections::HashMap<String, Vec<FeederCable>> {
    let cs = circuits(prj, nl);
    let feeder = |&(cb, mm2, up): &(&Cable, f32, usize)| FeederCable { tag: cb.tag.clone(), length: cb.length, mm2, device: cs[up].device.clone(), phases: cs[up].phases.len() };
    ways(prj, nl, conns, &cs).iter().zip(&cs).map(|(way, c)| (c.device.clone(), way.feeders.iter().map(feeder).collect())).collect()
}

/// Locked-rotor current of a motor (`Locked rotor current: 7.2 x In`, or in A: in proportion
/// to the rated current of its part, which the device may have another one than).
fn locked_rotor(prj: &Project, tag: &str, rated: f32) -> f32 {
    crate::sizing::device_parts(prj, tag)
        .iter()
        .find_map(|p| {
            let v = p.tech_value("Locked rotor current")?;
            let of_part = crate::protection::stated_current(p).unwrap_or(rated);
            crate::electrical::value_with_unit(v, "A").filter(|a| *a > of_part).map(|a| a * rated / of_part).or_else(|| first_value(v).map(|m| m * rated))
        })
        .unwrap_or(MOTOR_ILR * rated)
}

fn first_value(text: &str) -> Option<f32> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    text[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect::<String>().replace(',', ".").parse().ok()
}

/// Short-circuit current fed by the asynchronous motors on the mains (IEC 60909-0,
/// 3.8.2: neglected up to 1 % of the current from the supply), A.
fn motor_current(prj: &Project, nl: &Netlist, ik3: f32) -> f32 {
    if !prj.electrical.supply.motors {
        return 0.0;
    }
    let motors: Vec<(f32, f32)> = crate::loads::calculate(prj, nl)
        .loads
        .iter()
        .filter(|l| matches!(l.kind, FnKind::Motor3 | FnKind::SoftStarter))
        .map(|l| (l.current, locked_rotor(prj, &l.device, l.current)))
        .collect();
    let rated: f32 = motors.iter().map(|m| m.0).sum();
    if rated <= 0.01 * ik3 {
        return 0.0;
    }
    C_MAX * motors.iter().map(|m| m.1).sum::<f32>()
}

/// Entry of the manufacturer's tables for two devices.
pub fn coordination<'a>(table: &'a [Coordination], up: &Protection, down: &Protection) -> Option<&'a Coordination> {
    (!up.part.is_empty() && !down.part.is_empty()).then(|| table.iter().find(|c| c.upstream.trim() == up.part && c.downstream.trim() == down.part)).flatten()
}

/// Short-circuit data of every circuit of the mains.
pub fn faults(prj: &Project, nl: &Netlist, conns: &[Connection]) -> Vec<Fault> {
    calculate(prj, nl, conns).0
}

/// [`faults`] and the protective devices of the mains whose parts give no protection data, for
/// which nothing can be calculated.
pub fn calculate(prj: &Project, nl: &Netlist, conns: &[Connection]) -> (Vec<Fault>, Vec<Feed>) {
    let el = &prj.electrical;
    let s = &el.supply;
    let limits = crate::rules::limits(prj);
    let src = Source::of(s);
    let rho20 = el.conditions.material.rho20();
    let rho_hot = el.conditions.rho_hot();
    let k = el.conditions.k();
    let motors = motor_current(prj, nl, src.ik3);
    let rx_preset = s.transformer.is_none() && (s.rx <= 0.0 || s.rx == Supply::default().rx);
    let (feeds, cs) = crate::electrical::network(prj, nl);
    let known: BTreeSet<&str> = cs.iter().map(|c| c.device.as_str()).collect();
    let unknown = |f: &Feed| !known.contains(f.device.as_str()) && !crate::sizing::isolates_only(prj, &f.device);
    // The devices without data upstream of a device, where a cable of the way is left out with them.
    let unknown_upstream = |device: &str| {
        let (mut out, mut cable, mut seen) = (Vec::new(), false, BTreeSet::new());
        let mut at = feeds.iter().position(|f| f.device == device);
        while let Some(f) = at.filter(|i| seen.insert(*i)).map(|i| &feeds[i]) {
            let up = f.parent.map(|p| &feeds[p]);
            if unknown(f) || up.is_some_and(unknown) {
                cable |= !all_cables_at(prj, nl, conns, &f.line).is_empty();
            }
            out.extend(up.filter(|u| unknown(u)).map(|u| u.device.clone()));
            at = f.parent;
        }
        if cable { out } else { Vec::new() }
    };
    let ways = ways(prj, nl, conns, &cs);
    let ik_at = |z: Z| src.ik3 * src.z.abs() / z.abs();
    let faults = cs
        .iter()
        .zip(&ways)
        .map(|(c, way)| {
            let feed = way.run;
            let end = way.behind.iter().max_by(|a, b| a.to_end().per_mm2.total_cmp(&b.to_end().per_mm2));
            let (cable, mm2) = end.map(|b| (b.cable.tag.clone(), b.mm2)).unwrap_or_default();
            let end_run = end.map(Behind::to_end).unwrap_or_default();
            let z_device = src.z.add(feed.z(rho20));
            let from_supply = ik_at(z_device);
            let ik_max = from_supply + motors;
            let ip = 2f32.sqrt() * (z_device.kappa() * from_supply + KAPPA_MOTOR * motors);
            let ik_max_end = ik_at(z_device.add(end_run.z(rho20))) + motors;
            // Phase and protective conductor of the cables (same cross-section).
            let second_fault = s.earthing == Earthing::It;
            let ik_min_at = |behind: Run| {
                let cable_loop = feed.add(behind).z(rho_hot).scale(2.0);
                if second_fault {
                    // Two faults on different phases in circuits alike (411.6.4).
                    let u = if s.neutral { s.u0() } else { s.voltage };
                    C_MIN * u / cable_loop.add(src.z).scale(2.0).abs()
                } else {
                    C_MIN * s.u0() / src.z_loop.add(cable_loop).abs()
                }
            };
            let ik_min_end = ik_min_at(end_run);
            let tt = s.earthing == Earthing::Tt;
            let limit = if c.is_final() {
                limits.disconnect_final.min(final_disconnection(s.u0(), tt))
            } else if tt {
                limits.disconnect_distribution.min(1.0)
            } else {
                limits.disconnect_distribution
            };
            let p = &c.protection;
            let trip_current = p.current_for(limit);
            let time = p.trip_time(ik_min_end).1;
            // Each cable must withstand what the device lets through at the highest fault current, that at
            // its start, and at the lowest, that at its end. At the lowest current a device that does not
            // trip leaves the fault to the residual current device, or it fails the disconnection.
            let load = |cable: &str, mm2: f32, highest: f32, lowest: f32| {
                let energy = [lowest, highest].iter().filter_map(|&i| p.energy(i)).reduce(f32::max);
                let complete = p.energy(highest).is_some() && (p.energy(lowest).is_some() || p.trip_time(lowest).1 == NO_TRIP);
                Thermal { cable: cable.into(), mm2, energy, withstands: (k * mm2).powi(2), complete }
            };
            let cables = way.behind.iter().map(|b| load(&b.cable.tag, b.mm2, ik_at(z_device.add(b.before.z(rho20))) + motors, ik_min_at(b.to_end())));
            let wires = crate::sizing::relay_wires(prj, nl, conns, &c.nets, p.rated).into_iter().map(|mm2| load("", mm2, ik_max, ik_min_end));
            let thermal: Vec<Thermal> = cables.chain(wires).collect();
            let backup = c
                .parent
                .map(|u| &cs[u])
                .filter(|u| coordination(&el.coordination, &u.protection, p).is_some_and(|x| x.backup * 1000.0 + 0.5 >= ik_max))
                .map(|u| u.device.clone());
            Fault {
                device: c.device.clone(),
                target: (c.page, c.symbol),
                protection: c.protection.clone(),
                ik_max,
                ip,
                ip_making: if rx_preset { ip.min(making_factor(ik_max / 1000.0) * ik_max) } else { ip },
                ik_motors: motors,
                feeders: way.feeders.iter().map(|f| f.0.tag.clone()).collect(),
                cable,
                cross_section: mm2,
                ik_max_end,
                ik_min_end,
                second_fault,
                backup,
                limit: Some(limit),
                trip_current,
                time,
                beyond_curve: p.beyond_curve(ik_min_end),
                residual: c.residual,
                needs_rcd: tt && c.residual.is_none(),
                earth: c.residual.filter(|_| tt).map(|ma| (Some(s.earth_resistance).filter(|r| *r > 0.0), TOUCH_VOLTAGE / (ma.max(1e-3) / 1000.0))),
                assumed_rcd: c.rcd.clone().filter(|tag| crate::electrical::stated_residual_current(prj, tag).is_none()),
                thermal,
                unordered: way.unordered.clone(),
                assumed_characteristic: crate::protection::stated_characteristic(prj, &c.device).is_none(),
                unknown_upstream: unknown_upstream(&c.device),
                cables_without_data: way.gaps.clone(),
            }
        })
        .collect();
    let without = feeds.iter().filter(|f| unknown(f)).cloned().collect();
    (faults, without)
}

/// What the selectivity of two devices is based on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// Manufacturer's selectivity table.
    Table,
    /// Fuses with a rated current ratio of at least 1.6.
    FuseRatio,
    /// The energy let through downstream stays below the pre-arcing energy of the
    /// fuse upstream.
    Energy,
    /// Time-current bands.
    Curves,
}

impl Basis {
    pub fn title(self) -> &'static str {
        match self {
            Basis::Table => tr("Manufacturer's table"),
            Basis::FuseRatio => tr("Fuse ratio 1.6"),
            Basis::Energy => tr("Pre-arcing energy"),
            Basis::Curves => tr("Time-current curves"),
        }
    }
}

/// Selectivity of a protective device with the one upstream.
#[derive(Clone, Debug, PartialEq)]
pub struct Selectivity {
    pub upstream: String,
    pub downstream: String,
    pub target: (usize, u64),
    /// The devices are selective up to this current, A.
    pub limit: f32,
    /// Highest short-circuit current at the downstream device, A.
    pub ik: f32,
    pub basis: Basis,
}

impl Selectivity {
    pub fn is_total(&self) -> bool {
        self.limit >= self.ik
    }

    /// Not even overloads of the downstream device are selective.
    pub fn is_none(&self, down: &Protection) -> bool {
        self.limit < down.rated * 2.0
    }
}

/// The downstream device trips before the upstream device at the current `i`.
fn selective_at(up: &Protection, down: &Protection, i: f32) -> bool {
    let (up_min, _) = up.trip_time(i);
    let (_, down_max) = down.trip_time(i);
    (up_min == NO_TRIP && down_max == NO_TRIP) || up_min > down_max
}

/// Current up to which two devices are selective (`ik` when they are throughout).
pub fn selectivity_limit(up: &Protection, down: &Protection, ik: f32) -> f32 {
    // Fuses with a rated current ratio of 1.6 are selective (IEC 60269-1, gG).
    if up.characteristic.is_fuse() && down.characteristic.is_fuse() && up.rated >= 1.6 * down.rated - 1e-3 {
        return ik;
    }
    let start = down.rated * 1.05;
    if ik <= start {
        return ik;
    }
    let steps = 400;
    let f = (ik / start).powf(1.0 / steps as f32);
    let mut i = start;
    let mut last = start;
    for _ in 0..=steps {
        if !selective_at(up, down, i) {
            return last;
        }
        last = i;
        i *= f;
    }
    ik
}

/// Selectivity of two devices up to the short-circuit current `ik`: the
/// manufacturer's table, fuses by their ratio, the pre-arcing energy of a fuse
/// upstream, otherwise the time-current curves.
pub fn coordinate(table: &[Coordination], up: &Protection, down: &Protection, ik: f32) -> (f32, Basis) {
    if let Some(c) = coordination(table, up, down).filter(|c| c.selectivity > 0.0) {
        return ((c.selectivity * 1000.0).min(ik), Basis::Table);
    }
    let limit = selectivity_limit(up, down, ik);
    if up.characteristic.is_fuse() && down.characteristic.is_fuse() && limit >= ik && ik > down.rated * 1.05 {
        return (limit, Basis::FuseRatio);
    }
    if limit < ik && up.pre_arcing.is_some_and(|pa| down.energy(ik).is_some_and(|e| e <= pa)) {
        return (ik, Basis::Energy);
    }
    (limit, Basis::Curves)
}

/// Selectivity of every protective device with the device upstream.
pub fn selectivity(prj: &Project, nl: &Netlist, conns: &[Connection]) -> Vec<Selectivity> {
    let cs = circuits(prj, nl);
    let ik: BTreeMap<String, f32> = faults(prj, nl, conns).into_iter().map(|f| (f.device, f.ik_max)).collect();
    cs.iter()
        .filter_map(|c| {
            let up = &cs[c.parent?];
            let ik = ik.get(&c.device).copied().unwrap_or(0.0);
            let (limit, basis) = coordinate(&prj.electrical.coordination, &up.protection, &c.protection, ik);
            Some(Selectivity { upstream: up.device.clone(), downstream: c.device.clone(), target: (c.page, c.symbol), limit, ik, basis })
        })
        .collect()
}

fn ka(a: f32) -> String {
    format!("{:.2}", a / 1000.0)
}

fn amps(a: f32) -> String {
    if a.is_finite() {
        format!("{a:.0}")
    } else {
        "–".into()
    }
}

/// The busbar systems of the panel layout for the short-circuit calculation.
pub fn busbar_systems(prj: &Project, nl: &Netlist) -> Vec<Bars> {
    crate::panel::busbars::uses(prj, nl)
        .into_iter()
        .map(|u| Bars { place: prj.layout.enclosures[u.enclosure].name.clone(), part: u.part, nets: u.conductors, devices: u.devices, incoming: u.incoming })
        .collect()
}

/// The bars of the busbar systems of the panel layout with the rated current their parts state, for the sizing of the
/// wires that are drawn for them ([`crate::sizing::problems`]).
pub fn rated_bars(prj: &Project, nl: &Netlist) -> Vec<crate::sizing::RatedBar> {
    use crate::panel::busbars;
    if !prj.layout.enclosures.iter().flat_map(|e| &e.items).any(|i| i.kind == crate::panel::ItemKind::Busbar) {
        return Vec::new();
    }
    busbars::uses(prj, nl)
        .into_iter()
        .map(|u| {
            let part = crate::sizing::part(prj, &u.part);
            crate::sizing::RatedBar {
                area: part.as_deref().and_then(busbars::section_of).map(|s| s.bars as f32 * s.width * s.thickness),
                current: part.as_deref().and_then(|p| BarRatings::of(p).current),
                name: if u.part.is_empty() { prj.layout.enclosures[u.enclosure].name.clone() } else { u.part },
                nets: u.conductors,
            }
        })
        .collect()
}

/// A busbar system for [`busbar_problems`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bars {
    /// Where it is (the enclosure).
    pub place: String,
    /// Part number of the system.
    pub part: String,
    /// Every net of the conductors on its bars.
    pub nets: BTreeSet<usize>,
    /// The devices on it.
    pub devices: Vec<String>,
    /// The devices that feed it (their outgoing side is on the bars).
    pub incoming: Vec<String>,
}

/// The ratings of a busbar system (IEC 61439-1, 5.3): rated current, A; rated
/// short-time withstand current Icw, A, with its time, s; rated peak withstand current
/// Ipk, A. From the part data `Rated current: 800 A`, `Rated short-time withstand
/// current: 25 kA 1 s` (or `Icw`) and `Rated peak withstand current: 52.5 kA` (`Ipk`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BarRatings {
    pub current: Option<f32>,
    pub icw: Option<(f32, f32)>,
    pub ipk: Option<f32>,
}

impl BarRatings {
    pub fn of(part: &crate::parts::Part) -> BarRatings {
        let text = |keys: &[&str]| keys.iter().find_map(|k| part.tech_value(k));
        let ka = |v: &str| crate::electrical::value_with_unit(v, "kA").map(|k| k * 1000.0);
        let current = text(&["Rated current"]).and_then(|v| crate::electrical::value_with_unit(v, "A")).or_else(|| crate::protection::stated_current(part));
        let icw = text(&["Rated short-time withstand current", "Icw"]).and_then(|v| Some((ka(v)?, crate::electrical::value_with_unit(v, "s").filter(|t| *t > 0.0).unwrap_or(1.0))));
        let ipk = text(&["Rated peak withstand current", "Ipk"]).and_then(ka);
        BarRatings { current: current.filter(|c| *c > 0.0), icw: icw.filter(|i| i.0 > 0.0), ipk: ipk.filter(|i| *i > 0.0) }
    }
}

/// The short-circuit currents at the bars of a busbar system, A, and the protective
/// device upstream of them.
#[derive(Clone, Debug, PartialEq)]
pub struct AtBars {
    pub ik_max: f32,
    pub ip: f32,
    pub upstream: Option<(String, Protection)>,
}

/// The short-circuit currents at the bars of each busbar system with a phase conductor
/// (`None`: neutral, protective or DC conductors only, or no conductors): those at the
/// devices fed from the bars, otherwise those at the nearest protective device
/// upstream, otherwise those of the supply (the current at the bars is not higher).
pub fn at_bars(prj: &Project, nl: &Netlist, conns: &[Connection], bars: &[Bars]) -> Vec<Option<AtBars>> {
    let phase = |n: &usize| matches!(crate::electrical::net_kind(prj, &nl.nets[*n].name), crate::model::potentials::PotentialKind::L | crate::model::potentials::PotentialKind::Other);
    let cs = circuits(prj, nl);
    let faults = faults(prj, nl, conns);
    let s = &prj.electrical.supply;
    let supply = Source::of(s).behind(s, &prj.electrical.conditions, 0.0, 1.0);
    bars.iter()
        .map(|b| {
            let fed = |i: &usize| !cs[*i].line.is_disjoint(&b.nets) && !b.incoming.contains(&cs[*i].device);
            let on: Vec<usize> = (0..cs.len()).filter(fed).collect();
            let up = (0..cs.len()).filter(|&i| !cs[i].nets.is_disjoint(&b.nets)).min_by_key(|&i| cs[i].nets.len());
            if !b.nets.iter().any(phase) {
                return None;
            }
            let (ik_max, ip) = if !on.is_empty() {
                on.iter().map(|&i| (faults[i].ik_max, faults[i].ip)).fold((0f32, 0f32), |a, f| (a.0.max(f.0), a.1.max(f.1)))
            } else if let Some(u) = up {
                (faults[u].ik_max, faults[u].ip)
            } else {
                (supply.ik_max, supply.ip)
            };
            Some(AtBars { ik_max, ip, upstream: up.map(|u| (cs[u].device.clone(), cs[u].protection.clone())) })
        })
        .collect()
}

/// Busbar systems whose ratings are below the short-circuit currents at their bars
/// (IEC 61439-1, 10.11: Icw for its time or the energy the device upstream lets
/// through, Ipk) or below the rated currents of the devices they feed with the
/// diversity factor (IEC 61439-1, 5.4; at most the rated current of the devices
/// feeding them).
pub fn busbar_problems(prj: &Project, nl: &Netlist, conns: &[Connection], bars: &[Bars]) -> Vec<Issue> {
    let mut out = Vec::new();
    let target = |b: &Bars| prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().find(|s| b.devices.contains(&s.tag)).map(|s| (pi, s.id)));
    for (b, at) in bars.iter().zip(at_bars(prj, nl, conns, bars)) {
        let Some(part) = crate::sizing::part(prj, &b.part) else { continue };
        let r = BarRatings::of(&part);
        let rated = |tag: &String| crate::protection::of_device(prj, tag).map(|p| p.rated);
        let outgoing: Vec<f32> = b.devices.iter().filter(|t| !b.incoming.contains(t)).filter_map(rated).collect();
        if let (Some(current), false) = (r.current, outgoing.is_empty()) {
            let factor = crate::loads::diversity(&prj.electrical, outgoing.len());
            let feeding: Vec<f32> = b.incoming.iter().filter_map(rated).collect();
            let mut load = outgoing.iter().sum::<f32>() * factor;
            if !feeding.is_empty() {
                load = load.min(feeding.iter().sum());
            }
            if load > current + 0.5 {
                out.push(crate::issue!(
                    Severity::Warning,
                    target(b),
                    "{}: the devices on the busbar system {} take {} A with the diversity factor {}, above its rated current {} A",
                    b.place,
                    b.part,
                    amps(load),
                    format!("{factor}"),
                    amps(current)
                ));
            }
        }
        let Some(at) = at else { continue };
        if r.icw.is_none() {
            out.push(crate::issue!(Severity::Error, target(b), "{}: not verified, rated short-time withstand current (Icw) of the busbar system {} missing", b.place, b.part));
        }
        if r.ipk.is_none() {
            out.push(crate::issue!(Severity::Error, target(b), "{}: not verified, rated peak withstand current (Ipk) of the busbar system {} missing", b.place, b.part));
        }
        if let Some((icw, t)) = r.icw {
            let withstands = icw * icw * t;
            match at.upstream.as_ref().and_then(|(tag, p)| Some((tag, p.energy(at.ik_max)?))) {
                Some((tag, e)) if e > withstands => out.push(crate::issue!(
                    Severity::Error,
                    target(b),
                    "{}: {} lets through {} A²s at {} kA, the busbar system {} withstands {} A²s",
                    b.place,
                    tag,
                    format!("{e:.0}"),
                    ka(at.ik_max),
                    b.part,
                    format!("{withstands:.0}")
                )),
                None if at.ik_max > icw + 0.5 => out.push(crate::issue!(
                    Severity::Error,
                    target(b),
                    "{}: short-circuit current {} kA at the busbar system {} above its rated short-time withstand current {} kA",
                    b.place,
                    ka(at.ik_max),
                    b.part,
                    ka(icw)
                )),
                _ => {}
            }
        }
        if let Some(ipk) = r.ipk.filter(|ipk| at.ip > ipk + 0.5) {
            out.push(crate::issue!(
                Severity::Error,
                target(b),
                "{}: peak short-circuit current {} kA at the busbar system {} above its rated peak withstand current {} kA",
                b.place,
                ka(at.ip),
                b.part,
                ka(ipk)
            ));
        }
    }
    out
}

/// Devices drawn as a protective device that have parts, but no protection data: the
/// calculations leave them out. Not those `named` already.
fn left_out(prj: &Project, named: &BTreeSet<&str>) -> Vec<Issue> {
    let _kept = crate::ratings::keep_symbols(prj);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (pi, page) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for s in page.symbols.iter().filter(|s| !s.tag.is_empty() && crate::sizing::is_protective(prj, s)) {
            if named.contains(s.tag.as_str()) || !seen.insert(s.tag.as_str()) || crate::sizing::device_parts(prj, &s.tag).is_empty() || crate::sizing::isolates_only(prj, &s.tag) {
                continue;
            }
            if crate::protection::of_device(prj, &s.tag).is_none() {
                out.push(crate::issue!(Severity::Warning, Some((pi, s.id)), "{}: drawn as a protective device, but none of its parts is one with a rated current, the protection calculations leave it out", s.tag));
            }
        }
    }
    out
}

/// The protective devices fed by a short circuit between potentials, by its name, with the symbol of the
/// first: they are on no phase, so nothing is calculated for them. Not those `calculated`.
fn behind_shorts(prj: &Project, nl: &Netlist, calculated: &BTreeSet<&str>) -> BTreeMap<String, (Vec<String>, (usize, u64))> {
    let mut out: BTreeMap<String, (Vec<String>, (usize, u64))> = BTreeMap::new();
    let shorted = crate::electrical::shorted(prj, nl);
    if shorted.is_empty() {
        return out;
    }
    let turned = crate::sizing::fed_at_even(prj, nl);
    for (pi, page) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for s in page.symbols.iter().filter(|s| !s.tag.is_empty() && !calculated.contains(s.tag.as_str()) && crate::sizing::is_protective(prj, s)) {
            if crate::sizing::isolates_only(prj, &s.tag) {
                continue;
            }
            let line = (0..s.pins.len()).filter(|&i| crate::sizing::on_line_side(s, i, &turned) == Some(true));
            let Some(name) = line.filter_map(|i| shorted.get(nl.pin_net.get(&(s.id, i))?)).next() else { continue };
            let found = out.entry(name.clone()).or_insert_with(|| (Vec::new(), (pi, s.id)));
            if !found.0.contains(&s.tag) {
                found.0.push(s.tag.clone());
            }
        }
    }
    out
}

/// What would let the device disconnect the fault in time: a more sensitive characteristic at its rated current, else
/// a lower rated current. The load and its inrush current are not looked at. Nothing where the fault current is not
/// known for want of data.
fn disconnects_with(f: &Fault) -> Option<Issue> {
    let limit = f.limit.filter(|_| f.current_known())?;
    let p = &f.protection;
    let seconds = format!("{limit}");
    if let Some(c) = p.more_sensitive(f.ik_min_end, limit) {
        return Some(crate::issue!(Severity::Info, Some(f.target), "{}: characteristic {} disconnects within {} s at the same rated current", f.device, c.title(), seconds));
    }
    // The curves are multiples of the rated current.
    let rated = (p.rated * f.ik_min_end / f.trip_current * 10.0).floor() / 10.0;
    (rated > 0.0).then(|| crate::issue!(Severity::Info, Some(f.target), "{}: characteristic {} disconnects within {} s up to a rated current of {} A", f.device, p.characteristic.title(), seconds, format!("{rated}")))
}

/// Check messages: breaking capacity, disconnection, withstand, selectivity, devices
/// that take no part in the calculation.
pub fn problems(prj: &Project, nl: &Netlist, conns: &[Connection]) -> Vec<Issue> {
    let limits = crate::rules::limits(prj);
    let (faults, unknown) = calculate(prj, nl, conns);
    // A device on the mains without a rated current is named as not verified below.
    let mut out = left_out(prj, &unknown.iter().map(|f| f.device.as_str()).collect());
    let calculated: BTreeSet<&str> = faults.iter().map(|f| f.device.as_str()).chain(unknown.iter().map(|f| f.device.as_str())).collect();
    for (name, (devices, target)) in behind_shorts(prj, nl, &calculated) {
        out.push(crate::issue!(Severity::Error, Some(target), "{}: not verified, fed by the short circuit {}", devices.join(", "), name));
    }
    // On the mains: elsewhere the sizing names it alone.
    let (mains, turned, mut untold) = (crate::electrical::mains(prj, nl), crate::sizing::fed_at_even(prj, nl), BTreeSet::new());
    for (pi, page) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for s in page.symbols.iter().filter(|s| !s.tag.is_empty() && !calculated.contains(s.tag.as_str())) {
            let on_mains = || (0..s.pins.len()).any(|i| nl.pin_net.get(&(s.id, i)).is_some_and(|n| mains.contains_key(n)));
            if crate::sizing::untold(prj, nl, s, &turned) && on_mains() && untold.insert(s.tag.as_str()) {
                out.push(crate::issue::IssueText::new(crate::sizing::UNTOLD, &[&s.tag]).issue(Severity::Error, Some((pi, s.id))));
            }
        }
    }
    // Pairs that do not fit the definition are not followed (`functions::fitting_pairs`).
    for (pi, page) in prj.pages.iter().enumerate() {
        for s in &page.symbols {
            if crate::sizing::unfitting_pairs(prj, s) {
                out.push(crate::issue!(Severity::Warning, Some((pi, s.id)), "{}: the pairs the current passes through do not fit the connection points of its function definition, the calculations stop there", s.tag));
            }
        }
    }
    for f in &faults {
        if f.breaks() == Some(false) {
            out.push(crate::issue!(Severity::Error, Some(f.target), "{}: breaking capacity {} kA below the short-circuit current {} kA", f.device, format!("{}", f.protection.breaking.unwrap_or(0.0)), ka(f.ik_max)));
        }
        // A derived making capacity says nothing new about a breaking capacity that is too low.
        if f.makes() == Some(false) && (f.protection.making.is_some() || f.breaks() != Some(false)) {
            out.push(crate::issue!(Severity::Error, Some(f.target), "{}: making capacity {} kA below the peak short-circuit current {} kA", f.device, format!("{:.1}", f.making().unwrap_or(0.0)), ka(f.ip_making)));
        }
        if f.needs_rcd {
            out.push(crate::issue!(Severity::Error, Some(f.target), "{}: a TT system needs a residual current device", f.device));
        } else if let Some((Some(ra), max)) = f.earth.filter(|_| !f.disconnects()) {
            out.push(crate::issue!(Severity::Error, Some(f.target), "{}: earth resistance RA {} Ω above the {} Ω its residual current device permits in the TT system", f.device, ra, format!("{max:.0}")));
        } else if !f.disconnects() {
            let at = if f.cable.is_empty() { f.device.clone() } else { f.cable.clone() };
            let limit = format!("{}", f.limit.unwrap_or(0.0));
            out.push(if f.second_fault {
                crate::issue!(Severity::Error, Some(f.target), "{}: second fault current {} A at {} does not disconnect within {} s (needs {} A)", f.device, amps(f.ik_min_end), at, limit, amps(f.trip_current))
            } else {
                crate::issue!(Severity::Error, Some(f.target), "{}: fault current {} A at {} does not disconnect within {} s (needs {} A)", f.device, amps(f.ik_min_end), at, limit, amps(f.trip_current))
            });
            out.extend(disconnects_with(f));
        }
        for t in f.thermal.iter().filter(|t| t.verdict() == Some(false)) {
            let (energy, withstands) = (format!("{:.0}", t.energy.unwrap_or(0.0)), format!("{:.0}", t.withstands));
            out.push(if t.cable.is_empty() {
                crate::issue!(Severity::Error, Some(f.target), "{}: lets through {} A²s, the wires of {} mm² withstand {} A²s", f.device, energy, t.mm2, withstands)
            } else {
                crate::issue!(Severity::Error, Some(f.target), "{}: lets through {} A²s, cable {} withstands {} A²s", f.device, energy, t.cable, withstands)
            });
        }
        out.extend(f.missing().into_iter().map(|t| t.issue(Severity::Error, Some(f.target))));
    }
    for f in &unknown {
        let target = Some((f.page, f.symbol));
        out.push(match crate::ratings::unsettled(prj, &f.device) {
            Some(text) => text.issue(Severity::Error, target),
            None => crate::issue!(Severity::Error, target, "{}: not verified, rated current missing", f.device),
        });
    }
    // The defaults the results rest on, each once.
    let mut assumed: Vec<Issue> = Vec::new();
    for issue in faults.iter().flat_map(|f| f.assumptions().into_iter().map(|t| t.issue(Severity::Info, Some(f.target)))) {
        if !assumed.iter().any(|x| x.text == issue.text) {
            assumed.push(issue);
        }
    }
    out.extend(assumed);
    if !faults.is_empty() {
        out.extend(assumptions(prj, faults.iter().any(|f| !f.cable.is_empty())).into_iter().map(|t| t.issue(Severity::Info, None)));
    }
    let downs: BTreeMap<&str, &Protection> = faults.iter().map(|f| (f.device.as_str(), &f.protection)).collect();
    for s in selectivity(prj, nl, conns) {
        if s.is_total() {
            continue;
        }
        let none = downs.get(s.downstream.as_str()).is_some_and(|p| s.is_none(p));
        let severity = if none || limits.total_selectivity { Severity::Warning } else { Severity::Info };
        out.push(if none {
            crate::issue!(severity, Some(s.target), "{} and {} are not selective", s.upstream, s.downstream)
        } else {
            crate::issue!(severity, Some(s.target), "{} is selective to {} only up to {} A (short-circuit current {} A)", s.downstream, s.upstream, amps(s.limit), amps(s.ik))
        });
    }
    out
}
