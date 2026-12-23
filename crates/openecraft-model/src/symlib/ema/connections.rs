//! The connection symbols of a window macro as native objects: T-nodes, angles and
//! double junctions become junctions of the page, interruption points the interruption
//! point symbol, connection definition points without graphic connection definition
//! points and structure boxes structure boxes. The arms of a connection symbol are the
//! directions of the connection points of its SPECIAL definition
//! (`user:eplan-lib:SPECIAL:<number>:<variant>`, read from a project export; an angle
//! without one has its own), turned with the placement; their order names the source, the
//! first and the second target.
use super::{xy, Frame, Variant};
use crate::geom::{p, P};
use crate::model::structure::{Dt, StructureBox};
use crate::model::{ConnDef, Junction, JunctionKind, SymbolInst, TeeDir};
use crate::symlib::UserSymbol;
use openecraft_parts::xml::Element;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The native objects of the connection records of a macro, in its coordinates.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Connections {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub junctions: Vec<Junction>,
    /// Interruption points: the built-in symbol `intr` with their names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub interruptions: Vec<SymbolInst>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conn_defs: Vec<ConnDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub structure_boxes: Vec<StructureBox>,
}

impl Connections {
    pub fn is_empty(&self) -> bool {
        self.junctions.is_empty() && self.interruptions.is_empty() && self.conn_defs.is_empty() && self.structure_boxes.is_empty()
    }
}

impl super::Reader<'_> {
    /// Maps a connection record (SPECIAL `number`) to its native object; false when it
    /// cannot be: a connection symbol without a definition that gives its directions.
    pub(super) fn connection(&mut self, el: &Element, f: Frame, number: &str) -> bool {
        let def = definition(el, number, self.mappings);
        let c = &mut self.result.connections;
        match number {
            "8" => {
                c.interruptions.push(interruption(el, f));
                self.interruption_directions.push(def.and_then(|d| directions(&d, f)).unwrap_or_default());
            }
            "45" => c.conn_defs.push(conn_def(f)),
            "2" => match structure_box(el, f) {
                Some(b) => c.structure_boxes.push(b),
                None => return false,
            },
            _ => match def.and_then(|d| junction(&d, f)) {
                Some(j) => c.junctions.push(j),
                None => return false,
            },
        }
        true
    }
}

/// The SPECIAL definition of a connection record (SPECIAL `number`): the mapped one, else
/// for an angle (70) its built-in one ([`angle`]).
fn definition(el: &Element, number: &str, mappings: &[UserSymbol]) -> Option<UserSymbol> {
    let variant = el.attribute("A1263").unwrap_or("0");
    let key = format!("user:eplan-lib:SPECIAL:{number}:{variant}");
    mappings.iter().find(|s| s.key == key).cloned().or_else(|| (number == "70").then(|| angle(variant)).flatten())
}

/// The angle (SPECIAL 70) of variants A to D: right and down, right and up, up and left, left
/// and down, as Festo's macros connect them. The mirrored variants are not known.
fn angle(variant: &str) -> Option<UserSymbol> {
    let arms: [u8; 2] = match variant {
        "0" => [2, 4],
        "1" => [2, 1],
        "2" => [1, 8],
        "3" => [8, 4],
        _ => return None,
    };
    Some(UserSymbol {
        key: format!("eplan:SPECIAL:70:{variant}"),
        pins: (1..=2).map(|i| crate::symlib::UserPin { pos: P::default(), label: i.to_string(), internal: false, ..Default::default() }).collect(),
        pin_directions: arms.into_iter().enumerate().collect(),
        ..Default::default()
    })
}

/// Whether [`super::Reader::connection`] maps a connection record (SPECIAL `number`)
/// to its native object (checked unturned).
pub(super) fn resolves(el: &Element, number: &str, mappings: &[UserSymbol]) -> bool {
    let f = Frame { origin: P::default(), x: p(1., 0.), y: p(0., -1.) };
    match number {
        "8" | "45" => true,
        "2" => structure_box(el, f).is_some(),
        _ => definition(el, number, mappings).and_then(|d| junction(&d, f)).is_some(),
    }
}

/// SPECIAL symbols that become native objects: T-nodes, angle, double junction,
/// interruption point, connection definition point without graphic, structure box.
pub(super) fn native(number: &str) -> bool {
    matches!(number, "64" | "66" | "67" | "72" | "70" | "69" | "8" | "45" | "2")
}

/// The page direction of a direction of a definition (up 1, right 2, down 4, left 8)
/// placed in `f`.
fn direction(bit: u8, f: Frame) -> Option<TeeDir> {
    let v = match bit {
        1 => p(0., -1.),
        2 => p(1., 0.),
        4 => p(0., 1.),
        8 => p(-1., 0.),
        _ => return None,
    };
    // Definitions are Y down, the frames of the macro Y up.
    let w = f.x * v.x - f.y * v.y;
    Some(match (w.x.abs() > w.y.abs(), w.x > 0., w.y > 0.) {
        (true, true, _) => TeeDir::Right,
        (true, false, _) => TeeDir::Left,
        (false, _, true) => TeeDir::Down,
        (false, _, false) => TeeDir::Up,
    })
}

/// The page directions of the connection points of a definition, in their order.
pub(super) fn directions(def: &UserSymbol, f: Frame) -> Option<Vec<TeeDir>> {
    (0..def.pins.len()).map(|i| direction(*def.pin_directions.get(&i)?, f)).collect()
}

/// A T-node, angle or double junction at the origin of `f`: two arms at a right angle
/// make a corner, three a T-junction whose source and targets are its first, second
/// and third connection point, four a crossing whose straight line is the first and
/// second point, the third the other target of the first and the fourth of the second.
/// A T-node or double junction with all points on one spot has no diagonal: a dot.
pub fn junction(def: &UserSymbol, f: Frame) -> Option<Junction> {
    let dirs = directions(def, f)?;
    if dirs.iter().collect::<BTreeSet<_>>().len() != dirs.len() {
        return None;
    }
    let pos = f.origin;
    let dot = def.pins.iter().all(|pin| pin.pos.same(def.pins[0].pos));
    let vertical = |d: &TeeDir| matches!(d, TeeDir::Up | TeeDir::Down);
    match dirs.as_slice() {
        [a, b] if vertical(a) != vertical(b) => {
            let (v, h) = if vertical(a) { (*a, *b) } else { (*b, *a) };
            Some(Junction::corner(pos, v, h))
        }
        [source, first, second] => {
            let stem = dirs.iter().copied().find(|d| !dirs.contains(&d.opposite()))?;
            (1..=4).map(|variant| Junction { id: 0, pos, kind: JunctionKind::Tee, dir: stem, variant, dot }).find(|j| {
                let links = j.links();
                [links[0].0, links[0].1, links[1].1] == [*source, *first, *second]
            })
        }
        [a, b, c, d] if *a == b.opposite() && *c == d.opposite() => {
            let pair = |x: TeeDir, y: TeeDir| if x < y { (x, y) } else { (y, x) };
            let want: BTreeSet<_> = [pair(*a, *b), pair(*a, *c), pair(*b, *d)].into();
            [TeeDir::Up, TeeDir::Left]
                .into_iter()
                .flat_map(|dir| [1, 2].map(|variant| Junction { id: 0, pos, kind: JunctionKind::Crossing, dir, variant, dot }))
                .find(|j| j.links().into_iter().map(|(x, y)| pair(x, y)).collect::<BTreeSet<_>>() == want)
        }
        _ => None,
    }
}

/// An interruption point at the origin of `f`, named by its identifier and counter;
/// [`orient`] turns it.
pub(super) fn interruption(el: &Element, f: Frame) -> SymbolInst {
    let props = el.child("P144").or_else(|| el.child("P150"));
    let label: String = ["P20013", "P20014"].into_iter().filter_map(|k| props.and_then(|p| p.attribute(k))).collect();
    SymbolInst { sym: "intr".into(), pos: f.origin, label, pins: vec![String::new()], ..Default::default() }
}

/// A connection definition point without graphic: its place; the connection properties
/// it carries are not read.
pub(super) fn conn_def(f: Frame) -> ConnDef {
    ConnDef { pos: f.origin, ..Default::default() }
}

/// A structure box: its rectangle (`A1631`, `A1632`) and the aspects it sets (functional
/// assignment, higher-level function, installation site and mounting location).
pub(super) fn structure_box(el: &Element, f: Frame) -> Option<StructureBox> {
    let corner = |key| match el.attribute(key) {
        Some(s) => xy(s).map(|q| f.at(q)),
        None => Some(f.origin),
    };
    let (a, b) = (corner("A1631")?, corner("A1632")?);
    let props = el.child("P144").or_else(|| el.child("P150"));
    let aspect = |key| props.and_then(|p| p.attribute(key)).unwrap_or_default().to_string();
    Some(StructureBox {
        a: p(a.x.min(b.x), a.y.min(b.y)),
        b: p(a.x.max(b.x), a.y.max(b.y)),
        structure: Dt { assignment: aspect("P1100"), function: aspect("P1200"), installation: aspect("P1300"), location: aspect("P1400"), ..Default::default() },
        ..Default::default()
    })
}

/// Turns every interruption point towards the nearest connection point of the macro
/// straight ahead in one of the directions it may connect in (`allowed`, by
/// interruption point; empty: any).
pub(super) fn orient(v: &mut Variant, allowed: &[Vec<TeeDir>]) {
    let mut points: Vec<P> = v.symbol.pins.iter().map(|pin| pin.pos).collect();
    points.extend(v.devices.iter().flat_map(|d| d.symbol.pins.iter().map(|pin| pin.pos)));
    points.extend(v.connections.junctions.iter().map(|j| j.pos));
    let others: Vec<P> = v.connections.interruptions.iter().map(|s| s.pos).collect();
    for (i, s) in v.connections.interruptions.iter_mut().enumerate() {
        let dirs = allowed.get(i).filter(|d| !d.is_empty()).cloned().unwrap_or_else(|| TeeDir::ALL.to_vec());
        let ahead = |d: TeeDir| {
            let u = d.vector();
            points
                .iter()
                .chain(others.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, q)| q))
                .filter_map(|q| {
                    let w = *q - s.pos;
                    let along = w.x * u.x + w.y * u.y;
                    ((w.x * u.y - w.y * u.x).abs() < 0.01 && along > 0.01).then_some(along)
                })
                .fold(f32::INFINITY, f32::min)
        };
        match dirs.into_iter().map(|d| (ahead(d), d)).filter(|(along, _)| along.is_finite()).min_by(|x, y| x.0.total_cmp(&y.0)) {
            // The symbol's connection point faces up, turned clockwise by `rot`.
            Some((_, d)) => s.rot = [TeeDir::Up, TeeDir::Right, TeeDir::Down, TeeDir::Left].iter().position(|x| *x == d).unwrap_or(0) as u8,
            None => {
                v.warnings.insert(format!("interruption point {}: no connection point in line", s.label));
            }
        }
    }
}
