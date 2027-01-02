//! Cable definition lines: a line drawn across wires makes them cores of a cable.

use crate::geom::P;
use crate::model::*;
use crate::issue::{Issue, Severity};
use openecraft_i18n::tr_fmt;

/// Non-mutating assignment preview, in order from the definition line's start.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct AssignmentPlan {
    pub crossed: Vec<u64>,
    pub kept: Vec<u64>,
    pub free_cores: Vec<String>,
    pub assignments: Vec<(u64, String)>,
    pub missing: Vec<u64>,
    pub conflicts: Vec<u64>,
}

impl AssignmentPlan {
    pub fn unassigned(&self) -> usize { self.crossed.len() - self.kept.len() }
    pub fn can_apply(&self) -> bool { !self.crossed.is_empty() && self.missing.is_empty() && self.conflicts.is_empty() }
    pub fn summary(&self) -> String {
        tr_fmt!("{} wires crossed, {} assigned, {} free cores, {} unassigned", self.crossed.len(), self.kept.len(), self.free_cores.len(), self.unassigned())
    }
}

/// First intersection measured along the definition line, with the corresponding
/// parameter on the sheet wire ([`Wire::crossed_by`]). A wire can appear only once in a cable definition.
pub fn wire_crossing(w: &Wire, a: P, b: P) -> Option<(f32, f32)> {
    w.crossed_by(a, b)
}

/// Wires of the page crossed by the line `a`–`b`, in order from `a`.
pub fn crossed_wires(page: &Page, a: P, b: P) -> Vec<u64> {
    let mut v: Vec<(f32, u64)> = page.wires.iter().filter_map(|w| wire_crossing(w, a, b).map(|(t, _)| (t, w.id))).collect();
    v.sort_by(|x, y| x.0.total_cmp(&y.0));
    v.into_iter().map(|(_, id)| id).collect()
}

/// Position along wire `w` (0..1) of its core stroke and designation: where a cable
/// definition line of `cable` crosses it, else at 30 %.
pub fn core_position(page: &Page, w: &Wire, cable: &str) -> f32 {
    page.cable_defs.iter().filter(|d| d.cable == cable).find_map(|d| wire_crossing(w, d.a, d.b).map(|(_, t)| t)).unwrap_or(0.3)
}

/// Core designations "1 2 … n", with a protective earth core "GNYE" at the end.
pub fn numbered_cores(n: usize, pe: bool) -> String {
    let mut v: Vec<String> = (1..=n).map(|i| i.to_string()).collect();
    if pe {
        v.push("GNYE".into());
    }
    v.join(" ")
}

/// The most cores a notation gives.
const MAX_CORES: usize = 1000;

/// `4G 1.5` and `4 G 1.5` without the blanks around the G. `None` where there are none or no size follows: `1G 2G` and
/// `1 G 2` are designations.
fn closed_up(text: &str) -> Option<String> {
    let len = text.chars().take_while(char::is_ascii_digit).count();
    let (count, rest) = text.split_at(len);
    let after = rest.trim_start().strip_prefix(['G', 'g'])?;
    let (apart, size) = (rest.starts_with(' '), after.trim_start());
    let (value, unit) = size.split_at(size.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).count());
    let unit = unit.trim().to_ascii_lowercase();
    let is_size = !value.is_empty() && matches!(unit.as_str(), "" | "mm²" | "mm2" | "mm^2" | "qmm" | "awg") && (!apart || !unit.is_empty() || value.contains(['.', ',']));
    (len > 0 && (apart || after.starts_with(' ')) && is_size).then(|| format!("{count}G{size}"))
}

/// The cores and the cross-section of a cable written as `4x1.5`, `4G1.5` (one of them the
/// protective conductor), `2x2x0.5` (pairs), `4x14 AWG` or `4G` (no cross-section given). `None`
/// for a list of core designations, an error for a notation that gives no cable.
pub fn core_notation(text: &str) -> Result<Option<(String, String)>, String> {
    let text = text.trim();
    if let Some(closed) = closed_up(text) {
        return core_notation(&closed);
    }
    let number = |s: &str| s.chars().take_while(char::is_ascii_digit).count();
    let len = number(text);
    let (count, rest) = text.split_at(len);
    let pe = rest.starts_with(['G', 'g']);
    let after = match rest.trim_start().strip_prefix(['x', 'X', '×']) {
        // Blanks on both sides of the x or on none: `1X 2X` are designations.
        Some(after) if len > 0 && rest.starts_with(' ') == after.starts_with(' ') && (after.trim_start().starts_with(|c: char| c.is_ascii_digit()) || rest.chars().count() == 1) => after.trim_start(),
        _ if len > 0 && pe && (rest.len() == 1 || rest[1..].starts_with(|c: char| c.is_ascii_digit())) => &rest[1..],
        _ => return Ok(None),
    };
    // The second of three numbers: the cores of each pair, triple …
    let inner = number(after);
    let (each, size) = match after[inner..].trim_start().strip_prefix(['x', 'X', '×']) {
        Some(size) if !pe && inner > 0 => (&after[..inner], size.trim_start()),
        _ => ("1", after),
    };
    let cores = count.parse::<usize>().ok().zip(each.parse().ok()).and_then(|(a, b): (usize, usize)| a.checked_mul(b));
    let Some(cores) = cores.filter(|n| (1..=MAX_CORES).contains(n)) else {
        return Err(tr_fmt!("{}: a cable has 1 to {} cores", text, MAX_CORES));
    };
    let no_size = || Err(tr_fmt!("{}: no cross-section, e.g. 4x1.5 or 4G1.5", text));
    let digits = size.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).count();
    let (value, unit) = size.split_at(digits);
    let value = value.replace(',', ".");
    if size.is_empty() && each == "1" {
        return Ok(Some((numbered_cores(cores - usize::from(pe), pe), String::new())));
    }
    if unit.contains('+') {
        return Err(tr_fmt!("{}: conductors of different cross-sections are entered as a list of cores", text));
    }
    let unit = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "mm²" | "mm2" | "mm^2" | "qmm" => "mm²",
        "awg" => "AWG",
        // Designations such as `1x1 1x2`.
        _ if unit.starts_with(' ') => return Ok(None),
        _ => return no_size(),
    };
    if !value.parse::<f32>().is_ok_and(|v| v > 0.0 && v.is_finite()) {
        return no_size();
    }
    Ok(Some((numbered_cores(cores - usize::from(pe), pe), format!("{value} {unit}"))))
}

/// A core designation of a protective conductor.
pub fn is_protective_core(name: &str) -> bool {
    let bare: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase();
    matches!(bare.as_str(), "GNYE" | "YEGN" | "PE")
}

/// The pair index of each of `cores` twisted in groups of `size` in their order. Protective conductors and the cores
/// left over by whole groups are in none.
pub fn core_groups(cores: &[String], size: usize) -> Vec<String> {
    let twisted = |c: &&String| !is_protective_core(c);
    let whole = cores.iter().filter(twisted).count() / size.max(1) * size;
    let mut at = 0;
    cores.iter().map(|c| {
        if size < 2 || !twisted(&c) || at >= whole {
            return String::new();
        }
        at += 1;
        ((at - 1) / size + 1).to_string()
    }).collect()
}

/// The cores of a group in a notation [`core_notation`] takes: the second of its three numbers, 1 without one.
fn group_size(notation: &str) -> usize {
    match notation.split(['x', 'X', '×']).collect::<Vec<_>>()[..] {
        [_, each, _] => each.trim().parse().unwrap_or(1),
        _ => 1,
    }
}

/// Takes `text` as the cores of `cable`: designations separated by blanks, or a notation
/// ([`core_notation`]), which gives the cross-section and the pairs too.
pub fn enter_cores(cable: &mut Cable, text: &str) -> Result<(), String> {
    match core_notation(text)? {
        Some((cores, cross_section)) => {
            cable.cores = cores;
            let pairs = core_groups(&cable.core_list(), group_size(text));
            cable.set_pairs(pairs.iter().map(String::as_str));
            if !cross_section.is_empty() {
                cable.cross_section = cross_section;
            }
        }
        None => {
            let cores: Vec<&str> = text.split_whitespace().collect();
            // Renamed cores keep their pairs, by their places.
            if cores.len() != cable.core_list().len() {
                cable.core_pairs.clear();
            }
            cable.cores = cores.join(" ");
        }
    }
    Ok(())
}

/// [`enter_cores`] for the cable at `index`: the wires and rows of a renamed core follow it, rows
/// of removed cores go. The removed cores still in use.
pub fn set_cores(prj: &mut Project, index: usize, text: &str) -> Result<Vec<String>, String> {
    let (tag, old) = (prj.cables[index].tag.clone(), prj.cables[index].core_list());
    enter_cores(&mut prj.cables[index], text)?;
    crate::ops::remap_cable_cores(prj, &tag, &old);
    Ok(prj.cables[index].drop_removed_core_rows())
}

/// Preview existing or newly created cable cores without changing the project.
pub fn plan(prj: &Project, page: usize, a: P, b: P, tag: &str) -> AssignmentPlan {
    let used: Vec<_> = if prj.cable(tag).is_some() {
        crate::line::cores_of(prj, tag)
    } else { Vec::new() };
    plan_with_uses(prj, page, a, b, tag, &used)
}

/// Preview using the caller's cable assignments (page, wire id, core). The caller
/// refreshes them after edits and undo; applying always uses a fresh plan.
pub fn plan_with_uses(prj: &Project, page: usize, a: P, b: P, tag: &str, uses: &[(usize, u64, String)]) -> AssignmentPlan {
    let crossed = crossed_wires(&prj.pages[page], a, b);
    let cable = prj.cable(tag);
    let mut cores = cable.map(Cable::core_list).unwrap_or_else(|| (1..=crossed.len().max(1)).map(|n| n.to_string()).collect());
    let used: Vec<&str> = uses.iter()
        .filter(|(pi, id, _)| cable.is_some() && !(*pi == page && crossed.contains(id)))
        .map(|(_, _, core)| core.as_str())
        .collect();
    // The core of a wire: its own field, else the one it shows (`uses`).
    let core_of = |w: &Wire| -> String {
        if !w.core.is_empty() || w.cable != tag {
            return w.core.clone();
        }
        uses.iter().find(|u| u.0 == page && u.1 == w.id).map_or_else(String::new, |u| u.2.clone())
    };
    let kept: Vec<u64> = prj.pages[page]
        .wires
        .iter()
        .filter(|w| crossed.contains(&w.id) && cable.is_some() && w.cable == tag && !core_of(w).is_empty())
        .map(|w| w.id)
        .collect();
    let kept_cores: Vec<String> = prj.pages[page].wires.iter().filter(|w| kept.contains(&w.id)).map(core_of).collect();
    let mut unique = std::collections::BTreeSet::new();
    cores.retain(|c| !used.contains(&c.as_str()) && !kept_cores.contains(c) && unique.insert(c.clone()));
    let mut result = AssignmentPlan { crossed: crossed.clone(), kept, free_cores: cores.clone(), ..Default::default() };
    let mut free = cores.into_iter();
    for wid in &crossed {
        let Some(w) = prj.pages[page].wires.iter().find(|w| w.id == *wid) else { continue };
        if result.kept.contains(wid) { continue; }
        if !core_of(w).is_empty() || (!w.cable.is_empty() && (w.cable != tag || cable.is_none())) {
            result.conflicts.push(*wid);
        } else if let Some(core) = free.next() {
            result.assignments.push((*wid, core));
        } else {
            result.missing.push(*wid);
        }
    }
    result
}

/// Assign all pending crossed wires, or none when cores are missing or another
/// cable already owns a wire. Existing assignments and text positions are kept.
pub fn apply(prj: &mut Project, page: usize, id: u64) -> usize {
    let Some(def) = prj.pages[page].cable_defs.iter().find(|c| c.id == id).cloned() else { return 0 };
    if prj.cable(&def.cable).is_none() { return 0; }
    let plan = plan(prj, page, def.a, def.b, &def.cable);
    if !plan.can_apply() { return plan.kept.len(); }
    let mut cores = Vec::new();
    for (id, core) in &plan.assignments {
        let Some(w) = prj.pages[page].wires.iter_mut().find(|w| w.id == *id) else { continue };
        w.set_cable(def.cable.clone());
        (w.core_offset, w.cable_offset) = (None, None);
        cores.push((page, *id, core.clone()));
    }
    // The step of the edit moves them onto the rows (`line::follow`); an import's project when it is opened.
    crate::line::put_cores(prj, &cores);
    plan.kept.len() + plan.assignments.len()
}

/// Adds a correctable definition line. A new cable is created only when the crossed
/// wires have no conflicting assignments, with the tag `cable` (the next free one when
/// empty; the caller checks it with `ops::new_cable_problem`); its cores are numbered
/// for the crossings.
pub fn add(prj: &mut Project, page: usize, a: P, b: P, cable: &str) -> u64 {
    let preview = plan(prj, page, a, b, cable);
    let tag = if prj.cable(cable).is_some() || !preview.conflicts.is_empty() {
        cable.to_string()
    } else {
        let st = crate::structure::Dt::of_page(&prj.pages[page]).structure();
        let tag = crate::ops::add_cable(prj, &st);
        let named = if cable.is_empty() { tag.clone() } else { cable.to_string() };
        if let Some(c) = prj.cables.iter_mut().find(|c| c.tag == tag) {
            c.cores = numbered_cores(preview.crossed.len().max(1), false);
            c.tag = named.clone();
        }
        named
    };
    let id = prj.new_id();
    prj.pages[page].cable_defs.push(CableDef { id, a, b, cable: tag, shield: false, ..Default::default() });
    apply(prj, page, id);
    id
}

/// A line of the text at a cable definition line.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelLine {
    pub text: String,
    /// The tag of the cable, written larger.
    pub tag: bool,
}

/// Text at the end of the line: the properties of the cable it shows ([`CableDef::shown_keys`]),
/// each on a line of its own, without those that have no value.
pub fn label(prj: &Project, page: &Page, def: &CableDef) -> Vec<LabelLine> {
    let cable = crate::properties::Object::Cable(def.cable.clone());
    let mut lines = Vec::new();
    for key in def.shown_keys() {
        if key == "cable.tag" {
            lines.push(LabelLine { text: prj.structures.notation.show(&crate::structure::relative(page, &def.cable)), tag: true });
            continue;
        }
        let text = crate::props::object_text(prj, &cable, key);
        lines.extend(text.lines().filter(|t| !t.trim().is_empty()).map(|t| LabelLine { text: t.to_string(), tag: false }));
    }
    lines
}

/// Lines of unknown cables and lines that cross no wire.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    let cores = std::cell::OnceCell::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for def in &pg.cable_defs {
            let target = Some((pi, def.id));
            if def.cable.is_empty() {
                v.push(crate::issue!(Severity::Error, target, "Cable definition on page {} has no cable. Select a cable before assigning crossed wires.", pg.name));
            } else if prj.cable(&def.cable).is_none() {
                v.push(crate::issue!(Severity::Error, target, "Cable definition on page {} refers to the unknown cable {}", pg.name, def.cable));
            } else if crossed_wires(pg, def.a, def.b).is_empty() {
                v.push(crate::issue!(Severity::Warning, target, "Cable definition {} on page {} crosses no wire", def.cable, pg.name));
            } else {
                let plan = plan_with_uses(prj, pi, def.a, def.b, &def.cable, &crate::line::cores_of_with(prj, &def.cable, &cores));
                if plan.unassigned() > 0 {
                    v.push(crate::issue!(Severity::Warning, target, "Cable definition {} on page {}: {} crossed wires, {} unassigned, {} free cores, {} additional cores required, {} conflicting assignments", def.cable, pg.name, plan.crossed.len(), plan.unassigned(), plan.free_cores.len(), plan.missing.len(), plan.conflicts.len()));
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod tests;
