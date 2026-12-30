//! The options and rules of the configurator as a configuration (roadmap 2.24 PR 8): an option becomes a parameter of
//! a macro, a rule a component of it and its condition the `enable` of that component. The pages the rules generated go
//! over to the configuration with all that is on them. What a component would read otherwise than the rule did is
//! refused.

use super::*;
use crate::config::{is_page_of, page_of, parse_values, problems, Wanted};
use crate::macro_boxes::by_hand;
use crate::macro_class::components::INDEX;
use crate::macro_class::PART;
use crate::macros::MacroLibrary;
use crate::model::config::{clauses, ConfigOption, Configuration, Rule};
use crate::model::macro_class::{Component, Parameter, ParameterKind, Values};
use crate::symlib::inputs;
use std::collections::HashMap;

/// The name of the macro and the configuration when none is given.
const NAME: &str = "Configurator";

/// What a conversion did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Converted {
    /// The id of the configuration.
    pub instance: u64,
    /// Options with the names of their parameters, where these are others.
    pub renamed: Vec<(String, String)>,
    /// Options that stay because the condition of a project option reads them.
    pub kept_options: Vec<String>,
    /// The generated pages, which are those of the configuration now.
    pub pages: Vec<Made>,
    /// Those of them the next run changes or deletes, as the rules would have replaced or removed them.
    pub outdated: Vec<Made>,
}

/// Makes one macro and one configuration, both named `name`, of the options and rules; the macros are those the rules
/// find ([`macros::find`]). Nothing on a page changes. Refused without a change, with the reasons: a missing
/// macro, a rule or an option a component would read otherwise, a page that does not name its rule, a released page.
pub fn convert(prj: &mut Project, lib: &MacroLibrary, name: Option<&str>) -> Result<Converted, String> {
    let mut next = prj.clone();
    let out = converted(&mut next, lib, name)?;
    *prj = next;
    Ok(out)
}

fn converted(prj: &mut Project, lib: &MacroLibrary, name: Option<&str>) -> Result<Converted, String> {
    if prj.configuration.rules.is_empty() {
        return Err(tr("The configurator has no rules to convert").into());
    }
    prj.name_rules();
    let cfg = prj.configuration.clone();
    let mut lib = lib.clone();
    let mut wrong = problems(prj, &lib);
    wrong.extend(unfit(&cfg.options));
    let unnamed = |p: &&Page| p.is_of_rules() && (p.made_by.is_none() || p.generated_box().is_none());
    wrong.extend(prj.whole_pages().filter(unnamed).map(|p| tr_fmt!("Page {} does not name its rule: generate the pages first, or make it your own in its properties", p.name)));
    refuse(wrong)?;
    let locked = Refusal::of(prj, prj.pages.iter().filter(|p| p.is_of_rules()).map(|p| p.id));
    if !locked.is_empty() {
        return Err(locked.refuse());
    }

    let words = words(cfg.options.iter().map(|o| o.name.as_str()), "option", &[INDEX, PART, VARIANT]);
    let keys = words_of_rules(prj, &cfg);
    let options = cfg.values();
    let (mut components, mut asked, mut wrong) = (Vec::new(), Vec::new(), Vec::new());
    for (n, (r, key)) in cfg.rules.iter().zip(&keys).enumerate() {
        let w = page_of(prj, &lib, r, &options)?;
        match component(&cfg, &words, r, key, &w, macros::find(prj, &lib, &r.macro_name).unwrap_or(&w.m)) {
            Ok(c) => components.push(c),
            Err(e) => wrong.push(tr_fmt!("Rule {}: {}", n + 1, e)),
        }
        asked.push(w);
    }
    refuse(wrong)?;

    let name = free_name(prj, &lib, name)?;
    let parameters = cfg.options.iter().zip(&words).map(|(o, word)| parameter(o, word)).collect();
    lib.macros.insert(0, Macro { name: name.clone(), parameters, components, ..Default::default() });
    let id = instances::create(prj, &lib, &name, &name)?;
    let given = cfg.options.iter().zip(&words).map(|(o, word)| (word.clone(), Some(o.value.clone()))).collect();
    instances::set_values(prj, id, &given, &BTreeMap::new())?;
    let i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let base = bare(prj);
    let tree = instances::tree(&base, &i)?;
    refuse(differing(&base, &cfg, &i, &tree, &keys, &asked)?)?;

    // The boxes of the pages, in the order of the pages.
    let mut boxes = Vec::new();
    for p in prj.whole_pages().filter(|p| p.is_of_rules()) {
        let Some(b) = p.generated_box() else { continue };
        let rule = b.made_by.as_ref().and_then(|by| cfg.rules.iter().position(|r| r.key == by.path));
        let path = rule.map_or_else(|| b.made_by.clone().unwrap_or_default().path, |n| keys[n].clone());
        let node = tree.iter().find(|n| n.path == path && n.state == State::On && rule.is_some_and(|r| is_page_of(p, &asked[r].record)));
        let now = node.map(|n| Ok::<_, String>(record(n, &drawing(&base, n)?, id))).transpose()?;
        boxes.push(taken(&base, p, b, MadeBy { instance: id, path }, now));
    }
    let mut out = Converted { instance: id, ..Default::default() };
    for (p, new) in prj.whole_pages_mut().filter(|p| p.is_of_rules() && p.generated_box().is_some()).zip(boxes) {
        out.pages.push(Made { path: new.made_by.clone().unwrap_or_default().path, id: p.id, page: p.name.clone() });
        p.made_by.clone_from(&new.made_by);
        if let Some(b) = p.generated_box_mut() {
            *b = new;
        }
    }
    prj.configuration.rules.clear();
    let read: BTreeSet<&str> = prj.model_options.options.iter().flat_map(|o| clauses(&o.condition).flatten()).map(|c| c.option).collect();
    prj.configuration.options.retain(|o| read.contains(o.name.as_str()));
    out.kept_options = prj.configuration.options.iter().map(|o| o.name.clone()).collect();
    out.renamed = cfg.options.into_iter().map(|o| o.name).zip(words).filter(|(name, word)| name != word).collect();
    out.outdated = outdated(prj, &i, &tree).into_iter().map(|(made, _)| made).collect();
    Ok(out)
}

fn refuse(wrong: Vec<String>) -> Result<(), String> {
    if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
}

/// The options that cannot be parameters: a parameter has no blanks around its value, and what a value has in braces
/// would be a placeholder to the macro in another way than to the rules.
fn unfit(options: &[ConfigOption]) -> Vec<String> {
    let braces = |t: &str| t.contains(['{', '}']);
    let mut out = Vec::new();
    for (i, o) in options.iter().enumerate() {
        if options[..i].iter().any(|x| x.name == o.name) {
            out.push(tr_fmt!("Option {} is there twice", o.name));
        }
        if braces(&o.name) || o.choices.iter().chain([&o.value]).any(|v| braces(v) || v.trim() != v) {
            out.push(tr_fmt!("Option {}: a parameter takes no braces and no blanks around a value", o.name));
        }
        if !o.choices.is_empty() && !o.choices.contains(&o.value) {
            out.push(tr_fmt!("Option {}: {} is not one of its choices", o.name, o.value));
        }
    }
    out
}

/// A word of the format language for each of `names`, none twice and none of `taken`: the name itself where it is one,
/// else one made of it, or of `other` if it has no letters.
fn words<'n>(names: impl Iterator<Item = &'n str>, other: &str, taken: &[&str]) -> Vec<String> {
    let names: Vec<&str> = names.collect();
    let fits = |word: &str| inputs::valid_name(word) && !taken.contains(&word);
    let mut used: BTreeSet<String> = names.iter().filter(|n| fits(n)).map(|n| n.to_string()).collect();
    let mut word = |name: &str| {
        if fits(name) {
            return name.to_string();
        }
        let plain: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        let plain = plain.trim_matches('_');
        let base = if plain.starts_with(|c: char| c.is_ascii_lowercase()) { plain.to_string() } else { format!("{other}_{plain}").trim_end_matches('_').to_string() };
        let free = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(|w| fits(w) && !used.contains(w)).unwrap_or(base);
        used.insert(free.clone());
        free
    };
    names.into_iter().map(&mut word).collect()
}

/// The keys of the components: those of the rules, which are words unless somebody wrote them into the file. None is
/// that of a rule that is gone and has a page.
fn words_of_rules(prj: &Project, cfg: &Configuration) -> Vec<String> {
    let gone: Vec<&str> = prj.whole_pages().filter(|p| p.is_of_rules()).filter_map(|p| p.made_by.as_ref()).map(|by| by.path.as_str()).filter(|key| cfg.rules.iter().all(|r| r.key != *key)).collect();
    words(cfg.rules.iter().map(|r| r.key.as_str()), "rule", &gone)
}

/// The name of the macro and the configuration: `name`, which neither may have yet, else one that is free.
fn free_name(prj: &Project, lib: &MacroLibrary, name: Option<&str>) -> Result<String, String> {
    let free = |name: &str| macros::find(prj, lib, name).is_none() && prj.configuration.instances.iter().all(|i| i.name != name);
    match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) if free(name) => Ok(name.into()),
        Some(name) => Err(tr_fmt!("There is already a macro or a configuration {}", name)),
        None => Ok(std::iter::once(NAME.to_string()).chain((2..).map(|n| format!("{NAME} {n}"))).find(|n| free(n)).unwrap_or_default()),
    }
}

/// The option `o` as the parameter `word`. It is a text, as the conditions compare it. One that can be blank is so
/// when no value is given.
fn parameter(o: &ConfigOption, word: &str) -> Parameter {
    let blank = o.choices.is_empty() || o.choices.iter().any(String::is_empty);
    Parameter { name: word.into(), kind: ParameterKind::Text, default: Some(if blank { String::new() } else { o.value.clone() }), values: o.choices.clone() }
}

/// The rule `r`, which asks for `w` from the macro `m`, as the component `key`.
fn component(cfg: &Configuration, words: &[String], r: &Rule, key: &str, w: &Wanted, m: &Macro) -> Result<Component, String> {
    if !m.components.is_empty() {
        return Err(tr_fmt!("The macro {} contains others, which the rule does not insert and a component would", m.name));
    }
    let has = |list: &[Parameter]| list.iter().any(|p| p.name == VARIANT);
    let chooses = has(&m.parameter_list());
    let valued = w.values.contains_key(VARIANT);
    let twice = if m.is_class() { valued && !r.variant.is_empty() } else { w.m.takes(VARIANT) && (valued || !r.variant.is_empty()) };
    if chooses && twice {
        return Err(tr_fmt!("The macro {} reads a value named variant, which chooses the variant of a component", m.name));
    }
    let own = parse_values(&r.values);
    let mut values = Values::new();
    for name in w.values.keys().filter(|name| w.m.takes(name)) {
        let rule = match own.get(name) {
            Some(text) => expression(text, &cfg.options, words).ok_or_else(|| tr_fmt!("The value {} has a placeholder within braces", text))?,
            None => cfg.options.iter().zip(words).find(|(o, _)| o.name == *name).map(|(_, word)| word.clone()).unwrap_or_default(),
        };
        values.insert(name.clone(), rule);
    }
    if chooses && !r.variant.is_empty() {
        values.insert(VARIANT.into(), quoted(&r.variant));
    }
    Ok(Component { key: key.into(), macro_name: m.name.clone(), enable: enable(cfg, words, &r.condition)?, values, ..Default::default() })
}

/// The condition of a rule as an expression over the parameters `words`.
fn enable(cfg: &Configuration, words: &[String], condition: &str) -> Result<String, String> {
    let mut all = Vec::new();
    for clause in clauses(condition) {
        let c = clause?;
        let at = cfg.options.iter().position(|o| o.name == c.option).ok_or_else(|| tr_fmt!("Unknown option {}", c.option))?;
        let word = &words[at];
        all.push(match (&c.values[..], c.negated) {
            ([value], false) => format!("{word} = {}", quoted(value)),
            ([value], true) => format!("{word} <> {}", quoted(value)),
            (values, negated) => {
                let list: Vec<String> = values.iter().map(|v| quoted(v)).collect();
                let one = format!("{word} in [{}]", list.join(", "));
                if negated { format!("not ({one})") } else { one }
            }
        });
    }
    Ok(all.join(" and "))
}

/// The value `text` of a rule as an expression: its text with the parameters `words` in place of `{OPTION}`. None if
/// one is within braces: together they could name another placeholder.
fn expression(text: &str, options: &[ConfigOption], words: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    let (mut literal, mut open, mut rest) = (String::new(), false, text);
    while let Some(c) = rest.chars().next() {
        let names = |o: &ConfigOption| rest.strip_prefix('{').and_then(|t| t.strip_prefix(o.name.as_str())).and_then(|t| t.strip_prefix('}'));
        if let Some((after, word)) = options.iter().zip(words).find_map(|(o, word)| Some((names(o)?, word))) {
            if open {
                return None;
            }
            if !literal.is_empty() {
                parts.push(quoted(&std::mem::take(&mut literal)));
            }
            parts.push(word.clone());
            rest = after;
            continue;
        }
        open = c == '{' || (open && c != '}');
        literal.push(c);
        rest = &rest[c.len_utf8()..];
    }
    if !literal.is_empty() || parts.is_empty() {
        parts.push(quoted(&literal));
    }
    Some(parts.join(" & "))
}

/// `text` as a text of the format language.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The project without pages and devices, in which a macro is placed as if nothing else were there.
pub(super) fn bare(prj: &Project) -> Project {
    let mut base = prj.without_pages();
    base.drop_switched_off_pages();
    base.model_options = Default::default();
    base.devices = Default::default();
    base.strips = Default::default();
    base.plugs = Default::default();
    base.plc_cards = Default::default();
    base.cables.clear();
    base.harnesses.clear();
    // A device in a cabinet would keep its id, and with it the values set by hand.
    base.layout.enclosures.clear();
    base.sync_device_ids();
    base
}

/// The rules whose component gives another page than they do, also those whose condition does not hold now, and those
/// whose page cannot be made although it does.
fn differing(base: &Project, cfg: &Configuration, i: &ConfigInstance, tree: &[Node], keys: &[String], asked: &[Wanted]) -> Result<Vec<String>, String> {
    let all = ConfigInstance { pins: keys.iter().map(|key| (key.clone(), Pin::On)).collect(), ..i.clone() };
    let every = instances::tree(base, &all)?;
    let placed = |key: &String| {
        let node = every.iter().find(|n| n.path == *key)?;
        if node.state == State::On { drawing(base, node).and_then(|m| m.placed(base, &node.given)).ok() } else { None }
    };
    let mut wrong = Vec::new();
    for (n, ((r, key), w)) in cfg.rules.iter().zip(keys).zip(asked).enumerate() {
        let holds = cfg.holds(&r.condition)?;
        let state = if holds { State::On } else { State::Off };
        let as_before = tree.iter().any(|n| n.path == *key && n.state == state);
        let same = match (w.m.placed(base, &w.values), placed(key)) {
            (Ok(was), Some(now)) => (&was.clip, &was.page_description, &was.variant) == (&now.clip, &now.page_description, &now.variant),
            (Err(e), _) if holds => {
                wrong.push(tr_fmt!("Rule {}: {}", n + 1, e));
                continue;
            }
            (was, now) => was.is_err() && now.is_none(),
        };
        if !same || !as_before {
            wrong.push(tr_fmt!("Rule {}: as a component the macro {} would give another page", n + 1, r.macro_name));
        }
    }
    Ok(wrong)
}

/// The box `b` of `page`, one of a rule, as one of the component `by`: what the page has, as the component would have
/// recorded it (`now` where it gives the same), and with the fingerprints of what was generated, so that what was
/// changed by hand since is known. Without them, where the macro is another one by now, the page stays as a whole.
fn taken(base: &Project, page: &Page, b: &MacroBox, by: MadeBy, now: Option<MacroBox>) -> MacroBox {
    let m = super::follow::former(base, b);
    let mut out = MacroBox { made_by: Some(by), ..b.clone() };
    let Some(m) = m else { return out };
    if let Some(made) = as_generated(base, page, &m, b) {
        (out.children, out.drawn, out.rows, out.prints) = (made.children, made.drawn, made.rows, made.prints);
    }
    if m.is_class() && !b.variant.is_empty() {
        // The variant of a macro with parameters is one of its values.
        out.variant.clear();
        if m.parameter_list().iter().any(|p| p.name == VARIANT) {
            out.values.entry(VARIANT.into()).or_insert_with(|| b.variant.clone());
        }
    }
    match now {
        Some(now) => MacroBox { id: out.id, items: out.items, children: out.children, drawn: out.drawn, rows: out.rows, prints: out.prints, ..now },
        None => out,
    }
}

/// The box `b` of `page` with children and fingerprints as they were when it was generated from `m`: those of a page
/// made again on its own, whose items stand for those of `b` in their order.
fn as_generated(base: &Project, page: &Page, m: &Macro, b: &MacroBox) -> Option<MacroBox> {
    let placed = m.placed(base, &b.values).ok()?;
    let mut again = base.clone();
    // The second one finds the tags of its devices taken, and gets others.
    for at in [0, 1] {
        insert(&mut again, (at, 0), &placed, &placed.clip.structure(), b.clone(), macros::page_kind(m));
        again.sync_device_ids();
        super::follow::show_all_cores(&mut again);
        by_hand::note_generated(&mut again, at, &BTreeSet::new(), &BTreeSet::new(), false);
    }
    let [first, second] = [0, 1].map(|at| again.pages[at].generated_box().cloned());
    let (mut made, second) = (first?, second?);
    if made.items.len() != b.items.len() {
        return None;
    }
    let ids: HashMap<u64, u64> = made.items.iter().copied().zip(b.items.iter().copied()).collect();
    // A device that got another tag has no parts if the macro has only a contact of it.
    for (n, row) in by_hand::rows(&again, &again.pages[0]).iter().enumerate().filter(|(_, row)| !row.cable) {
        let symbol = again.pages[0].symbols.iter().find(|s| s.tag == row.tag).and_then(|s| ids.get(&s.id));
        let renamed = page.symbols.iter().find(|s| Some(&s.id) == symbol).is_some_and(|s| s.tag != row.tag);
        if let (true, Some(print), Some(other)) = (renamed, made.rows.get_mut(n), second.rows.get(n)) {
            *print = *other;
        }
    }
    for child in made.children.values_mut() {
        child.item = *ids.get(&child.item)?;
    }
    Some(made)
}

#[cfg(test)]
mod tests;
