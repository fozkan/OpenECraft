//! The shields drawn at cable definition lines: with a name the drawn shield is the one of that name
//! of the cable ([`crate::model::line::Shield`]), at every line and on every page that gives the name,
//! and covers the cores these lines cross.

use crate::cabledef;
use crate::issue::{Issue, Severity};
use crate::model::line::{Shield, ShieldExtent};
use crate::model::*;
use crate::netlist::{self, Connection, WireCores};
use crate::shield_point;
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;

/// The cores of its cable the line `def` of page row `page` crosses, in order from its start. `cores`: the cores the
/// wires show ([`netlist::wire_cores`]).
fn crossed_cores(prj: &Project, cores: &WireCores, page: usize, def: &CableDef) -> Vec<String> {
    let pg = &prj.pages[page];
    let mut v: Vec<String> = Vec::new();
    for id in cabledef::crossed_wires(pg, def.a, def.b) {
        let own = || pg.wires.iter().find(|w| w.id == id).map_or(("", ""), |w| (w.cable.as_str(), w.core.as_str()));
        let (cable, core) = cores.get(&(page, id)).copied().filter(|c| !c.0.is_empty()).unwrap_or_else(own);
        if cable == def.cable && !core.is_empty() && !v.iter().any(|c| c == core) {
            v.push(core.to_string());
        }
    }
    v
}

/// The row a drawn shield of the name stands for: a row of extent `none` is no shield.
fn row<'a>(cable: &'a Cable, name: &str) -> Option<&'a Shield> {
    cable.shields.iter().find(|s| s.name == name && s.extent != ShieldExtent::None)
}

/// Draws a shield at the definition line `id` of page row `page`. With a `name` it is the shield of that name of the
/// cable: a new one over the cores the line crosses, or the one the cable has, which takes the cores it lacks when it is
/// one over single cores. Another name on the only line that shows a shield renames the shield, unless the cable has one
/// of that name. Gives the id of the shield; `None` without a name.
pub fn show(prj: &mut Project, connections: &[Connection], page: usize, id: u64, name: &str) -> Result<Option<u64>, String> {
    let name = name.trim();
    let def = prj.pages[page].cable_defs.iter().find(|d| d.id == id).cloned().ok_or_else(|| tr_fmt!("No cable definition {}", id))?;
    let mut shield = None;
    if !name.is_empty() {
        let index = prj.cables.iter().position(|c| c.tag == def.cable).ok_or_else(|| tr_fmt!("No cable {}", def.cable))?;
        let crossed = crossed_cores(prj, &netlist::wire_cores(connections), page, &def);
        let elsewhere = prj.pages.iter().flat_map(|p| &p.cable_defs).any(|d| d.id != id && d.shield && d.cable == def.cable && d.shield_name == def.shield_name);
        if row(&prj.cables[index], name).is_none() && def.shield && !def.shield_name.is_empty() && !elsewhere {
            if let Some(id) = row(&prj.cables[index], &def.shield_name).map(|s| s.id) {
                let old = shield_point::designation(&prj.cables[index], id);
                prj.cables[index].shields.iter_mut().filter(|s| s.id == id).for_each(|s| s.name = name.to_string());
                shield_point::redesignate(prj, index, id, &old);
            }
        }
        let known = row(&prj.cables[index], name).map(|s| (s.id, s.extent));
        if known.is_none() && crossed.is_empty() {
            return Err(tr_fmt!("The line crosses no core of cable {}: a new shield needs the cores it covers", def.cable));
        }
        let new = known.is_none();
        let (row_id, extent) = known.unwrap_or_else(|| (prj.new_id(), ShieldExtent::Group));
        if new {
            prj.cables[index].shields.push(Shield { id: row_id, name: name.to_string(), extent, ..Default::default() });
        }
        if extent == ShieldExtent::Group {
            for core in &crossed {
                cover(prj, index, row_id, core);
            }
        }
        shield = Some(row_id);
    }
    if let Some(d) = prj.pages[page].cable_defs.iter_mut().find(|d| d.id == id) {
        (d.shield, d.shield_name) = (true, name.to_string());
    }
    Ok(shield)
}

/// The shield `id` of the cable at `index` covers `core` too.
fn cover(prj: &mut Project, index: usize, id: u64, core: &str) {
    let known = prj.cables[index].core_row(core).map(|r| r.id);
    let row = known.or_else(|| {
        let new = prj.new_id();
        prj.cables[index].core_row_mut(core, || new).map(|r| r.id)
    });
    if let Some((row, s)) = row.zip(prj.cables[index].shields.iter_mut().find(|s| s.id == id)) {
        if !s.cores.contains(&row) {
            s.cores.push(row);
        }
    }
}

/// Takes the drawn shield off the line; the cable keeps its shield.
pub fn hide(prj: &mut Project, page: usize, id: u64) {
    if let Some(d) = prj.pages[page].cable_defs.iter_mut().find(|d| d.id == id) {
        (d.shield, d.shield_name) = (false, String::new());
    }
}

/// After a shield `name` of `cable` was removed: the lines that showed it show none, unless another shield of the
/// cable has the name.
pub fn forget(prj: &mut Project, cable: &str, name: &str) {
    if name.is_empty() || prj.cable(cable).is_some_and(|c| row(c, name).is_some()) {
        return;
    }
    let shows = |d: &CableDef| d.cable == cable && d.shield_name == name;
    // Looked at first: a page written to is no longer shared.
    for pg in prj.pages.iter_mut().filter(|pg| pg.cable_defs.iter().any(shows)) {
        for d in pg.cable_defs.iter_mut().filter(|d| shows(d)) {
            (d.shield, d.shield_name) = (false, String::new());
        }
    }
}

/// The drawn shields with a name the cable has no shield of, and those over a core their shield does not cover.
pub fn problems(prj: &Project, connections: &[Connection]) -> Vec<Issue> {
    let named = |d: &&CableDef| d.shield && !d.shield_name.is_empty();
    let mut v = Vec::new();
    if !prj.pages.iter().any(|p| p.cable_defs.iter().any(|d| named(&d))) {
        return v;
    }
    let cores = netlist::wire_cores(connections);
    let mut cables: BTreeMap<&str, &Cable> = BTreeMap::new();
    for c in &prj.cables {
        cables.entry(&c.tag).or_insert(c);
    }
    for (pi, pg) in prj.pages.iter().enumerate() {
        for d in pg.cable_defs.iter().filter(named) {
            // A line of an unknown cable is reported by the check of the definition lines.
            let Some(&cable) = cables.get(d.cable.as_str()) else { continue };
            let target = Some((pi, d.id));
            let Some(s) = row(cable, &d.shield_name) else {
                v.push(crate::issue!(Severity::Warning, target, "The shield {} drawn on page {} is not a shield of cable {}", d.shield_name, pg.name, d.cable));
                continue;
            };
            let covers = |core: &String| s.extent != ShieldExtent::Group || cable.core_row(core).is_some_and(|r| s.cores.contains(&r.id));
            let open: Vec<String> = crossed_cores(prj, &cores, pi, d).into_iter().filter(|c| !covers(c)).collect();
            if !open.is_empty() {
                v.push(crate::issue!(Severity::Warning, target, "The shield {} of cable {} is drawn on page {} over cores it does not cover: {}", d.shield_name, d.cable, pg.name, open.join(" ")));
            }
        }
    }
    v
}
