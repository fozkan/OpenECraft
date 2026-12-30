//! Fill levels of the cable ducts: the cross sections of the routed wires (with their
//! insulation), cables and tubes against the cross section inside the duct, at the
//! fullest stretch; and the lanes the wires lie on side by side inside a duct
//! ([`duct_lanes`]).

use super::{DuctRun, ItemKind, PanelItem, Route, RoutedWire};
use crate::model::Project;
use std::collections::HashMap;
pub use crate::model::panel::Stretch;

/// Fill level of one cable duct.
#[derive(Clone, Debug, PartialEq)]
pub struct DuctFill {
    pub enclosure: usize,
    pub duct: u64,
    /// Cross section inside the duct ([`duct_inside`]) in mm².
    pub capacity: f32,
    /// Highest fill level in percent.
    pub percent: f32,
    /// Where it is reached: the stretch along the duct's axis (x of horizontal, y of
    /// vertical ducts).
    pub from: f32,
    pub to: f32,
    /// Wires, cables and tubes in that stretch.
    pub wires: usize,
    /// All wires, cables and tubes that run through the duct somewhere.
    pub total_wires: usize,
    /// Outer diameters of all of them, mm.
    pub diameters: Vec<f32>,
}

/// A cable or tube routed through cable ducts (the wires bring their own routes).
#[derive(Clone, Debug, PartialEq)]
pub struct DuctContent {
    pub enclosure: usize,
    pub runs: Vec<DuctRun>,
    /// Outer diameter, mm.
    pub diameter: f32,
}

/// Cross section (mm²) inside a cable duct, between its walls, base and cover.
pub fn duct_capacity(it: &PanelItem) -> f32 {
    let (width, depth) = duct_inside(it);
    width.max(0.0) * depth.max(0.0)
}

/// Room (mm) between two wires lying side by side in a duct.
pub const LANE_GAP: f32 = 0.1;

/// The inside of a cable duct: its width across and its depth between base and cover
/// (as [`super::duct_boxes`] draws its walls).
pub fn duct_inside(it: &PanelItem) -> (f32, f32) {
    let width = it.w.min(it.h);
    let t = 2.0f32.min(width / 4.0).min(it.d / 4.0);
    (width - 2.0 * t, it.d - 2.5f32.min(it.d / 4.0) - t)
}

/// Where wires of the outer `diameters` lie side by side inside a duct `width` wide and
/// `depth` deep (with [`LANE_GAP`] between them): in rows from its base, the thickest
/// first, each row as high as its thickest wire and centred across the duct. The
/// position of each (across from the middle, its middle above the base, in the order
/// given) and whether all fit.
pub fn duct_lanes(width: f32, depth: f32, diameters: &[f32]) -> (Vec<[f32; 2]>, bool) {
    let mut order: Vec<usize> = (0..diameters.len()).collect();
    order.sort_by(|&a, &b| diameters[b].total_cmp(&diameters[a]).then(a.cmp(&b)));
    duct_lanes_in_order(width, depth, diameters, &order)
}

/// [`duct_lanes`] with the wires laid in the rows in the `order` given (indices into
/// `diameters`) instead of the thickest first.
pub fn duct_lanes_in_order(width: f32, depth: f32, diameters: &[f32], order: &[usize]) -> (Vec<[f32; 2]>, bool) {
    duct_lanes_in_layers(width, depth, diameters, order, &[])
}

/// [`duct_lanes_in_order`] with a new row where the layer (`layers`, one per wire; none: all
/// in one) of the next wire is another one.
pub fn duct_lanes_in_layers(width: f32, depth: f32, diameters: &[f32], order: &[usize], layers: &[i32]) -> (Vec<[f32; 2]>, bool) {
    let layer = |i: usize| layers.get(i).copied().unwrap_or(0);
    let mut out = vec![[0.0f32; 2]; diameters.len()];
    // Rows: the wires in them, their width, height and base.
    let mut rows: Vec<(Vec<usize>, f32, f32, f32)> = Vec::new();
    for &i in order {
        let d = diameters[i] + LANE_GAP;
        match rows.last_mut() {
            Some(row) if row.1 + d <= width + 1e-3 && row.0.last().is_none_or(|&l| layer(l) == layer(i)) => {
                row.0.push(i);
                row.1 += d;
                row.2 = row.2.max(d);
            }
            _ => {
                let base = rows.last().map_or(0.0, |r| r.3 + r.2);
                rows.push((vec![i], d, d, base));
            }
        }
    }
    let mut fits = true;
    for (wires, row_width, height, base) in &rows {
        fits &= *row_width <= width + 1e-3 && base + height <= depth + 1e-3;
        let mut x = -row_width / 2.0;
        for &i in wires {
            let d = diameters[i] + LANE_GAP;
            out[i] = [x + d / 2.0, base + d / 2.0];
            x += d;
        }
    }
    (out, fits)
}

/// The fullest stretch of a duct: (wire area, from, to, number of wires). At the same
/// position wires leave before others enter, so stretches that only touch do not
/// count as side by side.
fn fullest<'a>(stretches: impl Iterator<Item = &'a Stretch>) -> (f32, f32, f32, usize) {
    let mut events: Vec<(f32, bool, f32)> = Vec::new();
    // Stretches without length (nodes at the same place) are never side by side.
    for s in stretches.filter(|s| s.to - s.from > 1e-3) {
        events.push((s.from, true, s.area));
        events.push((s.to, false, s.area));
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (mut area, mut count) = (0.0f32, 0usize);
    let mut best = (0.0f32, 0.0f32, 0.0f32, 0usize);
    for (i, &(pos, enter, a)) in events.iter().enumerate() {
        if enter {
            area += a;
            count += 1;
        } else {
            area -= a;
            count -= 1;
        }
        let next = events.get(i + 1).map(|e| e.0).unwrap_or(pos);
        if next > pos && area > best.0 + 1e-3 {
            best = (area, pos, next, count);
        } else if next > pos && (area - best.0).abs() <= 1e-3 && (best.2 - pos).abs() < 0.01 {
            best.2 = next;
        }
    }
    best
}

/// Cross section of a wire including its insulation (from its outer diameter).
pub fn wire_area(cross_section: &str) -> f32 {
    let d = crate::harness::outer_diameter(cross_section);
    std::f32::consts::PI / 4.0 * d * d
}

/// What runs through one cable duct: the stretches of its wires, cables and tubes and
/// their outer diameters (in the order of the wires, then of `contents`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DuctRuns {
    pub duct: u64,
    pub stretches: Vec<Stretch>,
    pub diameters: Vec<f32>,
}

impl DuctRuns {
    /// The highest load (mm²) between two places along the duct's axis.
    pub fn load_between(&self, from: f32, to: f32) -> f32 {
        let within: Vec<Stretch> = self.stretches.iter().map(|s| Stretch { from: s.from.max(from), to: s.to.min(to), area: s.area }).collect();
        fullest(within.iter()).0
    }
}

/// What runs through the ducts of each enclosure, ducts by id; enclosures and ducts
/// without anything in them are left out.
pub fn duct_runs(wiring: &[RoutedWire], contents: &[DuctContent]) -> std::collections::BTreeMap<usize, Vec<DuctRuns>> {
    // (enclosure, duct id) -> stretches of the wires, the wires (by index)
    let mut runs: std::collections::BTreeMap<(usize, u64), Vec<Stretch>> = std::collections::BTreeMap::new();
    let mut through: HashMap<(usize, u64), std::collections::BTreeMap<usize, f32>> = HashMap::new();
    for (wi, w) in wiring.iter().enumerate() {
        let area = wire_area(&w.cross_section);
        let diameter = crate::harness::outer_diameter(&w.cross_section);
        let door = [(w.enclosure, &w.door_routes.0), (w.last_enclosure(), &w.door_routes.1)].into_iter().filter_map(|(e, r)| r.as_ref().map(|r| (e, r)));
        for (ei, route) in w.stretches().chain(door) {
            for r in route.runs.iter().filter(|r| r.to - r.from > 0.01) {
                runs.entry((ei, r.duct)).or_default().push(Stretch { from: r.from, to: r.to, area });
                through.entry((ei, r.duct)).or_default().insert(wi, diameter);
            }
        }
        for (ei, r) in w.bundled.iter().flat_map(|b| &b.runs) {
            runs.entry((*ei, r.duct)).or_default().push(Stretch { from: r.from, to: r.to, area });
            through.entry((*ei, r.duct)).or_default().insert(wi, diameter);
        }
    }
    for (ci, c) in contents.iter().enumerate() {
        let area = std::f32::consts::PI / 4.0 * c.diameter * c.diameter;
        for r in c.runs.iter().filter(|r| r.to - r.from > 0.01) {
            runs.entry((c.enclosure, r.duct)).or_default().push(Stretch { from: r.from, to: r.to, area });
            through.entry((c.enclosure, r.duct)).or_default().insert(wiring.len() + ci, c.diameter);
        }
    }
    let mut out: std::collections::BTreeMap<usize, Vec<DuctRuns>> = std::collections::BTreeMap::new();
    for ((ei, duct), stretches) in runs {
        let diameters = through.get(&(ei, duct)).map(|t| t.values().copied().collect()).unwrap_or_default();
        out.entry(ei).or_default().push(DuctRuns { duct, stretches, diameters });
    }
    out
}

/// Fill levels of the ducts of enclosure `ei` (`ducts`: its items of kind duct, in
/// order) that `runs` ([`duct_runs`]) run through.
pub fn duct_fill_of(ei: usize, ducts: &[PanelItem], runs: &[DuctRuns]) -> Vec<DuctFill> {
    let mut out = Vec::new();
    for d in ducts.iter().filter(|i| i.kind == ItemKind::Duct) {
        let Some(r) = runs.iter().find(|r| r.duct == d.id) else { continue };
        let capacity = duct_capacity(d);
        let best = fullest(r.stretches.iter());
        out.push(DuctFill {
            enclosure: ei,
            duct: d.id,
            capacity,
            percent: if capacity > 0.0 { best.0 / capacity * 100.0 } else { 0.0 },
            from: best.1,
            to: best.2,
            wires: best.3,
            total_wires: r.diameters.len(),
            diameters: r.diameters.clone(),
        });
    }
    out
}

/// Fill levels of all ducts that wires (and the cables and tubes of `contents`) run
/// through, by enclosure and duct order.
pub fn duct_fill(prj: &Project, wiring: &[RoutedWire], contents: &[DuctContent]) -> Vec<DuctFill> {
    let runs = duct_runs(wiring, contents);
    let none = Vec::new();
    prj.layout.enclosures.iter().enumerate().flat_map(|(ei, e)| duct_fill_of(ei, &e.items, runs.get(&ei).unwrap_or(&none))).collect()
}

/// A stretch that would go above the fill limit counts this many times its length
/// when routing: a detour up to that factor is preferred to overfilling a duct.
pub const OVERFILL_COST: f32 = 10.0;

/// Wires routed so far, to keep further wires out of stretches that would be filled
/// above the limit.
pub struct DuctLoads {
    /// Cross section per duct id.
    capacity: HashMap<u64, f32>,
    runs: HashMap<u64, Vec<Stretch>>,
    limit: f32,
}

impl DuctLoads {
    pub fn new(prj: &Project) -> DuctLoads {
        let capacity = prj
            .layout
            .enclosures
            .iter()
            .flat_map(|e| e.items.iter().filter(|i| i.kind == ItemKind::Duct))
            .map(|d| (d.id, duct_capacity(d)))
            .collect();
        DuctLoads { capacity, runs: HashMap::new(), limit: prj.layout.duct_fill_limit }
    }

    /// Wire area in the fullest part of a stretch of a duct.
    pub fn load(&self, duct: u64, from: f32, to: f32) -> f32 {
        let Some(list) = self.runs.get(&duct) else { return 0.0 };
        let clipped: Vec<Stretch> = list
            .iter()
            .filter(|s| s.from < to && s.to > from)
            .map(|s| Stretch { from: s.from.max(from), to: s.to.min(to), area: s.area })
            .collect();
        fullest(clipped.iter()).0
    }

    /// Cost factor of running a wire of cross section `area` along a stretch:
    /// [`OVERFILL_COST`] if the stretch would be filled above the limit, else 1.
    pub fn cost(&self, duct: u64, from: f32, to: f32, area: f32) -> f32 {
        let capacity = self.capacity.get(&duct).copied().unwrap_or(0.0);
        if capacity > 0.0 && (self.load(duct, from, to) + area) / capacity * 100.0 > self.limit {
            OVERFILL_COST
        } else {
            1.0
        }
    }

    pub fn add(&mut self, route: &Route, area: f32) {
        self.add_runs(route.runs.iter(), area);
    }

    pub(super) fn add_runs<'a>(&mut self, runs: impl Iterator<Item = &'a super::DuctRun>, area: f32) {
        for r in runs.filter(|r| r.to - r.from > 0.01) {
            self.runs.entry(r.duct).or_default().push(Stretch { from: r.from, to: r.to, area });
        }
    }
}
