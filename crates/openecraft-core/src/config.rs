//! Project configurator: options (e.g. `STARTER` = DOL / star-delta, `MOTORS` = 2)
//! and generation rules that insert page macros (in a variant, with placeholder
//! values) when their condition holds. Generating replaces the pages generated before,
//! so the project follows the options; option values fill `{OPTION}` placeholders.

use openecraft_i18n::{tr, tr_fmt};
use crate::macros::{MacroKind, MacroLibrary};
use crate::model::*;
use std::collections::BTreeMap;
pub use crate::model::config::{ConfigOption, Configuration, Rule};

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
    /// Names of the inserted pages.
    pub pages: Vec<String>,
}

/// Problems of the rules (unknown macro, variant or option, window macros): one
/// message per rule, numbered from 1.
pub fn problems(cfg: &Configuration, lib: &MacroLibrary) -> Vec<String> {
    let mut v = Vec::new();
    for (i, r) in cfg.rules.iter().enumerate() {
        let n = i + 1;
        match lib.get(&r.macro_name) {
            None => v.push(tr_fmt!("Rule {}: no macro {}", n, r.macro_name)),
            Some(m) if m.kind != MacroKind::Page => v.push(tr_fmt!("Rule {}: {} is no page macro", n, r.macro_name)),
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

/// Removes the pages generated before and inserts the page macros of the rules whose
/// condition holds, at the end of the project. Nothing changes if a rule has a
/// problem or a generated page is released.
pub fn generate(prj: &mut Project, lib: &MacroLibrary) -> Result<Generated, String> {
    let cfg = prj.configuration.clone();
    if let Some(p) = problems(&cfg, lib).into_iter().next() {
        return Err(p);
    }
    if let Some(pg) = prj.pages.iter().find(|p| p.generated && p.locked) {
        return Err(tr_fmt!("Generated page {} is released", pg.name));
    }
    let before = prj.pages.len();
    // A page generated again with the same name and designation keeps its PDM link.
    let place = |p: &Page| (p.name.clone(), p.function.clone(), p.location.clone(), p.assignment.clone(), p.other.clone(), p.designation.clone());
    let mut linked: Vec<_> = prj.pages.iter().filter(|p| p.generated && prj.integration.page_links.contains_key(&p.id)).map(|p| (place(p), p.id)).collect();
    prj.pages.retain(|p| !p.generated);
    let mut out = Generated { removed: before - prj.pages.len(), pages: Vec::new() };
    if prj.pages.is_empty() {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, "1", "", PageKind::Schematic));
    }
    let options = cfg.values();
    for r in &cfg.rules {
        if !cfg.holds(&r.condition)? {
            continue;
        }
        let m = lib.get(&r.macro_name).and_then(|m| m.with_variant(&r.variant)).ok_or_else(|| tr("Unknown macro").to_string())?;
        let mut values = options.clone();
        for (k, v) in parse_values(&r.values) {
            values.insert(k, fill(&v, &options));
        }
        crate::macros::import_properties(prj, &m, false);
        let at = crate::macros::append_page(prj, &m, &values);
        prj.pages[at].generated = true;
        out.pages.push(prj.pages[at].name.clone());
        let here = place(&prj.pages[at]);
        if let Some(i) = linked.iter().position(|(p, _)| *p == here) {
            let (_, old) = linked.remove(i);
            prj.integration.carry_page_links([(old, prj.pages[at].id)]);
        }
    }
    prj.integration.drop_deleted_pages(&prj.pages);
    Ok(out)
}

#[cfg(test)]
mod tests;
