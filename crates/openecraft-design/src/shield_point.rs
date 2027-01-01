//! Connection points of cable shields (issue #2749): a symbol [`SymbolInst::is_shield_point`] stands for one end of a
//! shield of a cable, which it names by the id of the shield row. Wired to a terminal, the connection list shows the
//! shield of the cable there; the netlist joins all points of one shield.

use crate::issue::{Issue, Severity};
use crate::model::line::{Shield, ShieldExtent};
use crate::model::routing3d::ShieldEnds;
use crate::model::*;
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;

/// The designation of the connection point of the shield `id` of `cable`: its name, else `SH`, numbered after the first.
pub fn designation(cable: &Cable, id: u64) -> String {
    let at = cable.shields.iter().position(|s| s.id == id).unwrap_or(0);
    match cable.shields.get(at).map_or("", |s| s.name.trim()) {
        "" if at == 0 => "SH".into(),
        "" => format!("SH{}", at + 1),
        name => name.into(),
    }
}

/// Binds the shield point `symbol` to the shield `shield` of the cable `cable`; without `shield` to the overall shield,
/// else to the only one. An empty `cable` leaves it without one. A shield that only the type of the cable names gets its
/// row. Gives the id of the shield.
pub fn choose(prj: &mut Project, symbol: u64, cable: &str, shield: Option<u64>) -> Result<u64, String> {
    let (page, at) = prj.pages.iter().enumerate().find_map(|(page, p)| Some((page, p.symbols.iter().position(|s| s.id == symbol)?))).ok_or_else(|| tr_fmt!("No symbol with id {}", symbol))?;
    if !prj.pages[page].symbols[at].is_shield_point() {
        return Err(tr_fmt!("Symbol {} is no cable shield", symbol));
    }
    if cable.is_empty() {
        prj.pages[page].symbols[at].set_shield("", 0);
        return Ok(0);
    }
    let index = prj.cables.iter().position(|c| c.tag == cable).ok_or_else(|| tr_fmt!("No cable {}", cable))?;
    let id = match shield {
        Some(id) => prj.cables[index].shields.iter().find(|s| s.id == id && s.extent != ShieldExtent::None).map(|s| s.id).ok_or_else(|| tr_fmt!("No shield {} on cable {}", id, cable))?,
        None => {
            if prj.cables[index].is_shielded() && prj.cables[index].overall_shield().is_none() {
                let id = prj.new_id();
                prj.cables[index].set_shielded(true, || id);
            }
            only_shield(&prj.cables[index])?
        }
    };
    let name = designation(&prj.cables[index], id);
    let s = &mut prj.pages[page].symbols[at];
    s.set_shield(cable, id);
    s.pins = vec![name];
    Ok(id)
}

fn only_shield(cable: &Cable) -> Result<u64, String> {
    let all: Vec<&Shield> = cable.shields.iter().filter(|s| s.extent != ShieldExtent::None).collect();
    match (all.iter().find(|s| s.extent == ShieldExtent::All), &all[..]) {
        (Some(s), _) | (None, [s]) => Ok(s.id),
        (None, []) => Err(tr_fmt!("Cable {} has no shield: add one first", cable.tag)),
        _ => Err(tr_fmt!("Cable {} has several shields: give the id of one", cable.tag)),
    }
}

/// The points of the shield `id` of the cable `cable` take its designation in place of `old`; one typed by hand stays.
pub fn redesignate(prj: &mut Project, cable: usize, id: u64, old: &str) {
    let new = designation(&prj.cables[cable], id);
    for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| s.shield == id && s.is_shield_point()) {
        s.pins.iter_mut().filter(|d| *d == old).for_each(|d| d.clone_from(&new));
    }
}

/// Shield points without a cable or with a shield that is gone, and shields drawn at other ends than they are set to.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    let mut drawn: BTreeMap<u64, Vec<(usize, &SymbolInst)>> = BTreeMap::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, pg)| prj.analysed(pg)) {
        for s in pg.symbols.iter().filter(|s| s.is_shield_point() && !s.is_placement()) {
            if s.shield == 0 || s.tag.is_empty() {
                v.push(crate::issue!(Severity::Warning, Some((pi, s.id)), "Cable shield on page {}: no cable is chosen", pg.name).discriminated(""));
            } else {
                drawn.entry(s.shield).or_default().push((pi, s));
            }
        }
    }
    for (id, points) in drawn {
        let (pi, s) = points[0];
        let target = Some((pi, s.id));
        let Some((c, shield)) = prj.cables.iter().find_map(|c| Some((c, c.shields.iter().find(|x| x.id == id)?))) else {
            v.push(crate::issue!(Severity::Warning, target, "{}: the shield of this symbol is no longer there", s.tag).discriminated(id.to_string()));
            continue;
        };
        if shield.extent == ShieldExtent::None {
            v.push(crate::issue!(Severity::Warning, target, "{}: a shield is drawn, but the cable is set to have none", c.tag).discriminated(id.to_string()));
            continue;
        }
        let set = match shield.ends {
            ShieldEnds::Both => 2,
            ShieldEnds::First | ShieldEnds::Second => 1,
            ShieldEnds::None => 0,
        };
        // Only the ends of the overall shield can be set, and both is what nobody set: fewer points are a hint.
        let fewer = points.len() < set && c.overall_shield().is_some_and(|o| o.id == id);
        if points.len() > set || fewer {
            let severity = if fewer { Severity::Info } else { Severity::Warning };
            v.push(crate::issue!(severity, target, "{}: shield {} is drawn at {} points, but its ends are set to: {}", c.tag, designation(c, id), points.len(), shield.ends.title()).about([c.id, id]).discriminated(id.to_string()));
        }
    }
    v
}

#[cfg(test)]
mod tests;
