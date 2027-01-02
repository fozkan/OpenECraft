//! The areas of a terminal strip (roadmap F08.5). A main terminal ([`SymbolInst::area_start`]) begins an area that
//! reaches to the next one: a device on the rail with a part of its own ([`SymbolInst::area_part`]), whose function
//! templates the terminals of the area fill in strip order, never one beyond it. What stands before the first main
//! terminal takes the parts of the strip, as a strip without main terminals does.

use super::{all_terminals, base_of, is_terminal_part, part_by_number, part_levels, symbol_of, terminals, Terminal};
use crate::model::{Project, SymbolInst};
use crate::parts::{FnKind, Part};
use openecraft_i18n::tr_fmt;
use std::collections::HashMap;

/// The terminals from a main terminal to the next one, in strip order.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// Id of the main terminal; `None`: what stands before the first one.
    pub main: Option<u64>,
    /// Number of the part of the area; empty: the parts of the strip.
    pub part: String,
    /// How many terminals the part has function templates for.
    pub templates: usize,
    pub terminals: Vec<Terminal>,
}

impl Area {
    /// The terminals that fill a template of the part of the area.
    pub fn filled(&self) -> &[Terminal] {
        &self.terminals[..self.terminals.len().min(self.templates)]
    }

    /// The terminals the part of the area has no template for; none without a part.
    pub fn beyond(&self) -> &[Terminal] {
        if self.part.is_empty() { &[] } else { &self.terminals[self.filled().len()..] }
    }

    /// The templates no terminal fills.
    pub fn open(&self) -> usize {
        self.templates - self.filled().len()
    }
}

/// How many terminals `part` is: one per terminal function, or per level of a part with a single one.
pub fn templates(part: &Part) -> usize {
    match part.functions.iter().filter(|f| f.kind == FnKind::Terminal).count() {
        0 | 1 => usize::from(part_levels(part)),
        n => n,
    }
}

/// The areas of `strip` with the terminals on no page yet; a single one where it has no main terminals or does not use them.
pub fn areas(prj: &Project, strip: &str) -> Vec<Area> {
    areas_of(prj, strip, all_terminals(prj, strip))
}

/// [`areas`] of the terminals `list` of the strip.
pub(super) fn areas_of(prj: &Project, strip: &str, list: Vec<Terminal>) -> Vec<Area> {
    let whole = prj.strips.get(strip).is_some_and(|d| d.no_main_terminals);
    let mut out: Vec<Area> = Vec::new();
    for t in list {
        let s = symbol_of(prj, &t);
        if s.area_start && !whole {
            let part = part_by_number(prj, &s.area_part);
            // A part no longer known still is the one of the area: nothing fills it.
            out.push(Area { main: Some(t.id), part: s.area_part.clone(), templates: part.map_or(0, |p| templates(&p)), terminals: vec![t] });
        } else if let Some(area) = out.last_mut() {
            area.terminals.push(t);
        } else {
            out.push(Area { main: None, part: String::new(), templates: 0, terminals: vec![t] });
        }
    }
    out
}

/// The designations the function templates name for the [`terminals`] of `strip` that fill them, in strip order; those on
/// no page yet fill theirs too. An area without a part has the templates of the first terminal part of the strip that names one.
pub fn designations(prj: &Project, strip: &str) -> Vec<Option<String>> {
    let names = |part: &Part| -> Vec<Option<String>> {
        part.functions.iter().filter(|f| f.kind == FnKind::Terminal).map(|f| Some(f.designation.trim().to_string()).filter(|d| !d.is_empty() && !d.contains(['@', '?', ',']))).collect()
    };
    let mut of_strip = super::terminal_parts(prj, strip).iter().map(|p| names(p)).find(|n| n.iter().any(Option::is_some)).unwrap_or_default().into_iter();
    let mut named: HashMap<u64, Option<String>> = HashMap::new();
    for a in areas(prj, strip) {
        if a.part.is_empty() {
            named.extend(a.terminals.iter().map(|t| (t.id, of_strip.next().flatten())));
        } else {
            let mut own = part_by_number(prj, &a.part).map(|p| names(&p)).unwrap_or_default().into_iter();
            named.extend(a.terminals.iter().map(|t| (t.id, own.next().flatten())));
        }
    }
    terminals(prj, strip).iter().map(|t| named.remove(&t.id).flatten()).collect()
}

/// The part of a terminal that stands in an area with one.
pub(super) struct Covered {
    pub main: u64,
    /// Empty: the part has no template for the terminal.
    pub part: String,
}

/// The terminals `list` of `strip` that stand in areas with a part, by their ids.
pub(super) fn covered(prj: &Project, strip: &str, list: &[Terminal]) -> HashMap<u64, Covered> {
    if !list.iter().any(|t| !symbol_of(prj, t).area_part.is_empty()) {
        return HashMap::new();
    }
    let mut out = HashMap::new();
    for a in areas_of(prj, strip, list.to_vec()) {
        let Some(main) = a.main.filter(|_| !a.part.is_empty()) else { continue };
        for (i, t) in a.terminals.iter().enumerate() {
            out.insert(t.id, Covered { main, part: if i < a.templates { a.part.clone() } else { String::new() } });
        }
    }
    out
}

/// The part the area of terminal `s` gives it: `None` outside an area with a part, an empty text without a template.
pub(super) fn part_of(prj: &Project, s: &SymbolInst) -> Option<String> {
    if let Some(part) = super::kept_strip(prj, &s.tag, |k| k.area_parts.get(&s.id).cloned()) {
        return part;
    }
    covered(prj, &s.tag, &all_terminals(prj, &s.tag)).remove(&s.id).map(|c| c.part)
}

/// Whether an area of `strip` has a part.
pub fn any_part(prj: &Project, strip: &str) -> bool {
    areas(prj, strip).iter().any(|a| !a.part.is_empty())
}

/// The tags of the strips an area of which has a part, once for every such area. The part is kept with the terminal, so
/// such a strip needs no [`crate::model::StripData`].
pub fn with_parts(prj: &Project) -> impl Iterator<Item = &String> {
    let areas = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.area_start && !s.area_part.is_empty() && super::is_terminal(prj, s));
    areas.map(|s| &s.tag).filter(|t| !prj.strips.get(*t).is_some_and(|d| d.no_main_terminals))
}

fn found<'a>(list: &'a [Terminal], strip: &str, id: u64) -> Result<&'a Terminal, String> {
    list.iter().find(|t| t.id == id).ok_or_else(|| tr_fmt!("No terminal {} on strip {}", id, strip))
}

/// Why terminal `id` cannot begin an area: a block stands in one area, so only its first terminal can.
fn no_start(prj: &Project, strip: &str, list: &[Terminal], id: u64) -> Option<String> {
    let base = |i: usize| base_of(prj, list, i).unwrap_or(list[i].id);
    let i = list.iter().position(|t| t.id == id)?;
    let first = (0..i).find(|&k| base(k) == base(i))?;
    Some(tr_fmt!("{}: terminal {} stands on one block with terminal {} before it, only the first terminal of a block can be a main terminal", strip, list[i].key, list[first].key))
}

/// Makes the terminals `ids` of `strip` main terminals, or ordinary ones again, which gives up the parts of their areas.
/// Refused, and nothing changes, inside a block.
pub fn set_main(prj: &mut Project, strip: &str, ids: &[u64], main: bool) -> Result<(), String> {
    let (list, all) = (terminals(prj, strip), all_terminals(prj, strip));
    for &id in ids {
        found(&list, strip, id)?;
        if let Some(why) = no_start(prj, strip, &all, id).filter(|_| main) {
            return Err(why);
        }
    }
    for t in list.iter().filter(|t| ids.contains(&t.id)) {
        let s = &mut prj.pages[t.page].symbols[t.sym];
        s.area_start = main;
        if !main {
            s.area_part.clear();
        }
    }
    Ok(())
}

/// Takes the mark of a main terminal off those that stand on the block of a terminal before them: a block is in one
/// area. One whose area has a part keeps it and is named by [`findings`].
pub(crate) fn settle(prj: &mut Project, strip: &str) {
    let (list, all) = (terminals(prj, strip), all_terminals(prj, strip));
    let inside = |t: &&Terminal| {
        let s = &prj.pages[t.page].symbols[t.sym];
        s.area_start && s.area_part.is_empty() && no_start(prj, strip, &all, t.id).is_some()
    };
    let off: Vec<Terminal> = list.iter().filter(inside).cloned().collect();
    for t in &off {
        prj.pages[t.page].symbols[t.sym].area_start = false;
    }
}

/// Gives the area that begins at terminal `id` of `strip` the part `number`, none when it is empty. The terminal becomes a
/// main terminal with it.
pub fn set_part(prj: &mut Project, strip: &str, id: u64, number: &str) -> Result<(), String> {
    let number = match number.trim() {
        "" => String::new(),
        n => {
            let part = part_by_number(prj, n).ok_or_else(|| tr_fmt!("Unknown part: {}", n))?;
            if !is_terminal_part(&part) {
                return Err(tr_fmt!("{} is not a terminal part", n));
            }
            part.number.clone()
        }
    };
    if prj.strips.get(strip).is_some_and(|d| d.no_main_terminals) && !number.is_empty() {
        return Err(tr_fmt!("Strip {} does not use main terminals: its parts are those of the whole strip", strip));
    }
    let list = terminals(prj, strip);
    if !number.is_empty() {
        set_main(prj, strip, &[id], true)?;
    }
    let t = found(&list, strip, id)?;
    // One of the catalog is kept in the project, as the parts of the devices are.
    if !number.is_empty() {
        crate::parts::ensure_in_project(prj, &crate::parts::PartsDb::default(), &number);
    }
    prj.pages[t.page].symbols[t.sym].area_part = number;
    Ok(())
}

/// What is wrong with the areas of `strip`, with the ids of the terminals: more terminals than the part has templates,
/// a part that is not known, a block that stands in two areas.
pub fn findings(prj: &Project, strip: &str) -> Vec<(String, Vec<u64>)> {
    let list = all_terminals(prj, strip);
    let areas = areas_of(prj, strip, list.clone());
    let mut out = Vec::new();
    let mut area_of: HashMap<u64, usize> = HashMap::new();
    for (n, a) in areas.iter().enumerate() {
        area_of.extend(a.terminals.iter().map(|t| (t.id, n)));
        let (Some(main), beyond) = (a.terminals.first(), a.beyond()) else { continue };
        if beyond.is_empty() {
            continue;
        }
        let keys = beyond.iter().map(|t| t.key.as_str()).collect::<Vec<_>>().join(", ");
        let text = if part_by_number(prj, &a.part).is_none() {
            tr_fmt!("{}: part {} of main terminal {} is not known, terminals {} have no part", strip, a.part, main.key, keys)
        } else {
            tr_fmt!("{}: part {} of main terminal {} has no function template for terminals {}, they have no part", strip, a.part, main.key, keys)
        };
        out.push((text, beyond.iter().map(|t| t.id).collect()));
    }
    for (i, t) in list.iter().enumerate() {
        if let Some(b) = base_of(prj, &list, i).and_then(|b| list.iter().find(|x| x.id == b)).filter(|b| area_of.get(&b.id) != area_of.get(&t.id)) {
            out.push((tr_fmt!("{}: terminal {} stands on the block of terminal {}, but in another area", strip, t.key, b.key), vec![t.id, b.id]));
        }
    }
    out
}
