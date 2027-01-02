//! Choosing the part of an area of a terminal strip (roadmap F08.5): which terminal parts fit the terminals from a main
//! terminal to the next one, and the connection point designations their function templates give. Nothing outside the
//! area is looked at or changed.

use super::areas::{areas, templates, Area};
use super::distributed::drawings;
use super::{is_pe_part, is_pe_symbol, is_terminal_part, part_by_number, part_levels, symbol_of, Terminal, OFF_PAGE};
use crate::model::{Project, SymbolInst};
use crate::parts::Part;
use openecraft_i18n::{tr, tr_fmt};

/// What the terminals of an area need of its part.
pub struct Wanted {
    /// Each terminal in strip order: key, connection points drawn, PE.
    terminals: Vec<(String, usize, bool)>,
}

/// The area a part chosen at terminal `id` of `strip` is for: from that terminal to the next main terminal.
pub fn area_from(prj: &Project, strip: &str, id: u64) -> Result<Area, String> {
    if prj.strips.get(strip).is_some_and(|d| d.no_main_terminals) {
        return Err(tr_fmt!("Strip {} does not use main terminals: its parts are those of the whole strip", strip));
    }
    let mut found = areas(prj, strip).into_iter().find(|a| a.terminals.iter().any(|t| t.id == id)).ok_or_else(|| tr_fmt!("No terminal {} on strip {}", id, strip))?;
    if found.main != Some(id) {
        let at = found.terminals.iter().position(|t| t.id == id).unwrap_or_default();
        found = Area { main: Some(id), part: String::new(), templates: 0, terminals: found.terminals.split_off(at) };
    }
    Ok(found)
}

/// The connection points each of the drawings `drawn` of a terminal shows, by their places: all of them, but in one of
/// several drawings that names some of its points only those (as [`super::distributed::findings`] reads them).
fn points(prj: &Project, drawn: &[&SymbolInst]) -> Vec<Vec<usize>> {
    let of = |s: &&SymbolInst| {
        let all = 0..prj.symbol(&s.sym).map_or(0, |d| d.pins.len());
        let named: Vec<usize> = all.clone().filter(|&i| s.pins.get(i).is_some_and(|p| !p.is_empty())).collect();
        if drawn.len() > 1 && !named.is_empty() { named } else { all.collect() }
    };
    drawn.iter().map(of).collect()
}

/// What `area` needs of its part ([`Wanted::fits`]).
pub fn wanted(prj: &Project, area: &Area) -> Wanted {
    let pieces = prj.pieces();
    let of = |t: &Terminal| (t.key.clone(), points(prj, &drawings(prj, t, &pieces)).iter().map(Vec::len).sum(), is_pe_symbol(prj, &symbol_of(prj, t).sym));
    Wanted { terminals: area.terminals.iter().map(of).collect() }
}

/// The connection points of terminal `i` of a device with `part`; empty where the part does not say them for one level.
fn template_points(part: &Part, i: usize) -> Vec<String> {
    match part.functions.as_slice() {
        [one] if part_levels(part) == 1 && i == 0 => one.pin_list(),
        [_] => Vec::new(),
        all => all.get(i).map(|f| f.pin_list()).unwrap_or_default(),
    }
}

impl Wanted {
    /// The function templates `part` leaves open on the area, or why it does not fit: a terminal would have no template
    /// or more connection points than its template, or a part of one terminal is no PE terminal where the area is, or
    /// the other way round.
    pub fn fits(&self, part: &Part) -> Result<usize, String> {
        if !is_terminal_part(part) {
            return Err(tr_fmt!("{} is not a terminal part", part.number));
        }
        let given = templates(part);
        if given < self.terminals.len() {
            return Err(tr_fmt!("The part is {} terminals, the area has {}", given, self.terminals.len()));
        }
        for (i, (key, drawn, pe)) in self.terminals.iter().enumerate() {
            let named = template_points(part, i).len();
            if named > 0 && named < *drawn {
                return Err(tr_fmt!("Terminal {} is drawn with {} connection points, its template has {}", key, drawn, named));
            }
            if given == 1 && is_pe_part(part) != *pe {
                return Err(if *pe { tr("The terminal is a PE terminal, the part is not") } else { tr("The part is a PE terminal, the terminal is not") }.into());
            }
        }
        Ok(given - self.terminals.len())
    }
}

/// Gives the terminals of the area that begins at main terminal `id` the connection point designations of the templates
/// they fill, a terminal drawn in pieces piece by piece. A terminal with another number of points than its template keeps
/// its own, and so does one on no page yet. Returns the drawings that changed with the designations they had.
pub fn take_points(prj: &mut Project, strip: &str, id: u64) -> Result<Vec<(u64, Vec<String>)>, String> {
    let area = area_from(prj, strip, id)?;
    let Some(part) = part_by_number(prj, &area.part).map(|p| p.into_owned()) else { return Ok(Vec::new()) };
    let pieces = prj.pieces();
    let mut out = Vec::new();
    for (i, t) in area.filled().iter().enumerate() {
        if t.page == OFF_PAGE {
            continue;
        }
        let mut given = template_points(&part, i).into_iter();
        let shown = points(prj, &drawings(prj, t, &pieces));
        if given.len() == 0 || shown.iter().map(Vec::len).sum::<usize>() != given.len() {
            continue;
        }
        let places = std::iter::once((t.page, t.sym)).chain(pieces.get(&t.id).into_iter().flatten().copied());
        for ((page, sym), at) in places.zip(shown) {
            let s = &mut prj.pages[page].symbols[sym];
            let mut new = s.pins.clone();
            new.resize(new.len().max(at.last().map_or(0, |i| i + 1)), String::new());
            for (i, point) in at.into_iter().zip(given.by_ref()) {
                new[i] = point;
            }
            if s.pins != new {
                out.push((s.id, std::mem::replace(&mut s.pins, new)));
            }
        }
    }
    Ok(out)
}
