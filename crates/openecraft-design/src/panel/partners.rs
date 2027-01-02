//! The devices an item is connected with while it is moved or placed (roadmap F16.2).

use super::{item_box, DeviceItems, Face, ItemKind, PanelItem};
use crate::geom::P;
use crate::model::Project;
use crate::netlist::{Connection, PinRef};
use crate::parts::vec3::V3;
use std::collections::{HashMap, HashSet};

/// A device that stays and is connected with one that moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Partner {
    /// Which of the moving ones it is connected with.
    pub of: usize,
    pub face: Face,
    /// The middle of it on its face.
    pub at: P,
    /// The middle of its box, enclosure coordinates.
    pub middle: V3,
}

/// The devices in enclosure `ei` that are connected with the `moving` ones: an item by its id, or a device that has none
/// yet by 0 and its tag. Each once, however many connections there are. Walks all of `conns`: to be called once per move.
pub fn partners(prj: &Project, conns: &[Connection], ei: usize, moving: &[(u64, String)]) -> Vec<Partner> {
    let Some(e) = prj.layout.enclosures.get(ei) else { return Vec::new() };
    let new: Vec<PanelItem> = moving.iter().filter(|m| m.0 == 0).map(|(_, tag)| PanelItem { kind: ItemKind::Device, tag: tag.clone(), ..Default::default() }).collect();
    let mut items = DeviceItems::new(&prj.layout);
    for it in &new {
        items.0.insert(&it.tag, vec![(ei, it)]);
    }
    let index: HashMap<(u64, &str), usize> = moving.iter().enumerate().map(|(k, (id, tag))| ((*id, tag.as_str()), k)).collect();
    // The analysis can be older than the project.
    let item = |pin: PinRef| items.locate(prj, prj.pages.get(pin.page)?.symbols.get(pin.sym)?);
    let mut seen: HashSet<(usize, u64)> = HashSet::new();
    let mut out = Vec::new();
    // Terminals joined by a jumper or the mounting rail take no wire.
    for c in conns.iter().filter(|c| c.joint.is_empty()) {
        let (Some((ea, a)), Some((eb, b))) = (item(c.a), item(c.b)) else { continue };
        let of = |it: &PanelItem| index.get(&(it.id, it.tag.as_str())).copied();
        let (of, k, it) = match (of(a), of(b)) {
            (Some(of), None) => (of, eb, b),
            (None, Some(of)) => (of, ea, a),
            _ => continue,
        };
        if k == ei && seen.insert((of, it.id)) {
            let (lo, hi) = item_box(e, it);
            out.push(Partner { of, face: it.face, at: it.center(), middle: [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0) });
        }
    }
    out
}

#[cfg(test)]
mod tests;
