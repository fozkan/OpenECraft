//! The standards of the project (roadmap 3.6): the ordered list that every lookup of a
//! library item walks down to General, the lists of single kinds, pinned items and the
//! items of the standards other than General (`openecraft_core::model::standards`). A
//! standard holds the kinds of `standards::HELD` only; the commands refuse the others. A
//! symbol of a standard is the project's, or shipped with the program; only the first can be copied and removed.

use crate::params::{optional, param, Args, Kind};
use crate::{Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::model::released::Refusal;
use openecraft_core::model::standards::{scheme_key, Library, Standards, GENERAL, GENERAL_ONLY, HELD, KINDS, ONE};
use openecraft_core::store::library_sync::Moved;
use openecraft_core::block_format::tables;
use openecraft_core::{forms, frame, item_numbers, marking, props, symlib};
use openecraft_core::model::{Page, PageKind, Project, ReportId};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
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
            optional("as", Kind::Str, tr_const!("For a symbol: the key of the shipped symbol it is drawn in place of, e.g. coil; both need the same connection points")),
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
        "can_hold": HELD,
        "general_only": { "kinds": GENERAL_ONLY, "reason": tr("Items of these kinds belong to the plant or to this project, whatever the standard: a change of the list must not change parts, connections or data") },
        "items": s.libraries.iter().map(|(name, lib)| (name.clone(), Value::Object(count(lib)))).collect::<serde_json::Map<_, _>>(),
    })
}

/// The kind `name` names: one of [`HELD`].
fn kind_of(a: &Args, name: &str) -> Result<&'static str, String> {
    let kind = a.req(name).trim();
    let listed = || HELD.join(", ");
    if GENERAL_ONLY.contains(&kind) {
        return Err(tr_fmt!("A standard cannot hold {}: items of this kind belong to the plant or to this project, whatever the standard. Only {} can belong to one", kind, listed()));
    }
    if KINDS.contains(&kind) && !Standards::holds_kind(kind) {
        return Err(tr_fmt!("A standard cannot hold {} yet: only {}", kind, listed()));
    }
    HELD.into_iter().find(|k| *k == kind).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown kind of library item: {} (one of {})", kind, listed())))
}

/// Whether the standard `standard` has the item `key` of `kind`, a symbol also as a shipped drawing.
fn has(prj: &Project, kind: &str, key: &str, standard: &str) -> bool {
    prj.shelf(standard).is_some_and(|s| s.has(kind, key)) || (kind == "symbol" && (openecraft_core::symbols::drawing(standard, key).is_some() || openecraft_core::symlib::held(prj, standard, key).is_some()))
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
                // One shipped with the program is no item of the project; losing it leaves the shipped drawing of the key.
                "symbol" => (!key.starts_with(symlib::PREFIX), Ok(standard.as_deref().and_then(|s| prj.shelf(s)).and_then(|s| s.item(kind, &key).ok().flatten()).unwrap_or_default())),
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
    let page = |(i, report): (usize, [Drawn; 3])| [of("plot_frame", frame::page_frame_name(prj, i).to_string()), of("title_block", forms::title_block_name(prj, i))].into_iter().chain(report).collect::<Vec<_>>();
    let mut out: Vec<Vec<Drawn>> = pages.into_iter().enumerate().map(page).chain(blocks).collect();
    // The symbols each page places, in the order of their keys: a change of the standards places none.
    for (p, users) in prj.pages.iter().zip(&mut out) {
        let keys: BTreeSet<&str> = p.symbols.iter().map(|s| s.library_key()).collect();
        users.extend(keys.into_iter().map(|key| of("symbol", key.to_string())));
    }
    out
}

/// What a change of the standards is compared with ([`changes`]).
struct Before {
    /// Of each page, then of each report block ([`drawn`]).
    users: Vec<Vec<Drawn>>,
    /// Of the project as a whole: the global replacement tables its formats name, the labeling scheme chosen and the
    /// numbering schemes of the kinds whose items keep a number.
    project: Vec<Drawn>,
    /// A project of the symbols and the standards alone, for the connection points ([`symlib::refuse_other_points`]).
    symbols: Project,
    /// What the project refers to by library ID ([`chosen`]).
    chosen: Vec<(Chosen, Drawn)>,
}

/// A reference by library ID: to the property arrangement of symbols, to the check scheme, the revision style or the
/// numbering scheme of the revision index chosen.
struct Chosen {
    kind: &'static str,
    /// What the reference holds: the ID, or in an older file the name.
    held: String,
    /// The key it stood for.
    key: String,
    /// The ID of its item, also where the reference holds the name.
    id: Option<String>,
}

impl Chosen {
    /// The key the reference stands for in `prj`: that of the item with its ID, which a rename keeps, else the one it had.
    fn key_in(&self, prj: &Project) -> String {
        self.id.as_deref().and_then(|id| prj.key_of_id(self.kind, id)).unwrap_or_else(|| self.key.clone())
    }

    /// The ID the reference has to hold in `prj` to find its item: that of the item its key is found as when its own is
    /// gone, and the ID in place of the name when a sync renamed the item. None when it can stay.
    fn heir(&self, prj: &Project) -> Option<String> {
        match self.id.as_deref() {
            Some(id) if id == self.held => prj.key_of_id(self.kind, id).is_none().then(|| prj.id_of_key(self.kind, &self.key)).flatten(),
            Some(id) => prj.key_of_id(self.kind, id).filter(|key| *key != self.key).map(|_| id.to_string()),
            None => None,
        }
    }
}

/// The references by library ID of the project, each once: also those of inactive options, and the arrangements that are
/// the default of a symbol variant or a function definition. Built-in arrangements are in no standard and left out.
fn chosen(prj: &Project) -> Vec<Chosen> {
    let whole = prj.whole_project();
    let placed = whole.pages.iter().flat_map(|p| p.symbols.iter()).map(|s| s.scheme.as_str());
    let defaults = prj.property_db.symbol_schemes.values().chain(prj.property_db.functions.iter().map(|d| &d.scheme)).map(String::as_str);
    let arrangements: BTreeSet<&str> = placed.chain(defaults).filter(|r| !r.is_empty()).collect();
    let arrangements = arrangements.into_iter().filter_map(|r| props::scheme(prj, r).filter(|s| !s.builtin).map(|s| ("property_scheme", r, s.name.clone())));
    let (marking, used) = (&prj.revision_marking, &prj.scheme_bundles);
    let single = [("check_scheme", &prj.check_settings.scheme_id), ("revision_style", &marking.style), ("revision_index_scheme", &marking.index_scheme), ("comparison_scheme", &used.comparison), ("import_scheme", &used.import)];
    let single = single.into_iter().filter_map(|(kind, id)| prj.key_of_id(kind, id).map(|key| (kind, id.as_str(), key)));
    arrangements
        .chain(single)
        .map(|(kind, held, key)| {
            let id = if prj.key_of_id(kind, held).is_some() { Some(held.to_string()) } else { prj.id_of_key(kind, &key) };
            Chosen { kind, held: held.to_string(), key, id }
        })
        .collect()
}

impl Before {
    fn of(prj: &Project) -> Before {
        let tables = tables::used_global(prj).into_iter().map(|t| whole(prj, "table", t));
        let labeling = marking::scheme(prj, None).map(|s| whole(prj, "labeling_scheme", s.name));
        let stored = item_numbers::stored(prj);
        let numbered = item_numbers::STORED.iter().filter(|k| stored.iter().any(|i| i.kind == **k)).map(|k| whole(prj, "numbering_scheme", k.to_string()));
        let chosen = chosen(prj).into_iter().map(|c| {
            let item = whole(prj, c.kind, c.key.clone());
            (c, item)
        });
        let symbols = Project { symbols: prj.symbols.clone(), standards: prj.standards.clone(), ..Default::default() };
        Before { symbols, users: drawn(prj), project: tables.chain(labeling).chain(numbered).collect(), chosen: chosen.collect() }
    }

    /// What the project as a whole used, each with the key it uses in `prj`, the project after the change: another one
    /// where the item was renamed and the reference holds its ID.
    fn keys_in(&self, prj: &Project) -> Vec<(&Drawn, String)> {
        let chosen = self.chosen.iter().map(|(c, b)| (b, c.key_in(prj)));
        let mut seen = BTreeSet::new();
        self.project.iter().map(|b| (b, b.key.clone())).chain(chosen).filter(|(b, key)| seen.insert((b.kind, b.key.as_str(), key.clone()))).collect()
    }
}

/// The item `key` of `kind` the project as a whole uses, as it finds it now.
fn whole(prj: &Project, kind: &'static str, key: String) -> Drawn {
    let standard = prj.resolve(kind, &key).map(|r| r.standard.to_string());
    let (missing, item) = match kind {
        "table" => (!tables::exists(prj, &key), serde_json::to_value(prj.library_table(&key))),
        // Without one in the standards the shipped scheme applies.
        "numbering_scheme" => (false, serde_json::to_value(item_numbers::applying(prj, &key))),
        "property_scheme" | "check_scheme" | "revision_style" | "revision_index_scheme" | "comparison_scheme" | "import_scheme" => (standard.is_none(), Ok(standard.as_deref().and_then(|s| prj.shelf(s)).and_then(|s| s.item(kind, &key).ok().flatten()).unwrap_or_default())),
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
    symlib::refuse_other_points(&before.symbols, prj)?;
    let after = drawn(prj);
    let pairs = || before.users.iter().zip(&after).enumerate().flat_map(|(page, (b, a))| b.iter().zip(a).map(move |(b, a)| (page, b, a)));
    let lost = |b: &Drawn, a: &Drawn| a.kind != "report_form" && b.standard.is_some() && a.missing;
    let user = |i: usize| prj.pages.get(i).map_or_else(|| prj.report_blocks[i - prj.pages.len()].name.as_str(), |p| p.name.as_str());
    if let Some((_, _, first)) = pairs().find(|(_, b, a)| lost(b, a)) {
        let pages: Vec<&str> = pairs().filter(|(_, b, a)| lost(b, a) && (a.kind, &a.key) == (first.kind, &first.key)).map(|(i, ..)| user(i)).collect();
        return Err(match first.kind {
            "report_scheme" => tr_fmt!("The report scheme {} is used by {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
            "report_definition" => tr_fmt!("The report definition {} is used by {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
            "symbol" => tr_fmt!("The symbol {} is used by the pages {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
            "title_block" => tr_fmt!("The title block {} is used by the pages {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
            _ => tr_fmt!("The plot frame {} is used by the pages {}: after this change no standard of the project would have it", first.key, shortened(&pages)),
        });
    }
    let whole: Vec<(&Drawn, Drawn)> = before.keys_in(prj).into_iter().map(|(b, key)| (b, whole(prj, b.kind, key))).collect();
    if let Some((b, _)) = whole.iter().find(|(b, a)| lost(b, a)) {
        return Err(match b.kind {
            "table" => {
                let mut readers: Vec<String> = tables::used(prj).into_iter().filter(|(t, _)| *t == b.key).map(|(_, owner)| owner).collect();
                readers.dedup();
                tr_fmt!("The replacement table {} is used by the format of {}: after this change no standard of the project would have it", b.key, shortened(&readers.iter().map(String::as_str).collect::<Vec<_>>()))
            }
            "property_scheme" => tr_fmt!("The property arrangement {} is used by symbols of the project: after this change no standard of the project would have it", b.key),
            "check_scheme" => tr_fmt!("The check scheme {} is the one the project uses: after this change no standard of the project would have it", b.key),
            "revision_style" => tr_fmt!("The revision style {} is the one the project uses: after this change no standard of the project would have it", b.key),
            "revision_index_scheme" => tr_fmt!("The numbering scheme of the revision index {} is the one the project uses: after this change no standard of the project would have it", b.key),
            "comparison_scheme" => tr_fmt!("The comparison scheme {} is the one the project uses: after this change no standard of the project would have it", b.key),
            "import_scheme" => tr_fmt!("The import scheme {} is the one the project uses: after this change no standard of the project would have it", b.key),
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
    // The pages with symbols of an arrangement: the released ones keep the texts they have.
    let placing = |key: &str| -> Vec<&Page> {
        let held: BTreeSet<&str> = before.chosen.iter().filter(|(c, _)| c.kind == "property_scheme" && c.key_in(prj) == key).map(|(c, _)| c.held.as_str()).collect();
        prj.pages.iter().filter(|p| p.symbols.iter().any(|s| held.contains(s.scheme.as_str()))).collect()
    };
    let whole = whole.iter().filter(|(b, a)| b.item != a.item).map(|(b, a)| {
        let pages = if b.kind == "property_scheme" { placing(&a.key) } else { Vec::new() };
        let names: Vec<&str> = pages.iter().map(|p| p.name.as_str()).collect();
        let released = Refusal::of(prj, pages.iter().map(|p| p.id)).names;
        json!({ "kind": b.kind, "key": a.key, "from": b.standard, "to": a.standard, "pages": names, "released": released, "report_blocks": [] })
    });
    Ok(Value::Array(list.chain(whole).collect()))
}

/// What a sync of a standard's items does to the pages, the report blocks and the project ([`changes`]), from the project
/// before and after it; refused when an item they use is gone. References by library ID follow ([`follow`]).
/// The symbols of a changed arrangement are placed again in `after` ([`place_again`]).
pub fn sync_changes(before: &Project, after: &mut Project) -> Result<Value, String> {
    let before = Before::of(before);
    let changed = changes(after, &before)?;
    follow(after, &before)?;
    place_again(after, &before);
    Ok(changed)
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
    let whole = was.keys_in(after).into_iter().map(|(b, now)| (b.kind, b.key.as_str(), now)).chain([("plot_style_table", ONE, ONE.to_string())]);
    for (kind, key, now) in whole {
        let (from, to) = (found(before, kind, key), found(after, kind, &now));
        if from != to {
            out.push(Moved { kind: kind.into(), key: key.into(), from, to, used_by: Vec::new() });
        }
    }
    out
}

/// The references by library ID whose item the change took away get the ID of the item their key is found as now, and those
/// that hold the name of an item a sync renamed its ID, so that none is left without an item; [`changes`] refused those with none. A released page would change with its symbols: refused.
fn follow(prj: &mut Project, before: &Before) -> Result<(), String> {
    let heirs: BTreeMap<(&str, &str), String> = before.chosen.iter().filter_map(|(c, _)| Some(((c.kind, c.held.as_str()), c.heir(prj)?))).collect();
    let heir = |kind: &str, held: &str| heirs.get(&(kind, held)).cloned();
    if heirs.is_empty() {
        return Ok(());
    }
    if heirs.keys().any(|(kind, _)| *kind == "property_scheme") {
        // Of the whole project: a released page an option switched off is one too.
        let whole = prj.whole_project().into_owned();
        let pages: Vec<u64> = whole.pages.iter().filter(|p| p.locked && p.symbols.iter().any(|s| heir("property_scheme", &s.scheme).is_some())).map(|p| p.id).collect();
        let refusal = Refusal::of(&whole, pages);
        if !refusal.is_empty() {
            return Err(refusal.refuse());
        }
        let to_heir = |r: &mut String| {
            if let Some(id) = heir("property_scheme", r) {
                *r = id;
            }
        };
        prj.each_symbol_mut(&mut |s| to_heir(&mut s.scheme));
        prj.property_db.symbol_schemes.values_mut().for_each(to_heir);
        prj.property_db.functions.iter_mut().for_each(|d| to_heir(&mut d.scheme));
    }
    let (marking, used) = (&mut prj.revision_marking, &mut prj.scheme_bundles);
    for (kind, r) in [("check_scheme", &mut prj.check_settings.scheme_id), ("revision_style", &mut marking.style), ("revision_index_scheme", &mut marking.index_scheme), ("comparison_scheme", &mut used.comparison), ("import_scheme", &mut used.import)] {
        if let Some(id) = heir(kind, r) {
            *r = id;
        }
    }
    Ok(())
}

/// `answer` with what the change of the standards does to the project ([`changes`]), its references by library ID moved
/// where their item is gone ([`follow`]) and its symbols placed again ([`place_again`]). `symbol_differences` names the
/// symbols drawn in place of a shipped one that differ from it in more than the drawing, if there are any.
fn with_changes(prj: &mut Project, before: &Before, mut answer: Value) -> Result<Value, String> {
    answer["changed"] = changes(prj, before)?;
    follow(prj, before)?;
    place_again(prj, before);
    let differing: Vec<Value> = symlib::other_than_shipped(prj)
        .into_iter()
        .map(|d| {
            let differs = [("points", d.points), ("function", d.function), ("connections", d.connections)];
            json!({ "key": d.key, "standard": d.standard, "differs": differs.iter().filter(|(_, is)| *is).map(|(name, _)| *name).collect::<Vec<_>>() })
        })
        .collect();
    if !differing.is_empty() {
        answer["symbol_differences"] = json!(differing);
    }
    Ok(answer)
}

/// The symbols placed by an arrangement that is another one now are placed by it again, on the pages that can change, as
/// an edit of the arrangement does.
fn place_again(prj: &mut Project, before: &Before) {
    let placed = before.keys_in(prj).into_iter().filter(|(b, key)| b.kind == "property_scheme" && whole(prj, b.kind, key.clone()).item != b.item);
    let placed: BTreeSet<String> = placed.map(|(_, key)| key).collect();
    for name in placed {
        props::reapply(prj, &name);
    }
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
    let answer = show(prj);
    with_changes(prj, &before, answer)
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
        let answer = show(prj);
        return with_changes(prj, &before, answer);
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
    let answer = show(prj);
    with_changes(prj, &before, answer)
}

fn other_standard(a: &Args) -> Result<String, String> {
    let standard = standard_of(a.req("standard"))?;
    if standard == GENERAL {
        return Err(tr_fmt!("The items of General are the project's own: edit them where they are"));
    }
    Ok(standard)
}

fn copy(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = kind_of(a, "kind")?;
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
    // A symbol found by its item number goes along under its own key.
    let own = openecraft_core::symlib::held(prj, &from, key).filter(|_| kind == "symbol").map(|u| u.key.clone());
    let key = own.as_deref().unwrap_or(key);
    let mut item = prj.shelf(&from).map(|s| s.item(kind, key)).transpose()?.flatten().ok_or_else(|| match has(prj, kind, key, &from) {
        true => tr_fmt!("The symbol {} of the standard {} is shipped with the program: copy it into the project (copy_symbol_to_project), change the copy and copy that into the standard with as = {}", key, from, key),
        false => tr_fmt!("The standard {} has no {} {}", from, kind, key),
    })?;
    // A symbol of the project takes the place of the shipped symbol `as`.
    let key = match a.str("as").map(str::trim).filter(|to| !to.is_empty() && *to != key) {
        None => key,
        Some(to) if kind == "symbol" && !openecraft_core::symbols::standards_of(to).is_empty() => {
            item["key"] = json!(to);
            to
        }
        Some(to) => return Err(tr_fmt!("Only a symbol can be copied under another key, that of a shipped symbol: {}", to)),
    };
    let before = Before::of(prj);
    prj.standards.libraries.entry(standard).or_default().put(kind, key, Some(item))?;
    let answer = resolve_of(prj, kind, key)?;
    with_changes(prj, &before, answer)
}

fn remove(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = kind_of(a, "kind")?;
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
    let mut answer = resolve_of(prj, kind, key)?;
    if kind == "symbol" {
        answer["parts"] = json!(openecraft_core::parts::symbol_users(prj, key));
    }
    with_changes(prj, &before, answer)
}

fn resolve(prj: &Project, a: &Args) -> Result<Value, String> {
    resolve_of(prj, kind_of(a, "kind")?, a.req("key").trim())
}

fn resolve_of(prj: &Project, kind: &str, key: &str) -> Result<Value, String> {
    let at = prj.resolve(kind, key);
    let list = prj.standards.list(kind);
    // A shipped symbol is also in the shipped standards that no list names.
    let shipped = if kind == "symbol" { openecraft_core::symbols::standards_of(key) } else { Vec::new() };
    let mut have: Vec<&str> = list.iter().copied().filter(|s| has(prj, kind, key, s)).collect();
    have.extend(shipped.into_iter().filter(|s| !list.contains(s)));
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
