//! Functions that adopt the strip or tag of a neighbour (roadmap F04.4): with a search direction
//! a terminal, contact or plug pin placed without a tag takes that of the nearest one there
//! ([`ops::adopted_tag`]) and remembers it ([`SymbolInst::adopted`]). When it is moved,
//! [`after_move`] derives the tag again in the same step; a tag set by hand is its own and stays.

use crate::device_boxes;
use crate::model::{Project, SymbolInst};
use crate::symbols::Func;
use crate::issue;
use crate::issue::{Issue, Severity};
use crate::ops::SearchMode;
use crate::{ops, placement_ops, strips};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// Lets the functions `moved` of page `page` that adopted their tag adopt that of the neighbour
/// where they lie now. One that finds none, or that cannot join the strip or device it finds,
/// keeps its tag. Gives the functions that changed theirs.
pub fn after_move(prj: &mut Project, page: usize, moved: &BTreeSet<u64>) -> Vec<u64> {
    // How far a function lies in its own search direction.
    let along = |s: &SymbolInst| SearchMode::of(prj, s).direction(prj, page).map_or(0.0, |dir| s.pos.x * dir.x + s.pos.y * dir.y);
    let mut found: Vec<(f32, u64)> = prj.pages[page].symbols.iter().filter(|s| s.adopted && moved.contains(&s.id)).map(|s| (along(s), s.id)).collect();
    // The one nearest to the neighbour first: the next of a row moved together adopts from it.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().filter(|(_, id)| adopt(prj, page, *id).is_ok_and(|changed| changed)).map(|(_, id)| id).collect()
}

/// Lets the functions `moved` of page `page` keep the tags they have, where [`after_move`] would give
/// them others: a tag that is not the one to adopt where the function lies is its own from now on.
pub fn keep_tags(prj: &mut Project, page: usize, moved: &BTreeSet<u64>) {
    let own: Vec<u64> = prj.pages[page].symbols.iter().filter(|s| s.adopted && moved.contains(&s.id) && derived(prj, page, s).is_some_and(|tag| tag.as_ref() != Some(&s.tag))).map(|s| s.id).collect();
    for s in prj.pages[page].symbols.iter_mut().filter(|s| own.contains(&s.id)) {
        s.adopted = false;
    }
}

/// The tag the function `s` of page `page` adopts where it lies ([`ops::adopted_tag`]).
fn derived(prj: &Project, page: usize, s: &SymbolInst) -> Option<Option<String>> {
    let def = prj.symbol(&s.sym)?;
    ops::adopted_tag(prj, page, &def, s.pos, SearchMode::of(prj, s))
}

/// The issues of the check `tag_adoption`: functions with an adopted tag that no neighbour gives
/// them where they lie, and those whose neighbour has another tag now.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut out = Vec::new();
    for (page, s) in prj.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().filter(|s| s.adopted).map(move |s| (page, s))) {
        let at = Some((page, s.id));
        match derived(prj, page, s) {
            Some(None) => out.push(issue!(Severity::Warning, at, "{}: adopts its tag, but no function lies in its search direction; it keeps the tag it had", s.tag)),
            Some(Some(tag)) if s.tag != tag => out.push(issue!(Severity::Warning, at, "{}: adopts its tag, but the function in its search direction is {} now", s.tag, tag)),
            _ => {}
        }
    }
    out
}

/// Whether the function `s` of page `page` finds no neighbour to adopt its tag from.
pub fn finds_none(prj: &Project, page: usize, s: &SymbolInst) -> bool {
    s.adopted && derived(prj, page, s) == Some(None)
}

/// Lets the function `id` adopt the tag of its neighbour in the search direction, in place of a
/// tag of its own. Gives whether its tag changed; refused with a reason.
pub fn adopt_tag(prj: &mut Project, id: u64) -> Result<bool, String> {
    let page = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.id == id)).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    placement_ops::released(prj, [page])?;
    let boxes_only = prj.pages[page].symbols.iter().any(|s| s.id == id && SearchMode::of(prj, s) == SearchMode::BoxesOnly);
    if ops::search_direction(prj, page).is_none() && !boxes_only {
        return Err(tr("The page has no search direction for the adoption of tags").to_string());
    }
    adopt(prj, page, id)
}

/// Whether the function `s` of page `page` can adopt a tag: no further placement, no device connection
/// point in a device box (the box gives its tag), no terminal of a multi-level block and no PLC point, whose address
/// belongs to its card.
pub fn can_adopt(prj: &Project, page: usize, s: &SymbolInst) -> bool {
    let Some(def) = prj.symbol(&s.sym) else { return false };
    let block = || s.own_level().is_some() || s.block != 0 || prj.pages.iter().flat_map(|pg| &pg.symbols).any(|o| o.block == s.id && s.id != 0);
    !s.is_placement()
        && !matches!(s.func(&def), Func::Main { .. } | Func::Plc)
        && !(def.func == Func::Terminal && block())
        && !(def.func == Func::Connection && device_boxes::tag_at(prj, page, s.pos).is_some())
}

fn adopt(prj: &mut Project, page: usize, id: u64) -> Result<bool, String> {
    let none = || tr("No function with a tag to adopt lies in the search direction").to_string();
    let at = prj.pages[page].symbols.iter().position(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let s = &prj.pages[page].symbols[at];
    let def = prj.symbol(&s.sym).filter(|_| can_adopt(prj, page, s)).ok_or_else(|| tr_fmt!("{} cannot adopt the tag of a neighbour", s.tag))?;
    let tag = ops::adopted_tag(prj, page, &def, s.pos, SearchMode::of(prj, s)).flatten().ok_or_else(none)?;
    let changed = tag != s.tag;
    if changed {
        strips::check_strip_change(prj, page, at, &tag)?;
        let (label, pins) = ops::designation_for(prj, &def, s, &tag);
        placement_ops::retag(prj, id, &tag)?;
        if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == id) {
            (s.label, s.pins) = (label, pins);
        }
    }
    if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == id) {
        s.adopted = true;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests;
