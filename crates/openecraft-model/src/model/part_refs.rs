//! The part references of a device as rows with ids of their own (roadmap 2.22 PR 2, plan
//! `docs/roadmap/plans/2-22-part-references.md`): `DeviceData::parts`, each [`PartRef`] with an
//! `id`, a `role` and, for an accessory, the row it accompanies (`accessory_of`).
//!
//! The rows stay in the row of their device, which is kept under the device's hidden id
//! (`ByDevice`), so a rename moves nothing here. A row written without an id (by a writer, an
//! older file or a clip) gets one when the project syncs its ids ([`settle`]), with its role from
//! the part data: an accessory part accompanies the row whose part it fits, the first other row
//! is the main part, the rest are further parts. A row whose id another row has already (a pasted
//! clip) gets a new one, its accessories follow it.

use super::{ByDevice, DeviceData};
use openecraft_parts::{Part, PartRef, PartRole};
use std::collections::{BTreeMap, BTreeSet};

/// Whether every row has an id of its own and every accessory a row it accompanies, at the end of
/// its chain of accessories a row that is no accessory ([`held`]).
pub fn settled<'a>(devices: impl Iterator<Item = &'a DeviceData>) -> bool {
    let mut seen = BTreeSet::new();
    devices.into_iter().all(|d| {
        d.parts.iter().all(|r| r.id != 0 && seen.insert(r.id))
            && d.parts.iter().all(|r| r.role != PartRole::Accessory || held(&d.parts, r))
            && d.parts.iter().filter(|r| r.role == PartRole::Main).count() <= 1
    })
}

/// Gives the rows without an id, or with one taken already, a new id from `new_id`, and the rows
/// it numbers their role; an accessory without the row it accompanies is attached again. `parts`
/// finds the part data of a number. The rows of the devices that are settled stay shared.
pub fn settle<'a>(devices: &mut ByDevice<DeviceData>, parts: &dyn Fn(&str) -> Option<&'a Part>, new_id: &mut dyn FnMut() -> u64) {
    let mut seen = BTreeSet::new();
    let loose: BTreeSet<String> = devices
        .iter()
        .filter(|(_, d)| {
            let own_ids = d.parts.iter().fold(true, |ok, r| (r.id != 0 && seen.insert(r.id)) & ok);
            let main = d.parts.iter().filter(|r| r.role == PartRole::Main).count();
            let lacks_main = main == 0 && d.parts.iter().any(may_be_main);
            !own_ids || main > 1 || lacks_main || d.parts.iter().any(|r| r.role == PartRole::Accessory && !held(&d.parts, r))
        })
        .map(|(tag, _)| tag.clone())
        .collect();
    seen = devices.iter().filter(|(tag, _)| !loose.contains(*tag)).flat_map(|(_, d)| d.parts.iter().map(|r| r.id)).collect();
    for (_, d) in devices.iter_mut().filter(|(tag, _)| loose.contains(*tag)) {
        let mut renamed = BTreeMap::new();
        for r in d.parts.iter_mut() {
            if r.id == 0 || !seen.insert(r.id) {
                let id = new_id();
                if r.id == 0 {
                    r.role = role(parts(&r.number), r.total || !r.of_device());
                } else {
                    renamed.insert(r.id, id);
                }
                r.id = id;
                seen.insert(id);
            }
        }
        for r in d.parts.iter_mut() {
            if let Some(id) = renamed.get(&r.accessory_of) {
                r.accessory_of = *id;
            }
        }
        // At most one main part: the first one stays.
        let mut main = false;
        for r in d.parts.iter_mut().filter(|r| r.role == PartRole::Main) {
            if std::mem::replace(&mut main, true) {
                r.role = PartRole::Further;
            }
        }
        if !main {
            if let Some(r) = d.parts.iter_mut().find(|r| may_be_main(r)) {
                r.role = PartRole::Main;
            }
        }
        attach(&mut d.parts, parts);
    }
}

/// Whether a further part can be the main part: not one counted for the whole device, nor one on
/// the pins of a plug.
fn may_be_main(r: &PartRef) -> bool {
    r.role == PartRole::Further && !r.total && r.of_device()
}

/// The role of a new row from its part data.
fn role(part: Option<&Part>, total: bool) -> PartRole {
    match part {
        Some(p) if p.accessory => PartRole::Accessory,
        _ if total => PartRole::Further,
        _ => PartRole::Main,
    }
}

/// Whether the accessory row `r` leads through the rows it accompanies, an accessory of an accessory
/// too, to a row that is no accessory; not for a row that is gone or a cycle.
fn held(rows: &[PartRef], r: &PartRef) -> bool {
    let mut at = r;
    for _ in 0..rows.len() {
        if at.role != PartRole::Accessory {
            return true;
        }
        match rows.iter().find(|m| m.id == at.accessory_of && m.id != at.id) {
            Some(next) => at = next,
            None => return false,
        }
    }
    at.role != PartRole::Accessory
}

/// Gives every accessory that accompanies no row of the device ([`held`]) the first row whose part
/// it fits, else the main row; an accessory of a device without other rows becomes a further part.
fn attach<'a>(rows: &mut [PartRef], parts: &dyn Fn(&str) -> Option<&'a Part>) {
    let holders: Vec<(u64, String)> = rows.iter().filter(|r| r.role != PartRole::Accessory).map(|r| (r.id, r.number.clone())).collect();
    let view: &[PartRef] = rows;
    let loose: Vec<usize> = (0..view.len()).filter(|&i| view[i].role == PartRole::Accessory && !held(view, &view[i])).collect();
    for i in loose {
        let r = &mut rows[i];
        let fits = |number: &str| {
            let listed = |p: &Part| p.accessories.iter().any(|n| *n == r.number || parts(n).is_some_and(|l| l.is_accessory_list() && l.components.iter().any(|c| c.number == r.number)));
            parts(&r.number).is_some_and(|a| a.fits.iter().any(|f| f == number)) || parts(number).is_some_and(listed)
        };
        match holders.iter().find(|(_, n)| fits(n)).or(holders.first()) {
            Some((id, _)) => r.accessory_of = *id,
            None => {
                r.role = PartRole::Further;
                r.accessory_of = 0;
            }
        }
    }
}

/// Gives the rows of a device copied into a project new ids, their accessories following them; the
/// rows of the original keep theirs. Rows without an id stay so ([`settle`] gives them one).
pub fn renew(rows: &mut [PartRef], new_id: &mut dyn FnMut() -> u64) {
    let ids: BTreeMap<u64, u64> = rows.iter().filter(|r| r.id != 0).map(|r| (r.id, new_id())).collect();
    for r in rows.iter_mut() {
        r.id = ids.get(&r.id).copied().unwrap_or(r.id);
        r.accessory_of = ids.get(&r.accessory_of).copied().unwrap_or(r.accessory_of);
    }
}

/// Removes the row `id` with its accessories ([`with_accessories`]); gives the part numbers removed,
/// none for an id the rows do not have. The one way the command line and the editor remove a row.
pub fn remove(rows: &mut Vec<PartRef>, id: u64) -> Vec<String> {
    let gone = with_accessories(rows, id);
    let removed = rows.iter().filter(|r| r.id != 0 && gone.contains(&r.id)).map(|r| r.number.clone()).collect();
    rows.retain(|r| r.id == 0 || !gone.contains(&r.id));
    removed
}

/// The accessories of the row `id`, at any depth, and the row itself: what removing it removes.
pub fn with_accessories(rows: &[PartRef], id: u64) -> BTreeSet<u64> {
    let mut out = BTreeSet::from([id]);
    while let Some(next) = rows.iter().find(|r| r.role == PartRole::Accessory && out.contains(&r.accessory_of) && !out.contains(&r.id)) {
        out.insert(next.id);
    }
    out
}

#[cfg(test)]
mod tests;
