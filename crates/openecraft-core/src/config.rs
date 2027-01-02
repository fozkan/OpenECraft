//! Project configurator: options (e.g. `STARTER` = DOL / star-delta, `MOTORS` = 2)
//! and generation rules that insert page macros (in a variant, with placeholder
//! values) when their condition holds. Generating keeps the generated pages that stay the
//! same and replaces the others, so the project follows the options; option values fill
//! `{OPTION}` placeholders. Each generated page names its rule. The pages of configurations are
//! generated in [`instances`]; the rules leave them alone.

use openecraft_i18n::{tr, tr_fmt};
use crate::macro_class::MacroClassExt;
use crate::macro_boxes::{self, MacroBox, MadeBy};
use crate::macros::{find, Macro, MacroKind, MacroLibrary};
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};
pub use crate::model::config::{ConfigOption, Configuration, Rule};

pub mod instances;

/// `KEY=value; KEY2=value` → map (keys and values trimmed).
pub fn parse_values(text: &str) -> BTreeMap<String, String> {
    text.split(';')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

fn fill(text: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = text.to_string();
    for (k, v) in values {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// Result of a generation.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Generated {
    pub removed: usize,
    /// Generated pages left as they are: their rule gives the same.
    pub kept: usize,
    /// Names of the inserted pages.
    pub pages: Vec<String>,
}

/// Problems of the rules (unknown macro, variant or option, window macros): one
/// message per rule, numbered from 1.
pub fn problems(prj: &Project, lib: &MacroLibrary) -> Vec<String> {
    let cfg = &prj.configuration;
    let mut v = Vec::new();
    for (i, r) in cfg.rules.iter().enumerate() {
        let n = i + 1;
        match find(prj, lib, &r.macro_name) {
            None => v.push(tr_fmt!("Rule {}: no macro {}", n, r.macro_name)),
            Some(m) if m.one_drawing().is_err() => v.push(tr_fmt!("Rule {}: {}", n, m.one_drawing().err().unwrap_or_default())),
            Some(m) if m.kind != MacroKind::Page => v.push(tr_fmt!("Rule {}: the macro {} does not hold a whole page", n, r.macro_name)),
            Some(m) if m.with_variant(&r.variant).is_none() => v.push(tr_fmt!("Rule {}: {} has no variant {}", n, r.macro_name, r.variant)),
            Some(_) => {}
        }
        if let Err(e) = cfg.holds(&r.condition) {
            v.push(tr_fmt!("Rule {}: {}", n, e));
        }
    }
    for o in cfg.options.iter().filter(|o| !o.choices.is_empty() && !o.choices.contains(&o.value)) {
        v.push(tr_fmt!("Option {}: {} is not one of its choices", o.name, o.value));
    }
    v
}

/// A page a rule asks for.
struct Wanted {
    m: Macro,
    /// The values of all options and of the rule.
    values: BTreeMap<String, String>,
    /// The box the page gets, without id and items.
    record: MacroBox,
}

fn wanted(prj: &Project, lib: &MacroLibrary) -> Result<Vec<Wanted>, String> {
    let cfg = &prj.configuration;
    let options = cfg.values();
    let mut out = Vec::new();
    for r in &cfg.rules {
        if cfg.holds(&r.condition)? {
            out.push(page_of(prj, lib, r, &options)?);
        }
    }
    Ok(out)
}

/// The page of the rule `r`, whatever its condition says.
fn page_of(prj: &Project, lib: &MacroLibrary, r: &Rule, options: &BTreeMap<String, String>) -> Result<Wanted, String> {
    let m = find(prj, lib, &r.macro_name).and_then(|m| m.with_variant(&r.variant)).ok_or_else(|| tr("Unknown macro").to_string())?;
    let mut values = options.clone();
    for (k, v) in parse_values(&r.values) {
        values.insert(k, fill(&v, options));
    }
    let record = macro_boxes::of_page(&m, &values, MadeBy { instance: 0, path: r.key.clone() });
    Ok(Wanted { m, values, record })
}

/// Follows the options: the pages of the rules whose condition holds are there, each with a box
/// that names its rule. A generated page whose rule still gives the same (macro, variant and the
/// values the macro reads) is not touched. The others are removed; a new page takes the name and
/// place of the one its rule had, else of another one removed, else it comes after the page of the
/// rule before it. Nothing changes if a rule has a problem or a generated page is released.
pub fn generate(prj: &mut Project, lib: &MacroLibrary) -> Result<Generated, String> {
    if let Some(p) = problems(prj, lib).into_iter().next() {
        return Err(p);
    }
    if let Some(pg) = prj.pages.iter().find(|p| p.is_of_rules() && p.locked) {
        return Err(tr_fmt!("Generated page {} is released", pg.name));
    }
    prj.name_rules();
    let wanted = wanted(prj, lib)?;
    // The page of each rule, by id: one that stays, or one removed whose place it takes.
    let mut at: Vec<Option<u64>> = wanted.iter().map(|w| prj.pages.iter().find(|p| is_page_of(p, &w.record)).map(|p| p.id)).collect();
    let kept: Vec<bool> = at.iter().map(Option::is_some).collect();
    let mut free: Vec<(u64, Option<MadeBy>)> = prj.pages.iter().filter(|p| p.is_of_rules() && !at.contains(&Some(p.id))).map(|p| (p.id, p.made_by.clone())).collect();
    let mut out = Generated { removed: free.len(), kept: kept.iter().filter(|k| **k).count(), pages: Vec::new() };
    // A page generated again with the same name and designation keeps its PDM link.
    let place = |p: &Page| (p.name.clone(), p.function.clone(), p.location.clone(), p.assignment.clone(), p.other.clone(), p.designation.clone());
    let removed: BTreeSet<u64> = free.iter().map(|(id, _)| *id).collect();
    let mut linked: Vec<_> = prj.pages.iter().filter(|p| removed.contains(&p.id) && prj.integration.page_links.contains_key(&p.id)).map(|p| (place(p), p.id)).collect();
    for own in [true, false] {
        for (slot, w) in at.iter_mut().zip(&wanted).filter(|(slot, _)| slot.is_none()) {
            if let Some(i) = free.iter().position(|(_, by)| !own || *by == w.record.made_by) {
                *slot = Some(free.remove(i).0);
            }
        }
    }
    // All of them go before the first new one comes, which may then take their device tags. Old files
    // repeat ids: a page drawn by hand that has the same one is none of them.
    prj.pages.retain(|p| !(p.is_of_rules() && free.iter().any(|(id, _)| *id == p.id)));
    for p in prj.pages.iter_mut().filter(|p| p.is_of_rules() && removed.contains(&p.id)) {
        let section = p.section;
        *p = Page::new(p.id, &p.name, "", PageKind::Schematic);
        p.section = section;
        p.generated = true;
    }
    for w in &wanted {
        crate::macros::keep(prj, &w.m);
    }
    for (n, w) in wanted.iter().enumerate().filter(|(n, _)| !kept[*n]) {
        crate::macros::import_properties(prj, &w.m, false);
        let placed = w.m.placed(prj, &w.values)?;
        let index = |id: &u64| prj.pages.iter().position(|p| p.is_of_rules() && p.id == *id);
        // A name found here is marked as given; that of the page before stays as it was.
        let (i, mut given) = match at[n].as_ref().and_then(index) {
            Some(i) => (i, false),
            None => {
                let before = at[..n].iter().rev().flatten().find_map(index).map(|i| i + 1);
                let i = before.or_else(|| at[n + 1..].iter().flatten().find_map(index)).unwrap_or(prj.pages.len());
                let name = crate::ops::next_page_name(prj, i);
                (crate::ops::insert_page(prj, i, Page::new(0, &name, "", PageKind::Schematic)), true)
            }
        };
        let id = prj.new_id();
        prj.pages[i].id = id;
        prj.pages[i].kind = crate::macros::page_kind(&w.m);
        at[n] = Some(id);
        // With page numbers per designation the name of the old page may be taken in the new one.
        placed.clip.structure().apply_to(&mut prj.pages[i]);
        let name = std::mem::take(&mut prj.pages[i].name);
        let taken = crate::sections::name_taken(prj, &name, &prj.pages[i]);
        prj.pages[i].name = if taken { crate::sections::next_name_like(prj, i) } else { name };
        given |= taken;
        if given {
            prj.page_number_given(i);
        }
        crate::macros::fill_page(prj, i, &placed.clip, &placed.clip.structure(), &placed.page_description);
        let record = MacroBox { id: prj.new_id(), items: crate::ops::all_ids(&prj.pages[i]), ..w.record.clone() };
        let page = &mut prj.pages[i];
        page.generated = true;
        page.made_by.clone_from(&record.made_by);
        page.macro_boxes.push(record);
        out.pages.push(page.name.clone());
        let here = place(page);
        if let Some(l) = linked.iter().position(|(p, _)| *p == here) {
            let (_, old) = linked.remove(l);
            prj.integration.carry_page_links([(old, id)]);
        }
    }
    leave_a_page(prj);
    prj.integration.drop_deleted_pages(&prj.pages);
    Ok(out)
}

/// Gives a project without pages an empty one.
fn leave_a_page(prj: &mut Project) {
    if prj.pages.is_empty() {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, "1", "", PageKind::Schematic));
    }
}

/// Whether `page` is what the rule of `record` generates now.
fn is_page_of(page: &Page, record: &MacroBox) -> bool {
    page.generated && page.made_by == record.made_by && page.generated_box().is_some_and(|b| *b == MacroBox { id: b.id, items: b.items.clone(), ..record.clone() })
}

/// What generated the object `id`, a page or an item in effect: `None` when there is none, an empty answer
/// when it was drawn by hand. A point that numbering set answers as its wire.
pub fn made_by(prj: &Project, id: u64) -> Option<Option<(&Page, &MacroBox)>> {
    let page = prj.pages.iter().find(|p| p.id == id || crate::ops::all_ids(p).contains(&id) || p.conn_defs.iter().any(|c| c.id == id))?;
    let item = page.conn_defs.iter().find(|c| c.id == id && c.hidden && c.line != 0).map_or(id, |c| c.line);
    Some(page.generated_box().filter(|b| page.id == id || b.generated_items().contains(&item)).map(|b| (page, b)))
}

#[cfg(test)]
mod tests;
