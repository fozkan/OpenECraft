//! Constraints between panel items (ADR 0011, roadmap 2.26, `docs/architecture/layout-3d.md`):
//! records of an enclosure that say how points of two items lie to each other. They are
//! evaluated on the places the items have; nothing moves by them until there is a solver
//! (roadmap 6.17).

use super::{device_rotation, face_point, pairs, Enclosure, PanelItem};
use crate::issue::{Issue, Severity};
use crate::model::panel::{Axis, Constraint, ConstraintKind, ConstraintRef};
use crate::model::Project;
use openecraft_i18n::tr_fmt;

/// Key of the point every item has: its left top corner on its mounting surface.
pub const ORIGIN: &str = "origin";

/// How far off a constraint may be: mm or degrees.
const TOLERANCE: f32 = 0.01;

/// What a constraint measures on the present places of its items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evaluation {
    /// `distance`, `offset`: mm; `angle`: degrees; the others: how far off, mm.
    pub measured: f32,
    /// How far it is from holding: mm, `angle`: degrees.
    pub off: f32,
}

impl Evaluation {
    pub fn holds(&self) -> bool {
        self.off <= TOLERANCE
    }
}

/// The point `key` of an item in enclosure coordinates: [`ORIGIN`], or one of its handles or
/// mounting points ([`pairs`]).
pub fn point(e: &Enclosure, item: &PanelItem, key: &str) -> Option<[f32; 3]> {
    let on_face = match key {
        ORIGIN => [item.x, item.y, item.z],
        _ => pairs::handles(item, item.rail_vertical).into_iter().chain(pairs::receivers(item)).find(|m| m.key == key && m.to.is_none())?.at,
    };
    Some(face_point(e, item.face, on_face))
}

/// How an item is turned on its face, degrees; a rail, duct or busbar that runs down is turned by 90,
/// whatever [`PanelItem::rotation`] says: it is drawn along its longer side.
pub(super) fn turned(prj: &Project, item: &PanelItem) -> f32 {
    if item.kind.is_profile() {
        return if item.horizontal() { 0.0 } else { 90.0 };
    }
    device_rotation(prj, item).degrees() as f32
}

/// What the constraint measures now; `None` when an item or a point it names does not exist
/// (or the record is not complete).
pub fn evaluate(prj: &Project, e: &Enclosure, c: &Constraint) -> Option<Evaluation> {
    let at = |r: &ConstraintRef| point(e, e.item(r.item)?, &r.point);
    let apart = |a: [f32; 3], b: [f32; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let length = |d: [f32; 3]| d.iter().map(|v| v * v).sum::<f32>().sqrt();
    let along = |d: [f32; 3], axis: Axis| d[axis as usize];
    let same = |measured: f32| Evaluation { measured, off: measured };
    let to_value = |measured: f32| Evaluation { measured, off: (measured - c.value).abs() };
    match (c.kind, c.refs.as_slice()) {
        (ConstraintKind::Fix, [r]) => Some(same(length(apart(c.at?, at(r)?)))),
        (ConstraintKind::Fix, _) => None,
        (kind, [a, b]) => {
            let d = apart(at(a)?, at(b)?);
            Some(match kind {
                ConstraintKind::Align => same(along(d, c.axis?).abs()),
                ConstraintKind::Distance => to_value(c.axis.map_or_else(|| length(d), |axis| along(d, axis).abs())),
                ConstraintKind::Offset => to_value(along(d, c.axis?)),
                ConstraintKind::Angle => {
                    let measured = (turned(prj, e.item(b.item)?) - turned(prj, e.item(a.item)?)).rem_euclid(360.0);
                    let off = (measured - c.value).rem_euclid(360.0);
                    Evaluation { measured, off: off.min(360.0 - off) }
                }
                ConstraintKind::Coincide | ConstraintKind::Fix => same(length(d)),
            })
        }
        _ => None,
    }
}

/// The constraints of an item `old` that was replaced by `new` (a device placed anew).
pub fn replace_item(e: &mut Enclosure, old: u64, new: u64) {
    e.constraints.iter_mut().flat_map(|c| &mut c.refs).filter(|r| r.item == old).for_each(|r| r.item = new);
}

/// A warning for each driving constraint that does not hold or names an item that is gone.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for e in &prj.layout.enclosures {
        for c in e.constraints.iter().filter(|c| c.driving) {
            let (kind, id) = (c.kind.key(), c.id);
            let issue = match evaluate(prj, e, c) {
                Some(found) if found.holds() => continue,
                Some(found) => {
                    let name = |r: &ConstraintRef| e.item(r.item).map(|i| [&i.tag, &i.part].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_else(|| i.id.to_string())).unwrap_or_default();
                    let items = c.refs.iter().map(name).collect::<Vec<_>>().join(", ");
                    let off = if c.kind == ConstraintKind::Angle { format!("{}°", rounded(found.off)) } else { tr_fmt!("{} mm", rounded(found.off)) };
                    crate::issue!(Severity::Warning, None, "{}: the constraint {} ({}) of {} is off by {}", e.name, id, kind, items, off)
                }
                None => crate::issue!(Severity::Warning, None, "{}: the constraint {} ({}) names an item or a point that does not exist", e.name, id, kind),
            };
            v.push(issue.about([id]).discriminated("constraint"));
        }
    }
    v
}

/// To hundredths.
fn rounded(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests;
