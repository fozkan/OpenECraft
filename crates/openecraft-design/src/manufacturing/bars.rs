//! Copper bars: flat bars bent flat-wise or edgewise and drilled, with the developed
//! length (DIN 6935), the positions of bends and holes on the flat bar, springback,
//! an order of the bends the machine can make, checks of short flanges and of holes
//! in the bending zone, and the cutting of all bars of the layout (also the bars of
//! the busbar systems) from stock lengths.

use super::machines::{Machine, MachineKind, ToolKind};
use super::num;
use crate::model::Project;
use crate::panel::busbars::section_of;
use crate::panel::ItemKind;
use openecraft_i18n::tr_fmt;
use std::fmt::Write;
pub use crate::model::manufacturing::{BarHole, BarPlace, BarRules, Bend, CopperBar};

/// A bend on the flat bar.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatBend {
    /// Index of the bend in the bar.
    pub index: usize,
    /// Centre of the bending zone from the start of the flat bar, mm.
    pub at: f32,
    /// Length of the bending zone (bend allowance), mm.
    pub zone: f32,
    pub angle: f32,
    /// Angle to set on the machine (with springback).
    pub set_angle: f32,
    pub radius: f32,
    pub edgewise: bool,
}

/// A hole or slot on the flat bar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlatHole {
    /// Centre from the start of the flat bar, mm.
    pub at: f32,
    /// Centre from the middle of the bar across its width ([`BarHole::across`]), mm.
    pub across: f32,
    pub diameter: f32,
    /// Length of a slot along the bar, 0 for a round hole, mm.
    pub slot: f32,
}

impl FlatHole {
    /// How long it is along the bar.
    pub fn length(&self) -> f32 {
        self.slot.max(self.diameter)
    }
}

/// A copper bar developed flat.
#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    pub length: f32,
    pub bends: Vec<FlatBend>,
    /// Holes and slots, by their place along the bar.
    pub holes: Vec<FlatHole>,
    /// Order of the bends (indices into `bends`).
    pub sequence: Vec<usize>,
    pub problems: Vec<String>,
}

/// Correction factor of the neutral fibre after DIN 6935 (r / s < 5), else 1.
pub fn din_factor(r: f32, s: f32) -> f32 {
    if s <= 0.0 || r / s >= 5.0 {
        return 1.0;
    }
    (0.65 + 0.5 * (r / s).max(0.01).log10()).clamp(0.2, 1.0)
}

/// Bend allowance and setback of one bend: (allowance, setback) for inner radius `r`,
/// thickness in the bending plane `s` and angle `deg`.
pub fn bend_allowance(r: f32, s: f32, deg: f32, k_factor: f32) -> (f32, f32) {
    let beta = deg.abs().min(179.0);
    let k = if k_factor > 0.0 { 2.0 * k_factor } else { din_factor(r, s) };
    let allowance = std::f32::consts::PI * (r + s / 2.0 * k) * beta / 180.0;
    let setback = crate::panel::copper::setback(r, s, deg);
    (allowance, setback)
}

/// Web between two holes or slots of a flat bar (negative where they overlap).
fn hole_gap(a: &FlatHole, b: &FlatHole) -> f32 {
    // A slot is its width swept along the bar: the distance of the two swept lines less
    // the two radii.
    let dx = ((a.at - b.at).abs() - (a.length() - a.diameter) / 2.0 - (b.length() - b.diameter) / 2.0).max(0.0);
    let dy = a.across - b.across;
    (dx * dx + dy * dy).sqrt() - (a.diameter + b.diameter) / 2.0
}

/// Order of the bends: from the bar ends inwards (the long remaining part stays straight
/// and is held by the machine), flat bends before edgewise ones at equal distance.
pub fn bend_sequence(bends: &[FlatBend], length: f32) -> Vec<usize> {
    let mut v: Vec<usize> = (0..bends.len()).collect();
    v.sort_by(|&a, &b| {
        let da = bends[a].at.min(length - bends[a].at);
        let db = bends[b].at.min(length - bends[b].at);
        da.total_cmp(&db).then(bends[a].edgewise.cmp(&bends[b].edgewise))
    });
    v
}

/// A piece to cut: (label, width, thickness, length).
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub label: String,
    pub enclosure: String,
    /// 0 with `thickness` when the part of the busbar system names no size ([`Piece::sized`]).
    pub width: f32,
    pub thickness: f32,
    pub length: f32,
    /// A bar of a busbar system (straight, no holes).
    pub system: bool,
}

impl Piece {
    /// Whether the profile to cut it from is known.
    pub fn sized(&self) -> bool {
        self.width > 0.0 && self.thickness > 0.0
    }
}

/// All bars to cut: the copper bars (developed, each `count` times) and the bars of the
/// busbar systems in the layout (straight, one per pole, or as many as its part names: `2 x 12 x 5 mm`).
pub fn pieces(prj: &Project) -> Vec<Piece> {
    let m = &prj.layout.manufacturing;
    let mut v = Vec::new();
    for b in &m.bars {
        let flat = b.flat(&m.bar_rules);
        for k in 0..b.count.max(1) {
            let label = if b.count > 1 { format!("{}/{}", b.name, k + 1) } else { b.name.clone() };
            v.push(Piece { label, enclosure: b.enclosure.clone(), width: b.width, thickness: b.thickness, length: flat.length, system: false });
        }
    }
    for e in &prj.layout.enclosures {
        for it in e.items.iter().filter(|i| i.kind == ItemKind::Busbar) {
            let section = crate::parts::find_part(prj, None, &it.part).and_then(|p| section_of(&p));
            let (n, width, thickness) = section.map_or((1, 0.0, 0.0), |s| (s.bars, s.width, s.thickness));
            for k in 0..crate::production::bar_count(&prj.parts, &it.part) {
                for j in 0..n {
                    let bar = if n > 1 { format!("/{}", j + 1) } else { String::new() };
                    v.push(Piece { label: format!("{} {} L{}{bar}", e.name, it.id, k + 1), enclosure: e.name.clone(), width, thickness, length: it.length(), system: true });
                }
            }
        }
    }
    v
}

/// The busbar systems (of one enclosure or all) whose part names no bar size, a message for each part.
pub fn unsized_systems(prj: &Project, enclosure: Option<&str>) -> Vec<String> {
    let mut v = Vec::new();
    for e in prj.layout.enclosures.iter().filter(|e| enclosure.is_none_or(|n| n == e.name)) {
        for it in e.items.iter().filter(|i| i.kind == ItemKind::Busbar) {
            if crate::parts::find_part(prj, None, &it.part).is_some_and(|p| section_of(&p).is_some()) {
                continue;
            }
            let message = if it.part.is_empty() {
                tr_fmt!("{}: a busbar system has no part, the size of its bars is not known", e.name)
            } else {
                tr_fmt!("{}: part {} of a busbar system names no bar size (technical data such as Bar: Cu 30 x 10 mm)", e.name, it.part)
            };
            if !v.contains(&message) {
                v.push(message);
            }
        }
    }
    v
}

/// One stock bar with the pieces cut from it.
#[derive(Clone, Debug, PartialEq)]
pub struct StockBar {
    pub width: f32,
    pub thickness: f32,
    pub pieces: Vec<Piece>,
    /// Remaining length, mm.
    pub rest: f32,
}

/// Cutting plan: the pieces of each profile on stock bars (first fit decreasing) and
/// the pieces longer than the stock. Pieces of an unknown profile are in neither ([`Piece::sized`]).
pub fn cutting(pieces: &[Piece], rules: &BarRules) -> (Vec<StockBar>, Vec<Piece>) {
    let mut sorted: Vec<&Piece> = pieces.iter().filter(|p| p.sized()).collect();
    sorted.sort_by(|a, b| a.width.total_cmp(&b.width).then(a.thickness.total_cmp(&b.thickness)).then(b.length.total_cmp(&a.length)));
    let mut bars: Vec<StockBar> = Vec::new();
    let mut too_long = Vec::new();
    for p in sorted {
        if p.length > rules.stock_length + 1e-3 {
            too_long.push(p.clone());
            continue;
        }
        let same = |b: &StockBar| (b.width - p.width).abs() < 0.01 && (b.thickness - p.thickness).abs() < 0.01;
        let need = |b: &StockBar| p.length + if b.pieces.is_empty() { 0.0 } else { rules.kerf };
        match bars.iter_mut().find(|b| same(b) && b.rest + 1e-3 >= need(b)) {
            Some(b) => {
                b.rest -= need(b);
                b.pieces.push(p.clone());
            }
            None => bars.push(StockBar { width: p.width, thickness: p.thickness, pieces: vec![p.clone()], rest: rules.stock_length - p.length }),
        }
    }
    (bars, too_long)
}

/// Program of the busbar machine (all enclosures or one): per copper bar the cut, the
/// punched holes (tool of the diameter) with their place along and across the bar, the
/// slots (a rectangular punch of their size, otherwise hits of the round punch of
/// their width at most half of it apart) and the bends in their order, then the cuts of
/// the busbar systems' bars; one row per operation (per hit). The column `Across` is
/// only written when a hole is off the middle of its bar, so that programs without such
/// holes stay as they were.
pub fn program(prj: &Project, m: &Machine, enclosure: Option<&str>) -> (String, Vec<String>) {
    let mine = |name: &str| enclosure.is_none_or(|e| e == name);
    let mf = &prj.layout.manufacturing;
    let mut problems = Vec::new();
    if m.kind != MachineKind::Busbar {
        problems.push(tr_fmt!("{} is not a busbar machine", m.name));
    }
    // `Across`: the place of a hole across the bar, mm from its middle.
    let with_across = mf.bars.iter().filter(|b| mine(&b.enclosure)).any(|b| b.holes.iter().any(|h| h.across != 0.0));
    let mut out = String::from("Bar;Enclosure;Profile;Count;Operation;Position;Value;Tool;Edgewise");
    out.push_str(if with_across { ";Across\n" } else { "\n" });
    for b in mf.bars.iter().filter(|b| mine(&b.enclosure)) {
        let f = b.flat(&mf.bar_rules);
        problems.extend(f.problems.iter().cloned());
        if b.thickness > m.max_thickness + 1e-4 {
            problems.push(tr_fmt!("Copper bar {}: {} mm are too thick for {}", b.name, num(b.thickness), m.name));
        }
        let profile = format!("{}x{}", num(b.width), num(b.thickness));
        let row = |out: &mut String, op: &str, pos: f32, value: String, tool: String, edge: &str, across: String| {
            let _ = write!(out, "{};{};{profile};{};{op};{};{value};{tool};{edge}", b.name, b.enclosure, b.count.max(1), num(pos));
            let _ = if with_across { writeln!(out, ";{across}") } else { writeln!(out) };
        };
        row(&mut out, "cut", f.length, String::new(), String::new(), "", String::new());
        for h in &f.holes {
            let (d, across) = (h.diameter, num(h.across));
            let round = m.tool(ToolKind::PunchRound, d, 0.1).map(|t| format!("T{}", t.number));
            if h.slot > d {
                let size = |t: &&super::machines::Tool| [(t.diameter, t.height), (t.height, t.diameter)].iter().any(|&(w, l)| (w - d).abs() <= 0.1 && (l - h.slot).abs() <= 0.1);
                if let Some(t) = m.tools.iter().filter(|t| t.kind == ToolKind::PunchRect).find(size) {
                    row(&mut out, "punch", h.at, format!("{}x{}", num(d), num(h.slot)), format!("T{}", t.number), "", across);
                    continue;
                }
                // A slot outside the bar (reported by `flat`) gets no hits.
                if !(h.at - h.length() / 2.0 >= 0.0 && h.at + h.length() / 2.0 <= f.length) {
                    row(&mut out, "punch", h.at, format!("{}x{}", num(d), num(h.slot)), String::new(), "", across);
                    continue;
                }
                // Hits from end to end, at most half the width apart.
                let run = h.slot - d;
                let hits = (run / (d / 2.0)).ceil().max(1.0);
                let (Some(tool), true) = (round, hits <= MAX_HITS) else {
                    problems.push(tr_fmt!("Copper bar {}: no punch for the slot {} x {} mm on {}, cut it by hand", b.name, num(d), num(h.slot), m.name));
                    row(&mut out, "punch", h.at, format!("{}x{}", num(d), num(h.slot)), String::new(), "", across);
                    continue;
                };
                let hits = hits as usize;
                for k in 0..=hits {
                    row(&mut out, "punch", h.at - run / 2.0 + run * k as f32 / hits as f32, num(d), tool.clone(), "", across.clone());
                }
                continue;
            }
            let tool = round.unwrap_or_else(|| {
                problems.push(tr_fmt!("Copper bar {}: no punch Ø{} on {}, drill by hand", b.name, num(d), m.name));
                String::new()
            });
            row(&mut out, "punch", h.at, num(d), tool, "", across);
        }
        for &i in &f.sequence {
            let fb = &f.bends[i];
            row(&mut out, "bend", fb.at, num(fb.set_angle), format!("R{}", num(fb.radius)), if fb.edgewise { "1" } else { "0" }, String::new());
        }
    }
    problems.extend(unsized_systems(prj, enclosure));
    for p in pieces(prj).iter().filter(|p| p.system && p.sized() && mine(&p.enclosure)) {
        let _ = writeln!(out, "{};{};{}x{};1;cut;{};;;{}", p.label, p.enclosure, num(p.width), num(p.thickness), num(p.length), if with_across { ";" } else { "" });
    }
    (out, problems)
}

/// Most hits of the round punch for one slot; a longer slot is cut by hand.
const MAX_HITS: f32 = 1000.0;

/// Problems of all copper bars (project check).
pub fn problems(prj: &Project) -> Vec<String> {
    let mf = &prj.layout.manufacturing;
    let mut v: Vec<String> = mf.bars.iter().flat_map(|b| b.flat(&mf.bar_rules).problems).collect();
    let (_, too_long) = cutting(&pieces(prj), &mf.bar_rules);
    v.extend(too_long.iter().map(|p| tr_fmt!("Copper bar {}: {} mm are longer than the stock length of {} mm", p.label, num(p.length), num(mf.bar_rules.stock_length))));
    v.extend(unsized_systems(prj, None));
    v
}

/// A bar with the rules it is developed by, as one text (JSON): the copper bars report
/// carries it for its drawing, so that a page output to another project draws the bars
/// of the project it comes from.
pub fn geometry_text(bar: &CopperBar, rules: &BarRules) -> String {
    serde_json::json!({ "bar": bar, "rules": rules }).to_string()
}

/// The bar and its rules of a [`geometry_text`].
pub fn from_geometry_text(text: &str) -> Option<(CopperBar, BarRules)> {
    let mut v: serde_json::Value = serde_json::from_str(text).ok()?;
    let bar = serde_json::from_value(v.get_mut("bar")?.take()).ok()?;
    let rules = serde_json::from_value(v.get_mut("rules")?.take()).ok()?;
    Some((bar, rules))
}

/// Parses segment lengths: `200, 150, 300`.
pub fn parse_segments(text: &str) -> Result<Vec<f32>, String> {
    text.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()).map(|s| s.parse::<f32>().ok().filter(|v| *v > 0.0 && v.is_finite()).ok_or_else(|| tr_fmt!("Invalid length {}", s))).collect()
}

/// Parses bends: `90; -90 e; 45 r10` (angle, `e` edgewise, `r` inner radius).
pub fn parse_bends(text: &str) -> Result<Vec<Bend>, String> {
    let mut v = Vec::new();
    for entry in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let mut b = Bend::default();
        let mut words = entry.split_whitespace();
        b.angle = words.next().and_then(|a| a.parse().ok()).filter(|a: &f32| a.abs() > 0.0 && a.abs() < 180.0).ok_or_else(|| tr_fmt!("Invalid bend {}", entry))?;
        for w in words {
            let w = w.to_ascii_lowercase();
            if w == "e" {
                b.edgewise = true;
            } else if let Some(r) = w.strip_prefix('r').and_then(|r| r.parse().ok()).filter(|r: &f32| r.is_finite()) {
                b.radius = r;
            } else {
                return Err(tr_fmt!("Invalid bend {}", entry));
            }
        }
        v.push(b);
    }
    Ok(v)
}

/// Parses holes: `0:20:9; 2:30:11 a-25 s30` (segment, distance from its start,
/// diameter; `a` the distance from the middle across the bar, `s` the length of a slot).
pub fn parse_holes(text: &str) -> Result<Vec<BarHole>, String> {
    let finite = |v: &str| v.parse::<f32>().ok().filter(|v| v.is_finite());
    text.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let mut words = s.split_whitespace();
            let v: Vec<&str> = words.next().unwrap_or("").split(':').map(str::trim).collect();
            let hole = || {
                let mut h = match v[..] {
                    [seg, at, d] => BarHole { segment: seg.parse().ok()?, at: finite(at)?, diameter: finite(d).filter(|d| *d > 0.0)?, ..Default::default() },
                    _ => return None,
                };
                for w in words {
                    let w = w.to_ascii_lowercase();
                    if let Some(v) = w.strip_prefix('a') {
                        h.across = finite(v)?;
                    } else {
                        h.slot = finite(w.strip_prefix('s')?).filter(|l| *l > h.diameter)?;
                    }
                }
                Some(h)
            };
            hole().ok_or_else(|| tr_fmt!("Invalid hole {}", s))
        })
        .collect()
}

/// Behaviour of [`CopperBar`] that needs more than the model.
pub trait CopperBarExt {
    /// Thickness in the bending plane and inner radius of a bend.
    fn bend_geometry(&self, b: &Bend, rules: &BarRules) -> (f32, f32);

    /// The bar developed flat with its bends, holes and bending order.
    fn flat(&self, rules: &BarRules) -> Flat;
}

impl CopperBarExt for CopperBar {
    fn bend_geometry(&self, b: &Bend, rules: &BarRules) -> (f32, f32) {
        crate::panel::copper::bend_shape(self, b, rules)
    }

    fn flat(&self, rules: &BarRules) -> Flat {
        let mut problems = Vec::new();
        if self.bends.len() + 1 != self.segments.len() {
            problems.push(tr_fmt!("Copper bar {}: {} segments need {} bends", self.name, self.segments.len(), self.segments.len().saturating_sub(1)));
        }
        let n = self.bends.len().min(self.segments.len().saturating_sub(1));
        let geo: Vec<(f32, f32, f32, f32)> = self.bends[..n]
            .iter()
            .map(|b| {
                let (s, r) = self.bend_geometry(b, rules);
                let (a, sb) = bend_allowance(r, s, b.angle, rules.k_factor);
                (s, r, a, sb)
            })
            .collect();
        // Straight lengths on the flat bar: segment less the setbacks at its ends.
        let straight: Vec<f32> = (0..self.segments.len())
            .map(|i| self.segments[i] - if i > 0 && i - 1 < n { geo[i - 1].3 } else { 0.0 } - if i < n { geo[i].3 } else { 0.0 })
            .collect();
        let mut bends = Vec::new();
        let mut at = 0.0;
        for i in 0..self.segments.len() {
            at += straight[i];
            if i < n {
                let (s, r, a, _) = geo[i];
                let b = &self.bends[i];
                if r < rules.min_radius * s - 1e-3 {
                    problems.push(tr_fmt!("Copper bar {}: bend {} has a radius of {} mm, at least {} mm", self.name, i + 1, num(r), num(rules.min_radius * s)));
                }
                let set = b.angle.signum() * (b.angle.abs() * (1.0 + rules.springback / 100.0)).min(179.0);
                bends.push(FlatBend { index: i, at: at + a / 2.0, zone: a, angle: b.angle, set_angle: set, radius: r, edgewise: b.edgewise });
                at += a;
            }
        }
        let length = at;
        for (i, len) in straight.iter().enumerate() {
            if n > 0 && *len < rules.min_flange - 1e-3 {
                problems.push(tr_fmt!("Copper bar {}: segment {} is {} mm straight, at least {} mm are needed for bending", self.name, i + 1, num(len.max(0.0)), num(rules.min_flange)));
            }
        }
        let start_of = |seg: usize| -> f32 {
            let mut x = 0.0;
            for k in 0..seg.min(self.segments.len()) {
                x += straight[k] + if k < n { geo[k].2 } else { 0.0 };
            }
            // Outer dimensions start at the virtual sharp, before the bending zone.
            x - if seg > 0 && seg - 1 < n { geo[seg - 1].3 } else { 0.0 }
        };
        let mut holes: Vec<FlatHole> = self
            .holes
            .iter()
            .filter(|h| h.segment < self.segments.len())
            .map(|h| FlatHole { at: start_of(h.segment) + h.at, across: h.across, diameter: h.diameter, slot: h.slot })
            .collect();
        if self.end_holes > 0.0 {
            let d = crate::panel::copper::end_hole_distance(self, rules).min(length / 2.0);
            holes.push(FlatHole { at: d, diameter: self.end_holes, ..Default::default() });
            holes.push(FlatHole { at: length - d, diameter: self.end_holes, ..Default::default() });
        }
        holes.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.across.total_cmp(&b.across)));
        // The web to the edges and between the holes ([`BarRules::min_web`]).
        let web = (rules.min_web * self.thickness).max(1.0);
        for h in &holes {
            let (x, d, half) = (h.at, h.diameter, h.length() / 2.0);
            if x - half < 0.0 || x + half > length {
                problems.push(tr_fmt!("Copper bar {}: hole Ø{} at {} mm is outside the bar", self.name, num(d), num(x)));
                continue;
            }
            if h.across.abs() + d / 2.0 + web > self.width / 2.0 + 1e-3 {
                problems.push(if h.across == 0.0 {
                    tr_fmt!("Copper bar {}: hole Ø{} is too large for a {} mm wide bar", self.name, num(d), num(self.width))
                } else {
                    tr_fmt!("Copper bar {}: hole Ø{} at {} mm, {} mm off the middle, is too close to the edge of the {} mm wide bar", self.name, num(d), num(x), num(h.across), num(self.width))
                });
            }
            // Holes deform within the bending zone and one thickness next to it.
            if let Some(b) = bends.iter().find(|b| (x - b.at).abs() < b.zone / 2.0 + self.thickness + half) {
                problems.push(tr_fmt!("Copper bar {}: hole Ø{} at {} mm is too close to bend {}", self.name, num(d), num(x), b.index + 1));
            }
        }
        for (i, a) in holes.iter().enumerate() {
            for b in &holes[i + 1..] {
                if hole_gap(a, b) < web - 1e-3 {
                    problems.push(tr_fmt!("Copper bar {}: the holes at {} mm and {} mm are less than {} mm apart", self.name, num(a.at), num(b.at), num(web)));
                }
            }
        }
        let sequence = bend_sequence(&bends, length);
        Flat { length, bends, holes, sequence, problems }
    }
}

#[cfg(test)]
mod tests;
