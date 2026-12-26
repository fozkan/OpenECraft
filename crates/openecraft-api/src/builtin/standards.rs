//! The standards of the project (roadmap 3.6): the ordered list that every lookup of a
//! library item walks down to General, the lists of single kinds, pinned items and the
//! items of the standards other than General (`openecraft_core::model::standards`). A
//! standard holds the kinds of `standards::HELD` only; the commands refuse the others. Symbols
//! (`standards::SHIPPED`) are listed and pinned too, but the standards other than General
//! that draw them are shipped with the program: they cannot be copied or removed.

use crate::params::{optional, param, Args, Kind};
use crate::{Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::model::released::Refusal;
use openecraft_core::model::standards::{scheme_key, Library, Standards, GENERAL, GENERAL_ONLY, HELD, KINDS, ONE, SHIPPED};
use openecraft_core::store::library_sync::Moved;
use openecraft_core::block_format::tables;
use openecraft_core::{forms, frame, item_numbers, marking};
use openecraft_core::model::{Page, PageKind, Project, ReportId};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::rc::Rc;

pub struct StandardsPlugin;

impl Plugin for StandardsPlugin {
    fn info(&self) -> Info {
        info("standards", tr_const!("Standards"), tr_const!("The ordered standards of the project that library items are looked up in, first match down to General"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

const KIND: &str = tr_const!("Kind of library item a standard can hold, as can_hold of list_standards names it: e.g. plot_frame, title_block or symbol");
const KEY: &str = tr_const!("Key of the item: its name; project for the plot style table; the key of a symbol; the name of the report for its form, <report>/<scheme> for a report scheme, the kind it numbers for a numbering scheme");
const MASTER_OF: &str = tr_const!("The standard of the project the master library is for; default: general");

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_standards",
        help: tr_const!("Shows the standards of the project in their order, the lists of single kinds, the pinned items and how many items each standard holds"),
        params: &[],
        run: |c, _| Ok(show(c.project())),
    },
    CtxSpec {
        name: "set_standards",
        help: tr_const!("Sets the standards of the project in their order; General always comes last and may only be named there"),
        params: &[
            param("order", Kind::Str, tr_const!("Standards separated by commas, first match wins, e.g. acme, nfpa; empty: General alone; names are written in lower case and hold letters, digits, _ - . only")),
            optional("kind", Kind::Str, tr_const!("Only for this kind of library item (e.g. plot_frame): general alone gives it General alone, an empty order takes it back to the project's list")),
        ],
        run: |c, a| c.edit(|p| set_order(p, a)),
    },
    CtxSpec {
        name: "adopt_us_conventions",
        help: tr_const!("Takes up the US conventions: lengths in inches, the NFPA symbols in front of the other standards and the ladder frame of 11 x 17 in (rungs numbered after the page) for the pages that choose no frame"),
        params: &[],
        run: |c, _| {
            c.edit(|p| {
                openecraft_core::us::adopt(p)?;
                Ok(json!({ "units": "in", "default_frame": p.forms.default_frame, "standards": show(p) }))
            })
        },
    },
    CtxSpec {
        name: "pin_library_item",
        help: tr_const!("Pins a library item to a standard of its kind's list, so that its key resolves from there whatever stands in front of it"),
        params: &[
            param("kind", Kind::Str, KIND),
            param("key", Kind::Str, KEY),
            param("standard", Kind::Str, tr_const!("The standard; empty takes the pin back")),
        ],
        run: |c, a| c.edit(|p| pin(p, a)),
    },
    CtxSpec {
        name: "copy_library_item",
        help: tr_const!("Copies a library item into a standard other than General, as the project resolves it now or from another standard"),
        params: &[
            param("kind", Kind::Str, KIND),
            param("key", Kind::Str, KEY),
            param("standard", Kind::Str, tr_const!("The standard to copy it into")),
            optional("from", Kind::Str, tr_const!("The standard to copy it from (default: the one it resolves from)")),
        ],
        run: |c, a| c.edit(|p| copy(p, a)),
    },
    CtxSpec {
        name: "remove_library_item",
        help: tr_const!("Removes a library item from a standard other than General"),
        params: &[
            param("kind", Kind::Str, KIND),
            param("key", Kind::Str, KEY),
            param("standard", Kind::Str, tr_const!("The standard to remove it from")),
        ],
        run: |c, a| c.edit(|p| remove(p, a)),
    },
    CtxSpec {
        name: "set_library_master",
        help: tr_const!("Sets the master library of a standard of the project, General unless named: a project folder or library folder of the company whose newer items the editor offers to take in Synchronize library, when the project is opened and on request; empty takes it back"),
        params: &[param("folder", Kind::Str, tr_const!("The folder of the master library; empty: none")), optional("standard", Kind::Str, MASTER_OF)],
        run: |c, a| c.edit(|p| set_master(p, a)),
    },
    CtxSpec {
        name: "set_library_follow",
        help: tr_const!("Sets how the project follows the master library of a standard, General unless named: offer lists its newer items in Synchronize library for the user to take; apply takes the items newer in the master without asking, as one undo step, when the project is opened and on Synchronize library (never a new item, one changed on both sides, a newer project copy or a pinned item)"),
        params: &[param("mode", Kind::Str, tr_const!("offer or apply")), optional("standard", Kind::Str, MASTER_OF)],
        run: |c, a| c.edit(|p| set_follow(p, a)),
    },
    CtxSpec {
        name: "resolve_library_item",
        help: tr_const!("Shows which standard a key of a library item resolves from and which standards have it"),
        params: &[param("kind", Kind::Str, KIND), param("key", Kind::Str, KEY)],
        run: |c, a| resolve(c.project(), a),
    },
    CtxSpec {
        name: "adopt_standard_keys",
        help: tr_const!("Rewrites the old keys of national and NFPA symbols the pages place (gb_coil_km, ch_term, nfpa_no) to the keys they draw (coil, term, no) and puts their standard first in the list of symbols; refused for keys of several standards and when a symbol would be drawn otherwise"),
        params: &[],
        run: |c, _| c.edit(|p| p.adopt_standard_keys().map(|done| json!({ "rewritten": done, "standards": show(p) }))),
    },
];

fn show(prj: &Project) -> Value {
    let s = &prj.standards;
    let count = |lib: &Library| -> serde_json::Map<String, Value> { lib.shelf().keys().into_iter().filter(|(_, keys)| !keys.is_empty()).map(|(kind, keys)| (kind.to_string(), json!(keys.len()))).collect() };
    json!({
        "order": s.list(""),
        "kinds": s.kinds.keys().map(|k| (k.clone(), json!(s.list(k)))).collect::<serde_json::Map<_, _>>(),
        "pins": s.pins,
        "masters": s.masters,
        "followed": s.followed,
        "can_hold": HELD.iter().chain(&SHIPPED).collect::<Vec<_>>(),
        "general_only": { "kinds": GENERAL_ONLY, "reason": tr("Items of these kinds belong to the plant or to this project, whatever the standard: a change of the list must not change parts, connections or data") },
        "items": s.libraries.iter().map(|(name, lib)| (name.clone(), Value::Object(count(lib)))).collect::<serde_json::Map<_, _>>(),
    })
}

/// The kind `name` names: one of [`HELD`] or of [`SHIPPED`].
fn kind_of(a: &Args, name: &str) -> Result<&'static str, String> {
    let kind = a.req(name).trim();
    let listed = || HELD.iter().chain(&SHIPPED).copied().collect::<Vec<_>>().join(", ");
    if GENERAL_ONLY.contains(&kind) {
        return Err(tr_fmt!("A standard cannot hold {}: items of this kind belong to the plant or to this project, whatever the standard. Only {} can belong to one", kind, listed()));
    }
    if KINDS.contains(&kind) && !Standards::lists_kind(kind) {
        return Err(tr_fmt!("A standard cannot hold {} yet: only {}", kind, listed()));
    }
    HELD.iter().chain(&SHIPPED).copied().find(|k| *k == kind).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown kind of library item: {} (one of {})", kind, listed())))
}

/// The kind `name` names, of the ones a standard of the project holds ([`HELD`]): the
/// symbols of the standards are shipped with the program.
fn held_kind_of(a: &Args, name: &str) -> Result<&'static str, String> {
    let kind = kind_of(a, name)?;
    if SHIPPED.contains(&kind) {
        return Err(tr_fmt!("The standards draw the symbols shipped with the program, which cannot be copied into a standard or removed from it: pin a symbol to a standard or change the list instead"));
    }
    Ok(kind)
}

/// Whether the standard `standard` has the item `key` of `kind`: a shipped drawing of a symbol.
fn has(prj: &Project, kind: &str, key: &str, standard: &str) -> bool {
    match SHIPPED.contains(&kind) {
        true => openecraft_core::symbols::drawing(standard, key).is_some(),
        false => prj.shelf(standard).is_some_and(|s| s.has(kind, key)),
    }
}

fn standard_of(text: &str) -> Result<String, String> {
    Standards::name(text).ok_or_else(|| tr_fmt!("Not a name of a standard: {} (letters, digits, _ - . only)", text.trim()))
}

/// The standards of `text` in their order, General left out; `None` for an empty text.
/// General may only be named last.
fn order_of(text: &str) -> Result<Option<Vec<String>>, String> {
    let names: Vec<String> = text.split(',').filter(|n| !n.trim().is_empty()).map(standard_of).collect::<Result<_, _>>()?;
    if names.is_empty() {
        return Ok(None);
    }
    if names.iter().rev().skip(1).any(|n| n == GENERAL) {
        return Err(tr_fmt!("General always comes last: {}", names.join(", ")));
    }
    let mut order: Vec<String> = Vec::new();
    for name in names {
        if name != GENERAL && !order.contains(&name) {
            order.push(name);
        }
    }
    Ok(Some(order))
}

/// An item a page or a report block is drawn with, of the kinds it takes whole.
struct Drawn {
    kind: &'static str,
    key: String,
    /// The standard it comes from; `None` for a built-in item.
    standard: Option<String>,
    /// Nothing has the key: the page falls back to another item, or it needs none.
    missing: bool,
    item: Rc<Value>,
}

/// The plot frame and the title block of every page and the form, scheme and definition of every report page, then
/// those of every report block, as the project finds them now, to compare a change of the standards with ([`changes`]).
fn drawn(prj: &Project) -> Vec<Vec<Drawn>> {
    type Found = (Option<String>, bool, Rc<Value>);
    let builtin_blocks: Vec<String> = forms::builtin().into_iter().map(|f| f.name).collect();
    let mut found: BTreeMap<(&'static str, String), Found> = BTreeMap::new();
    let mut of = |kind: &'static str, key: String| {
        let (standard, missing, item) = found.entry((kind, key.clone())).or_insert_with(|| {
            let standard = prj.resolve(kind, &key).map(|r| r.standard.to_string());
            let (builtin, item) = match kind {
                "title_block" => (builtin_blocks.contains(&key), serde_json::to_value(&*forms::find(prj, &key))),
                // A frame a standard replaced is asked for, also when a built-in one has its name.
                "plot_frame" => (false, serde_json::to_value(frame::find(prj, &key))),
                _ => (false, Ok(standard.as_deref().and_then(|s| prj.shelf(s)).and_then(|s| s.item(kind, &key).ok().flatten()).unwrap_or_default())),
            };
            (standard.clone(), standard.is_none() && !builtin, Rc::new(item.unwrap_or_default()))
        });
        Drawn { kind, key, standard: standard.clone(), missing: *missing, item: item.clone() }
    };
    // Always three, so that they can be compared one by one; an empty key: no such item is needed.
    let mut report = |report: Option<(ReportId, &str)>| {
        let (report, scheme) = report.unwrap_or((ReportId::new(""), ""));
        let named = !scheme.is_empty() && prj.library_report_scheme(report, scheme).is_some();
        let name = report.as_str().to_string();
        let scheme = if scheme.is_empty() { String::new() } else { scheme_key(report, scheme) };
        [of("report_scheme", scheme), of("report_form", if named { String::new() } else { name.clone() }), of("report_definition", name)]
    };
    let pages: Vec<_> = prj.pages.iter().map(|p| report(report_of(p))).collect();
    let blocks: Vec<_> = prj.report_blocks.iter().map(|b| Vec::from(report(Some((b.kind, &b.scheme))))).collect();
    let page = |(i, report): (usize, [Drawn; 3])| [of("plot_frame", frame::page_frame_name(prj, i).to_string()), of("title_block", forms::title_block_name(prj, i))].into_iter().chain(report).collect();
    pages.into_iter().enumerate().map(page).chain(blocks).collect()
}

/// What a change of the standards is compared with ([`changes`]).
struct Before {
    /// Of each page, then of each report block ([`drawn`]).
    users: Vec<Vec<Drawn>>,
    /// Of the project as a whole: the global replacement tables its formats name, the labeling scheme chosen and the
    /// numbering schemes of the kinds whose items keep a number.
    project: Vec<Drawn>,
}

impl Before {
    fn of(prj: &Project) -> Before {
        let tables = tables::used_global(prj).into_iter().map(|t| whole(prj, "table", t));
        let labeling = marking::scheme(prj, None).map(|s| whole(prj, "labeling_scheme", s.name));
        let stored = item_numbers::stored(prj);
        let numbered = item_numbers::STORED.iter().filter(|k| stored.iter().any(|i| i.kind == **k)).map(|k| whole(prj, "numbering_scheme", k.to_string()));
        Before { users: drawn(prj), project: tables.chain(labeling).chain(numbered).collect() }
    }
}

/// The item `key` of `kind` the project as a whole uses, as it finds it now.
fn whole(prj: &Project, kind: &'static str, key: String) -> Drawn {
    let standard = prj.resolve(kind, &key).map(|r| r.standard.to_string());
    let (missing, item) = match kind {
        "table" => (!tables::exists(prj, &key), serde_json::to_value(prj.library_table(&key))),
        // Without one in the standards the shipped scheme applies.
        "numbering_scheme" => (false, serde_json::to_value(item_numbers::applying(prj, &key))),
        _ => {
            let scheme = marking::scheme(prj, Some(&key));
            (scheme.is_none(), serde_json::to_value(scheme))
        }
    };
    Drawn { kind, key, standard, missing, item: Rc::new(item.unwrap_or_default()) }
}

/// The report of a page and its scheme; none for a page that shows a table kept in it.
fn report_of(page: &Page) -> Option<(ReportId, &str)> {
    let PageKind::Report(kind) = page.kind else { return None };
    match &page.report {
        Some(r) if r.frozen.is_some() => None,
        r => Some((kind, r.as_ref().map_or("", |r| &r.scheme))),
    }
}

/// At most five names, then `…`.
fn shortened(names: &[&str]) -> String {
    if names.len() > 5 { format!("{}, …", names[..5].join(", ")) } else { names.join(", ") }
}

/// What a change of the standards does to the pages, the report blocks and the project as a whole: the items that differ
/// with the standards they came from and come from (`null`: built in, or none), their pages, which of these are
/// released, and their report blocks. Refused, naming the pages and blocks, when an item they use is no longer found:
/// they would fall back to another one without a word, which `delete_frame` refuses too. A report without a form of
/// its own shows all its columns, so a form may go. A table a format names and the labeling scheme chosen have to stay
/// too: the format would show an error and the markers could not be exported.
fn changes(prj: &Project, before: &Before) -> Result<Value, String> {
    let after = drawn(prj);
    let pairs = || before.users.iter().zip(&after).enumerate().flat_map(|(page, (b, a))| b.iter().zip(a).map(move |(b, a)| (page, b, a)));
    let lost = |b: &Drawn, a: &Drawn| a.kind != "report_form" && b.standard.is_some() && a.missing;
    let user = |i: usize| prj.pages.get(i).map_or_else(|| prj.report_blocks[i - prj.pages.len()].name.as_str(), |p| p.name.as_str());
    if let Some((_, _, first)) = pairs().find(|(_, b, a)| lost(b, a)) {
        let pages: Vec<&str> = pairs().filter(|(_, b, a)| lost(b, a) && (a.kind, &a.key) == (first.kind, &first.key)).map(|(i, ..)| user(i)).collect();
        return Err(match first.kind {
            "report_scheme" => tr_fmt!("The report scheme {} is used by {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
            "report_definition" => tr_fmt!("The report definition {} is used by {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
            "title_block" => tr_fmt!("The title block {} is used by the pages {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
            _ => tr_fmt!("The plot frame {} is used by the pages {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
        });
    }
    let whole: Vec<(&Drawn, Drawn)> = before.project.iter().map(|b| (b, whole(prj, b.kind, b.key.clone()))).collect();
    if let Some((b, _)) = whole.iter().find(|(b, a)| lost(b, a)) {
        return Err(match b.kind {
            "table" => {
                let mut readers: Vec<String> = tables::used(prj).into_iter().filter(|(t, _)| *t == b.key).map(|(_, owner)| owner).collect();
                readers.dedup();
                tr_fmt!("The replacement table {} is used by the format of {}: after this change no standard of the project would have it", b.key, shortened(&readers.iter().map(String::as_str).collect::<Vec<_>>()))
            }
            _ => tr_fmt!("The labeling scheme {} is chosen for the export of the markers: after this change no standard of the project would have it", b.key),
        });
    }
    let mut changed: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    // The form of a report counts while no scheme takes its place, before and after.
    let same_use = |b: &Drawn, a: &Drawn| a.kind != "report_form" || a.key == b.key;
    for (page, b, a) in pairs().filter(|(_, b, a)| b.item != a.item && same_use(b, a)) {
        changed.entry((a.kind, &a.key, &b.standard, &a.standard)).or_default().push(page);
    }
    let list = changed.into_iter().map(|((kind, key, from, to), users)| {
        let (pages, blocks): (Vec<usize>, Vec<usize>) = users.into_iter().partition(|i| *i < prj.pages.len());
        let blocks: Vec<&str> = blocks.into_iter().map(user).collect();
        let names: Vec<&str> = pages.iter().map(|&i| prj.pages[i].name.as_str()).collect();
        let released = Refusal::of(prj, pages.iter().map(|&i| prj.pages[i].id)).names;
        json!({ "kind": kind, "key": key, "from": from, "to": to, "pages": names, "released": released, "report_blocks": blocks })
    });
    let whole = whole.iter().filter(|(b, a)| b.item != a.item).map(|(b, a)| json!({ "kind": b.kind, "key": b.key, "from": b.standard, "to": a.standard, "pages": [], "released": [], "report_blocks": [] }));
    Ok(Value::Array(list.chain(whole).collect()))
}

/// What a sync of a standard's items does to the pages, the report blocks and the project ([`changes`]), from the project
/// before and after it; refused when an item they use is gone.
pub fn sync_changes(before: &Project, after: &Project) -> Result<Value, String> {
    changes(after, &Before::of(before))
}

/// The items the project uses that it finds in another standard after a change (`library_sync::ask_for_used`).
pub fn moved(before: &Project, after: &Project) -> Vec<Moved> {
    let (was, is) = (Before::of(before), drawn(after));
    let user = |i: usize| after.pages.get(i).map_or_else(|| after.report_blocks[i - after.pages.len()].name.clone(), |p| p.name.clone());
    let mut out = BTreeMap::<_, Vec<String>>::new();
    for (i, (was, is)) in was.users.iter().zip(&is).enumerate() {
        for (b, a) in was.iter().zip(is).filter(|(b, a)| b.key == a.key && b.standard != a.standard) {
            out.entry((a.kind, a.key.as_str(), &b.standard, &a.standard)).or_default().push(user(i));
        }
    }
    let mut out: Vec<Moved> = out.into_iter().map(|((kind, key, from, to), used_by)| Moved { kind: kind.into(), key: key.into(), from: from.clone(), to: to.clone(), used_by }).collect();
    // What the project as a whole uses, the plot style table (one for every page) included.
    let found = |prj: &Project, kind: &str, key: &str| prj.resolve(kind, key).map(|r| r.standard.to_string());
    let whole = was.project.iter().map(|b| (b.kind, b.key.as_str())).chain([("plot_style_table", ONE)]);
    for (kind, key) in whole {
        let (from, to) = (found(before, kind, key), found(after, kind, key));
        if from != to {
            out.push(Moved { kind: kind.into(), key: key.into(), from, to, used_by: Vec::new() });
        }
    }
    out
}

/// `answer` with what the change of the standards does to the project ([`changes`]).
fn with_changes(prj: &Project, before: &Before, mut answer: Value) -> Result<Value, String> {
    answer["changed"] = changes(prj, before)?;
    Ok(answer)
}

fn set_order(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let order = order_of(a.req("order"))?;
    let before = Before::of(prj);
    match a.str("kind").filter(|k| !k.trim().is_empty()) {
        Some(_) => {
            let kind = kind_of(a, "kind")?;
            let kinds = &mut prj.standards.kinds;
            match order {
                Some(order) => kinds.insert(kind.to_string(), order),
                None => kinds.remove(kind),
            };
        }
        None => prj.standards.order = order.unwrap_or_default(),
    }
    with_changes(prj, &before, show(prj))
}

/// The standard the parameter `standard` names, General when it names none: one of the project's lists or one that holds
/// items. The master of any other could bring nothing the project finds.
pub fn standard_with_master(prj: &Project, a: &Args) -> Result<String, String> {
    let standard = match a.str("standard").map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => standard_of(name)?,
        None => return Ok(GENERAL.to_string()),
    };
    if standard == GENERAL || prj.standards.named().contains(&standard.as_str()) {
        return Ok(standard);
    }
    Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The project has no standard {}: put it into the list first (set_standards)", standard)))
}

fn set_master(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let folder = a.req("folder").trim();
    if folder.is_empty() {
        // Also of a standard the project no longer has.
        let standard = a.str("standard").filter(|s| !s.trim().is_empty()).map_or_else(|| Ok(GENERAL.to_string()), standard_of)?;
        prj.standards.followed.remove(&standard);
        prj.standards.masters.remove(&standard);
    } else {
        let standard = standard_with_master(prj, a)?;
        prj.standards.masters.insert(standard, folder.to_string());
    }
    Ok(show(prj))
}

fn set_follow(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let standard = standard_with_master(prj, a)?;
    match a.req("mode").trim() {
        "offer" => {
            prj.standards.followed.remove(&standard);
        }
        "apply" if standard != GENERAL && prj.standards.master(&standard).is_none() => return Err(tr_fmt!("The standard {} has no master library to follow: set it first (set_library_master)", standard)),
        "apply" if prj.standards.master(GENERAL).is_none() && standard == GENERAL => return Err(tr("The project has no master library to follow: set it first (set_library_master)").to_string()),
        "apply" => {
            prj.standards.followed.insert(standard);
        }
        other => return Err(tr_fmt!("Unknown mode {}: offer or apply", other)),
    }
    Ok(show(prj))
}

/// Takes the pin of the item `key` of `kind` back.
fn unpin(prj: &mut Project, kind: &str, key: &str) {
    if let Some(pins) = prj.standards.pins.get_mut(kind) {
        pins.remove(key);
        if pins.is_empty() {
            prj.standards.pins.remove(kind);
        }
    }
}

fn pin(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = kind_of(a, "kind")?;
    let key = a.req("key").trim().to_string();
    let standard = a.req("standard");
    let before = Before::of(prj);
    if standard.trim().is_empty() {
        if prj.standards.pins.get(kind).is_none_or(|p| !p.contains_key(&key)) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No {} {} is pinned", kind, key)));
        }
        unpin(prj, kind, &key);
        return with_changes(prj, &before, show(prj));
    }
    let standard = standard_of(standard)?;
    let list = prj.standards.list(kind);
    if !list.contains(&standard.as_str()) {
        return Err(tr_fmt!("The standard {} is not in the list of {}: {}", standard, kind, list.join(", ")));
    }
    if !has(prj, kind, &key, &standard) {
        return Err(tr_fmt!("The standard {} has no {} {}", standard, kind, key));
    }
    prj.standards.pins.entry(kind.to_string()).or_default().insert(key, standard);
    with_changes(prj, &before, show(prj))
}

fn other_standard(a: &Args) -> Result<String, String> {
    let standard = standard_of(a.req("standard"))?;
    if standard == GENERAL {
        return Err(tr_fmt!("The items of General are the project's own: edit them where they are"));
    }
    Ok(standard)
}

fn copy(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = held_kind_of(a, "kind")?;
    let key = a.req("key").trim();
    let standard = other_standard(a)?;
    // Only into a standard of the kind's list: one no list names would hold it unused.
    let list = prj.standards.list(kind);
    if !list.contains(&standard.as_str()) {
        return Err(tr_fmt!("The standard {} is not in the list of {}: {}", standard, kind, list.join(", ")));
    }
    let from = match a.str("from").filter(|f| !f.trim().is_empty()) {
        Some(from) => standard_of(from)?,
        None => prj.resolve(kind, key).map(|r| r.standard.to_string()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No standard of the project has {} {}", kind, key)))?,
    };
    let item = prj.shelf(&from).map(|s| s.item(kind, key)).transpose()?.flatten().ok_or_else(|| tr_fmt!("The standard {} has no {} {}", from, kind, key))?;
    let before = Before::of(prj);
    prj.standards.libraries.entry(standard).or_default().put(kind, key, Some(item))?;
    with_changes(prj, &before, resolve_of(prj, kind, key)?)
}

fn remove(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = held_kind_of(a, "kind")?;
    let key = a.req("key").trim();
    let standard = other_standard(a)?;
    let before = Before::of(prj);
    let lib = prj.standards.libraries.get_mut(&standard).filter(|l| l.shelf().has(kind, key)).ok_or_else(|| tr_fmt!("The standard {} has no {} {}", standard, kind, key))?;
    lib.put(kind, key, None)?;
    if lib.is_empty() {
        prj.standards.libraries.remove(&standard);
    }
    if prj.standards.pins.get(kind).and_then(|p| p.get(key)) == Some(&standard) {
        unpin(prj, kind, key);
    }
    with_changes(prj, &before, resolve_of(prj, kind, key)?)
}

fn resolve(prj: &Project, a: &Args) -> Result<Value, String> {
    resolve_of(prj, kind_of(a, "kind")?, a.req("key").trim())
}

fn resolve_of(prj: &Project, kind: &str, key: &str) -> Result<Value, String> {
    let at = if SHIPPED.contains(&kind) { prj.symbol_standard(key) } else { prj.resolve(kind, key) };
    let list = prj.standards.list(kind);
    let have: Vec<&str> = match SHIPPED.contains(&kind) {
        true => openecraft_core::symbols::standards_of(key),
        false => list.iter().copied().filter(|s| has(prj, kind, key, s)).collect(),
    };
    Ok(json!({
        "kind": kind,
        "key": key,
        "standard": at.as_ref().map(|r| r.standard),
        "pinned": at.as_ref().is_some_and(|r| r.pinned),
        "list": list,
        "in": have,
    }))
}

#[cfg(test)]
mod tests;
