//! The core rows of the cables written from the wires (plan 2.29, PR 2): until the readers
//! move to the rows (PR 3) the cable and core of a wire are what the drawing says, and the
//! row of that core holds the key of the connection the wire belongs to. Every edit that
//! changes the cable or core of a wire syncs the rows in its step ([`follow`]); a project
//! read from files without rows gets them when it is opened ([`migrate`]).

use crate::model::connection::ConnectionKey;
use crate::model::{Page, Project};
use crate::netlist::Netlist;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Writes the key of every connection whose wires name a cable and a core into the row of
/// that core, made where it is missing; a row that carried the key before for another core
/// is freed. Rows of cores no wire names are kept (assigned by a command). Whether a row
/// changed.
pub fn sync(prj: &mut Project) -> bool {
    if !prj.pages.iter().flat_map(|pg| &pg.wires).any(|w| !w.cable.is_empty() && !w.core.is_empty()) {
        return false;
    }
    let carried: Vec<(String, String, ConnectionKey)> = {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        // Only the nets of the wires that name a core, and of the pre-planned points that may name
        // a drawn one: the connections of a whole large project cost minutes and gigabytes.
        let wires = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.cable.is_empty() && !w.core.is_empty()).filter_map(|w| open.wire_net.get(&w.id));
        let planned = prj.pages.iter().flat_map(|pg| &pg.conn_defs).filter_map(|cd| cd.planned()).filter_map(|(from, _)| open.pin_net.get(&(from.0, from.1)));
        let nets: HashSet<usize> = wires.chain(planned).copied().collect();
        crate::netlist::connections_of(prj, &nl, &open, |i| nets.contains(&i)).into_iter().filter(|c| !c.cable.is_empty() && !c.core.is_empty()).map(|c| (c.cable, c.core, c.key)).collect()
    };
    let mut changed = false;
    for (tag, core, key) in carried {
        let Some(i) = prj.cables.iter().position(|c| c.tag == tag) else { continue };
        let cable = &prj.cables[i];
        if cable.core_row(&core).is_some_and(|r| r.connection == Some(key)) || !cable.core_list().contains(&core) {
            continue;
        }
        for r in prj.cables.iter_mut().flat_map(|c| &mut c.core_rows).filter(|r| r.connection == Some(key)) {
            r.connection = None;
        }
        let id = if prj.cables[i].core_row(&core).is_some() { 0 } else { prj.new_id() };
        if let Some(row) = prj.cables[i].core_row_mut(&core, || id) {
            row.connection = Some(key);
            changed = true;
        }
    }
    changed
}

/// Once, for a project read from files: [`sync`] when a wire names a core of a cable whose
/// row carries no connection. Whether a row changed.
pub fn migrate(prj: &mut Project) -> bool {
    let cables: HashMap<&str, &crate::model::Cable> = prj.cables.iter().map(|c| (c.tag.as_str(), c)).collect();
    let unsynced = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.core.is_empty()).any(|w| {
        cables.get(w.cable.as_str()).is_some_and(|c| !c.core_row(&w.core).is_some_and(|r| r.connection.is_some()) && c.core_list().contains(&w.core))
    });
    unsynced && sync(prj)
}

/// The id, cable and core of the wires and pre-planned points of `page` that name one.
fn named_on(page: &Page) -> impl Iterator<Item = (u64, &String, &String)> {
    let wires = page.wires.iter().map(|w| (w.id, &w.cable, &w.core));
    let planned = page.conn_defs.iter().filter(|cd| cd.planned().is_some()).map(|cd| (cd.id, &cd.cable, &cd.core));
    wires.chain(planned).filter(|(_, cable, core)| !cable.is_empty() || !core.is_empty())
}

/// After a change since `before` (one undo step): when it changed the cable or core of a
/// wire or of a pre-planned point, the rows follow ([`sync`]), and the row of a core none names any more is freed.
/// `pages`: the change touched these pages only.
pub fn follow(prj: &mut Project, before: &Project, pages: Option<&[u64]>) {
    if prj.cables.is_empty() {
        return;
    }
    let assigned = |p: &Project| -> BTreeSet<(u64, u64, String, String)> {
        p.pages
            .iter()
            .filter(|pg| pages.is_none_or(|ids| ids.contains(&pg.id)))
            .flat_map(|pg| named_on(pg).map(move |(id, cable, core)| (pg.id, id, cable.clone(), core.clone())))
            .collect()
    };
    if assigned(prj) == assigned(before) {
        return;
    }
    let named = |p: &Project| -> BTreeSet<(String, String)> { p.pages.iter().flat_map(named_on).filter(|(.., core)| !core.is_empty()).map(|(_, cable, core)| (cable.clone(), core.clone())).collect() };
    let now = named(prj);
    for (tag, core) in named(before).difference(&now) {
        if let Some(row) = prj.cables.iter_mut().filter(|c| c.tag == *tag).flat_map(|c| &mut c.core_rows).find(|r| r.name == *core) {
            row.connection = None;
        }
    }
    sync(prj);
}

#[cfg(test)]
mod tests;
