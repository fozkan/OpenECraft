//! Item numbers of the library (roadmap 3.7): the numbering schemes of the kinds of library
//! items (`openecraft_core::item_schemes`) and the shipped items of a kind in number order
//! (`openecraft_core::item_numbers`), derived and only read; the numbers the project's own
//! symbols and function definitions keep (`item_numbers::STORED`), listed and set, and the
//! numbering schemes of the project for them (library kind `numbering_scheme`).

use crate::params::{optional, param, Args, Kind, Param};
use crate::{Info, NumberingScheme, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::model::numbering_schemes::{ItemScheme, Segment, KIND};
use openecraft_core::model::Project;
use openecraft_core::{item_numbers, item_schemes, symbols};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::HashMap;

/// The numbering schemes the enabled plugins of a host offer, kept current by `Plugins`.
pub type Offered = std::sync::Arc<std::sync::RwLock<Vec<NumberingScheme>>>;

#[derive(Default)]
pub struct Numbering {
    offered: Offered,
}

impl Numbering {
    pub fn new(offered: Offered) -> Numbering {
        Numbering { offered }
    }
}

impl Plugin for Numbering {
    fn info(&self) -> Info {
        info("numbering", tr_const!("Item numbers"), tr_const!("Numbering schemes of the library items and the shipped items in number order"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        // These two also read what the plugins offer.
        let read = |o: &Offered| o.read().map(|o| o.clone()).unwrap_or_default();
        let o = self.offered.clone();
        reg.command_ctx("list_numbering_schemes", LIST_HELP, Vec::new(), move |c, _| Ok(schemes(c.project(), &read(&o))));
        add_ctx_commands(reg, CTX_COMMANDS)?;
        let o = self.offered.clone();
        reg.command_ctx("set_numbering_scheme", SET_HELP, SET_PARAMS.to_vec(), move |c, a| c.beside_pages().edit(|p| set_scheme(p, a, &read(&o))));
        // These read only shipped data: they run before a project is open. Only this plugin's
        // commands: a registry shared by several plugins keeps the others as they are.
        for c in reg.commands.iter_mut().filter(|c| SHIPPED.contains(&c.name.as_str())) {
            c.needs_project = false;
        }
        Ok(())
    }
}

/// The commands that need no project: they read shipped data, `list_numbering_schemes` also the schemes of an open one.
const SHIPPED: &[&str] = &["list_numbering_schemes", "library_items"];

const STORED_KIND: &str = tr_const!("Kind of item: symbol (a symbol of the project) or function_definition (a function definition of the project)");

const LIST_HELP: &str = tr_const!("Lists the numbering schemes of the library items: kind, segments, the levels of the tree and the standard of the open project the scheme comes from (general: the project's own, null: shipped)");

const SET_HELP: &str = tr_const!("Gives the item numbers of the project's symbols or function definitions a numbering scheme of the project, a library item, in place of the shipped one; with remove the shipped scheme applies again. Changes no number: answers with the items whose number does not fit the scheme");

const SET_PARAMS: &[Param] = &[
    param("kind", Kind::Str, STORED_KIND),
    optional("segments", Kind::List, tr_const!("The segments in their order: objects with a key (a segment points is compared with the connection points of the item), a name shown for it (default: that of the shipped segment of the key) and the step of new numbers (default 1)")),
    optional("scheme", Kind::Str, tr_const!("Name of a scheme a plugin offers for the kind (offered of list_numbering_schemes), copied into the project in place of segments")),
    optional("remove", Kind::Bool, tr_const!("Remove the scheme instead")),
];

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "library_items",
        help: tr_const!("Lists the shipped library items of a kind with their item numbers, in number order"),
        params: &[
            param("kind", Kind::Str, tr_const!("Kind of library item as list_numbering_schemes names it, e.g. symbol, function_definition, part, plot_frame (the numbers of the macros of a macro library file: list_macros)")).no_file(),
            optional("prefix", Kind::Str, tr_const!("Only the items whose number starts with these segments, e.g. 1.10")),
        ],
        run: |_, a| items(a),
    },
    CtxSpec {
        name: "list_item_numbers",
        help: tr_const!("Lists the symbols and function definitions of the project with the item numbers they keep (null: none)"),
        params: &[optional("kind", Kind::Str, STORED_KIND)],
        run: |c, a| list_stored(c.project(), a),
    },
    CtxSpec {
        name: "set_item_number",
        help: tr_const!("Gives a symbol or function definition of the project an item number by the numbering scheme of its kind, or takes it back; refuses a number that does not fit the scheme, that another item of the kind has, or whose connection points segment differs from the item's connection points"),
        params: &[
            param("kind", Kind::Str, STORED_KIND),
            param("key", Kind::Str, tr_const!("Key of the symbol or function definition")),
            param("number", Kind::Str, tr_const!("The item number, e.g. 1.10.20.10.2.0.1.A for a symbol; empty takes it back")),
        ],
        run: |c, a| c.edit(|p| set_stored(p, a)),
    },
];

fn stored_kind(kind: &str) -> Result<&'static str, String> {
    item_numbers::STORED.iter().copied().find(|k| *k == kind.trim()).ok_or_else(|| tr_fmt!("Item numbers are kept by symbols and function definitions of the project, not by {}", kind))
}

fn list_stored(prj: &Project, a: &Args) -> Result<Value, String> {
    let only = a.str("kind").filter(|k| !k.trim().is_empty()).map(stored_kind).transpose()?;
    let symbols = prj.symbols.iter().map(|u| ("symbol", u.key.as_str(), u.name.clone(), u.number.as_str()));
    let defs = prj.property_db.functions.iter().map(|d| ("function_definition", d.key.as_str(), d.title(), d.number.as_str()));
    let items: Vec<Value> = symbols
        .chain(defs)
        .filter(|(kind, ..)| only.is_none_or(|o| o == *kind))
        .map(|(kind, key, name, number)| json!({ "kind": kind, "key": key, "name": name, "number": (!number.is_empty()).then_some(number) }))
        .collect();
    Ok(json!({ "count": items.len(), "items": items }))
}

fn set_stored(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = stored_kind(a.req("kind"))?;
    let key = a.req("key").trim();
    let Some(mut me) = item_numbers::item(prj, kind, key) else {
        return Err(crate::coded(crate::ErrorKind::NotFound, match kind {
            "symbol" => tr_fmt!("No project symbol {}", key),
            _ => tr_fmt!("No project function definition {}", key),
        }));
    };
    let text = a.req("number").trim();
    let schemes = item_numbers::schemes(prj);
    let number = if text.is_empty() { String::new() } else { item_numbers::parse_stored(&schemes, kind, text)?.to_string() };
    if !number.is_empty() {
        // The problems the number adds to those of the others: with it last, they come last.
        let mut items = item_numbers::stored(prj);
        items.retain(|i| !(i.kind == me.kind && i.key == me.key));
        let before = item_numbers::problems(&schemes, &items).len();
        me.number.clone_from(&number);
        items.push(me);
        if let Some(problem) = item_numbers::problems(&schemes, &items).get(before) {
            return Err(problem.message());
        }
    }
    match kind {
        "symbol" => prj.symbols.iter_mut().filter(|u| u.key == key).for_each(|u| u.number.clone_from(&number)),
        _ => prj.property_db.functions.iter_mut().filter(|d| d.key == key).for_each(|d| d.number.clone_from(&number)),
    }
    Ok(json!({ "kind": kind, "key": key, "number": (!number.is_empty()).then_some(number) }))
}

/// The standard the numbering scheme of `kind` comes from; `None`: the shipped one applies.
fn standard_of<'a>(prj: &'a Project, kind: &str) -> Option<&'a str> {
    prj.library_numbering_scheme(kind).and_then(|_| prj.resolve(KIND, kind)).map(|r| r.standard)
}

fn segments_of(scheme: &ItemScheme) -> Vec<Value> {
    scheme.segments.iter().map(|g| json!({ "key": g.key, "name": item_numbers::segment_name(g), "step": g.step })).collect()
}

/// Whether projects can take a scheme: its kind keeps numbers ([`item_numbers::STORED`]) and it can number something.
pub fn check(scheme: &ItemScheme) -> Result<(), String> {
    stored_kind(&scheme.kind)?;
    if !scheme.is_valid() {
        return Err(tr("A numbering scheme needs segments, each with a key of its own and a step of 1 or more").to_string());
    }
    Ok(())
}

/// The segments `set_numbering_scheme` is given, or those of the scheme of a plugin it names.
fn given_segments(a: &Args, kind: &str, offered: &[NumberingScheme]) -> Result<Vec<Segment>, String> {
    if let Some(name) = a.str("scheme").map(str::trim).filter(|n| !n.is_empty()) {
        if a.value("segments").is_some_and(|v| !v.is_null()) {
            return Err(tr("Give the segments or the scheme of a plugin, not both").to_string());
        }
        let found = offered.iter().find(|s| s.name == name && s.scheme.kind.trim() == kind);
        return found.map(|s| s.scheme.segments.clone()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No plugin offers a numbering scheme {} for the kind {}", name, kind)));
    }
    serde_json::from_value(a.value("segments").cloned().unwrap_or_else(|| json!([]))).map_err(|e| tr_fmt!("Segments of the scheme: {}", e))
}

fn set_scheme(prj: &mut Project, a: &Args, offered: &[NumberingScheme]) -> Result<Value, String> {
    let kind = stored_kind(a.req("kind"))?;
    prj.refuse_shadowed(KIND, kind)?;
    let at = prj.numbering_schemes.iter().position(|s| s.kind == kind);
    if a.flag("remove") {
        let i = at.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The project has no numbering scheme of the kind {}", kind)))?;
        prj.numbering_schemes.remove(i);
        prj.drop_general_pin(KIND, kind);
    } else {
        let mut segments: Vec<Segment> = given_segments(a, kind, offered)?;
        for s in &mut segments {
            s.key = s.key.trim().to_string();
            s.name = s.name.trim().to_string();
        }
        let scheme = ItemScheme { kind: kind.to_string(), segments };
        check(&scheme)?;
        match at {
            Some(i) => prj.numbering_schemes[i] = scheme,
            None => prj.numbering_schemes.push(scheme),
        }
    }
    let schemes = item_numbers::schemes(prj);
    let misfits: Vec<Value> = item_numbers::stored(prj)
        .into_iter()
        .filter(|i| i.kind == kind && item_numbers::parse_stored(&schemes, kind, &i.number).is_err())
        .map(|i| json!({ "key": i.key, "number": i.number }))
        .collect();
    let segments = schemes.iter().find(|s| s.kind == kind).map(segments_of);
    Ok(json!({ "kind": kind, "standard": standard_of(prj, kind), "segments": segments, "misfits": misfits }))
}

/// The scheme of every kind: that of the project or of a standard of it, else the shipped one; and those the plugins offer.
fn schemes(prj: &Project, offered: &[NumberingScheme]) -> Value {
    let list: Vec<Value> = item_schemes::builtin()
        .iter()
        .map(|s| {
            let segments = match item_numbers::applying(prj, s.kind) {
                Some(own) => segments_of(&own),
                None => s.segments.iter().map(|g| json!({ "key": g.key, "name": tr(g.name), "step": g.step })).collect(),
            };
            json!({ "kind": s.kind, "segments": segments, "rest": s.rest, "open": s.open, "tree_depth": s.tree_depth, "standard": standard_of(prj, s.kind) })
        })
        .collect();
    let offered: Vec<Value> = offered.iter().map(|s| json!({ "name": s.name, "title": s.title, "description": s.description, "kind": s.scheme.kind, "segments": segments_of(&s.scheme) })).collect();
    json!({ "schemes": list, "offered": offered })
}

fn items(a: &Args) -> Result<Value, String> {
    let kind = a.req("kind");
    let Some(scheme) = item_schemes::scheme(kind) else {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown kind of library item: {}", kind)));
    };
    let prefix = match a.str("prefix").map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            // Blanks around a segment are no part of it (`1. 10`).
            let trimmed = p.split('.').map(str::trim).collect::<Vec<_>>().join(".");
            Some(comparable(&scheme.parse(&trimmed).ok_or_else(|| tr_fmt!("Invalid item number: {}", p))?.to_string()))
        }
        None => None,
    };
    // A symbol's copies in the other sets share its number: the set tells them apart.
    let sets: HashMap<&str, &str> = if kind == "symbol" { symbols::library().iter().map(|d| (d.key, item_schemes::symbol_set(d.category))).collect() } else { HashMap::new() };
    // By the text at a dot: the last segment of a part number (and a macro name) holds dots of
    // its own, so a number printed here and the start of a part number find their items.
    let items: Vec<Value> = item_numbers::shipped(kind)
        .into_iter()
        .map(|(key, n)| (key, n.to_string()))
        .filter(|(_, n)| {
            prefix.as_ref().is_none_or(|p| {
                let n = comparable(n);
                n == *p || n.strip_prefix(p.as_str()).is_some_and(|rest| rest.starts_with('.'))
            })
        })
        .map(|(key, n)| match sets.get(key.as_str()) {
            Some(set) => json!({ "key": key, "number": n, "set": set }),
            None => json!({ "key": key, "number": n }),
        })
        .collect();
    Ok(json!({ "kind": kind, "count": items.len(), "items": items }))
}

/// A number as the prefix is compared with it: in lower case, digit segments without leading
/// zeros (`01.10` is `1.10`, `1.10.20.10.2.0.1.a` the NO contact).
fn comparable(number: &str) -> String {
    number
        .split('.')
        .map(|s| match s.trim_start_matches('0') {
            _ if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) => s.to_lowercase(),
            "" => "0".to_string(),
            digits => digits.to_string(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests;
