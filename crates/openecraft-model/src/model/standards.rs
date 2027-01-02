//! The standards of a project (roadmap 3.6, ADR 0006): an ordered list, first match wins
//! down to General. The project's own fields (`forms.frames`, `forms.title_blocks`, `forms.reports`,
//! `forms.schemes`, `forms.report_defs`, `layout.macros`, `page_templates`, `plot_table`, `property_db.replacements`,
//! `marking.schemes`, `integration.import_schemes`, `integration.export_profiles`, `numbering_schemes`, `comparison_schemes`, `scheme_bundles.bundles`,
//! `component_classes`, `macro_update_schemes`, `member_numberings`, `designation_schemes`, `parts_import_schemes`) are the items of General;
//! [`Standards::libraries`] holds
//! those of the other standards. Every lookup of an item of a kind a standard can hold
//! ([`HELD`]) walks the list ([`Project::resolve_with`]): the kind's own list if it has one,
//! else the project's, always ending at General. An item can be pinned to a standard of
//! that list: its key then resolves from that standard while it has the item, whatever
//! stands in front of it.
//!
//! Only the kinds of [`HELD`] can be held by a standard yet: each is read through the
//! standards on every path (lists, lookups, checks), and an edit of General's item refuses
//! one a standard shadows ([`Project::refuse_shadowed`]). The symbols of a standard are
//! those the project holds for it, then the ones shipped with the program (`iec`, `nfpa`, `ch`, roadmap 3.32;
//! [`Project::symbol_standard`]). Of the other library kinds
//! ([`KINDS`]) those of [`GENERAL_ONLY`] stay General's alone; the rest is not read through the list yet.

use super::forms::{Form, ReportDef, ReportForm, ReportScheme};
use super::frame::PlotFrame;
use super::graphics::PlotTable;
use super::integration::{ExportProfile, ImportScheme};
use super::comparison::ComparisonScheme;
use super::macro_box::MacroUpdateScheme;
use super::designation_schemes::DesignationScheme;
use super::member_numbering::MemberNumbering;
use super::parts_import_scheme::PartsImportScheme;
use super::numbering_schemes::ItemScheme;
use super::macros::Macro;
use super::marking;
use super::properties::ReplacementTable;
use super::page_templates::PageTemplate;
use super::checks::CheckScheme;
use super::panel::PanelMacro;
use super::props::Scheme as PropertyScheme;
use super::revision_index::IndexScheme;
use super::symlib::{SymbolList, UserSymbol};
use super::revision_style::RevisionStyle;
use super::workflow_bundle::WorkflowBundle;
use super::extra::Extra;
use super::{Page, Project, ReportId, SymbolInst};
use crate::symlib::SymbolStandards;
use openecraft_parts::Shared;
use openecraft_i18n::tr_fmt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The standard that holds what is the same everywhere; it ends every list.
pub const GENERAL: &str = "general";
/// The key of a kind that is one item (the plot style table).
pub const ONE: &str = "project";

/// The kinds of library items, as `Project::library_keys` and the library files name them.
pub const KINDS: [&str; 35] = [
    "part",
    "symbol",
    "title_block",
    "plot_frame",
    "macro",
    "report_scheme",
    "property_scheme",
    "function_definition",
    "property",
    "table",
    "page_template",
    "layer",
    "report_form",
    "rule_set",
    "plot_style_table",
    "dictionary",
    "labeling_scheme",
    "page_type",
    "report_definition",
    "check_scheme",
    "view_definition",
    "revision_style",
    "import_scheme",
    "export_profile",
    "revision_index_scheme",
    "segment_definition",
    "script",
    "numbering_scheme",
    "comparison_scheme",
    "component_class",
    "workflow_bundle",
    "macro_update_scheme",
    "member_numbering",
    "designation_scheme",
    "parts_import_scheme",
];

/// The kinds that stay General's alone (plan 3.6, "Which kinds belong to a standard"): the plant and
/// its data, what a person set in this project, and logic; a list of standards must not change them.
pub const GENERAL_ONLY: [&str; 10] =
    ["part", "function_definition", "property", "rule_set", "dictionary", "page_type", "layer", "view_definition", "segment_definition", "script"];

/// The standards of a project and the items of those other than General.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Standards {
    /// The standards in front of General, first match wins (`["acme", "nfpa"]`); empty: General alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// Kinds with a list of their own (the client's plot frames before IEC), by kind; an
    /// empty list: General alone.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, Vec<String>>,
    /// Items pinned to a standard of their kind's list, by kind and key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pins: BTreeMap<String, BTreeMap<String, String>>,
    /// Library items a library sync keeps at the project's revision (roadmap 3.8), by kind:
    /// their library IDs. Any library kind, not only [`HELD`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub revision_pins: BTreeMap<String, BTreeSet<String>>,
    /// The items of the standards other than General, by standard.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub libraries: BTreeMap<String, Library>,
    /// The hidden IDs of the items of [`Standards::libraries`] by standard, kind and key, as
    /// `Project::library_ids` holds General's: an item without one has the ID derived from its standard, kind and
    /// key (`Project::derived_standard_library_id`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub ids: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>,
    /// The master library of a standard, by standard: a folder of the company of the same
    /// layout whose newer items the editor offers to take (roadmap 3.5); General's only for now.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub masters: BTreeMap<String, String>,
    /// The standards whose master library the project follows (roadmap 3.8): the items newer in
    /// the master are taken without asking; the others' are offered.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub followed: BTreeSet<String>,
    /// Fields this version does not know, kept as they are.
    #[serde(flatten, skip_serializing_if = "Extra::is_empty")]
    pub extra: Extra,
}

/// Names Windows gives to devices, which no folder can have (also with an extension).
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

impl Standards {
    pub fn is_default(&self) -> bool {
        *self == Standards::default()
    }

    /// The folder of the master library of `standard`, if it has one.
    pub fn master(&self, standard: &str) -> Option<&str> {
        self.masters.get(standard).map(|m| m.trim()).filter(|m| !m.is_empty())
    }

    /// Whether the project follows the master library of `standard`: it has one, and its newer
    /// items are taken without asking ([`Standards::followed`]).
    pub fn follows(&self, standard: &str) -> bool {
        self.followed.contains(standard) && self.master(standard).is_some()
    }

    /// Whether a standard other than General can hold items of `kind` ([`HELD`]).
    pub fn holds_kind(kind: &str) -> bool {
        HELD.contains(&kind)
    }

    /// What decides how the project's symbols are drawn, and nothing else: the list and the pins of the symbols and the
    /// symbols of the standards.
    pub fn of_symbols(&self) -> Standards {
        let libraries = self.libraries.iter().filter(|(_, l)| !l.symbol.is_empty()).map(|(s, l)| (s.clone(), Library { symbol: l.symbol.clone(), ..Default::default() }));
        let list: Vec<String> = self.list("symbol").into_iter().filter(|s| *s != GENERAL).map(str::to_string).collect();
        let pins = self.pins.get("symbol").filter(|p| !p.is_empty()).map(|p| ("symbol".to_string(), p.clone()));
        Standards { order: list, pins: pins.into_iter().collect(), libraries: libraries.collect(), ..Default::default() }
    }

    /// The name of a standard as lists and folders hold it: trimmed and in lower case;
    /// `None` for an empty one or one no folder can have on every system: characters other
    /// than ASCII letters, digits, `_`, `-` and `.` (so that no two spellings of one name
    /// make two standards), a dot at either end, the device names of Windows.
    pub fn name(text: &str) -> Option<String> {
        let name = text.trim().to_ascii_lowercase();
        let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
        let stem = name.split('.').next().unwrap_or_default();
        let numbered = |d: &str| stem.strip_prefix(d).is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()));
        let device = DEVICES.contains(&stem) || numbered("com") || numbered("lpt");
        let dots = name.starts_with('.') || name.ends_with('.');
        (!name.is_empty() && !dots && !device && name.chars().all(fits)).then_some(name)
    }

    /// Brings the names of a file or a plugin (`ACME`, ` iec `) to the form the commands use
    /// ([`Standards::name`]): the lists keep each name once and drop names no folder can have,
    /// pins to such a name go, and libraries whose names meet are merged (the items of the first
    /// win). A library under a name no folder can have keeps it: no list names it, so it is not
    /// used, nor is one under `general` (General's items are the project's own fields).
    pub fn normalize_names(&mut self) {
        fn fix(list: &mut Vec<String>) {
            let mut out: Vec<String> = Vec::with_capacity(list.len());
            for name in list.iter().filter_map(|n| Standards::name(n)) {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
            *list = out;
        }
        fix(&mut self.order);
        self.kinds.values_mut().for_each(fix);
        for pins in self.pins.values_mut() {
            pins.retain(|_, standard| Standards::name(standard).map(|name| *standard = name).is_some());
        }
        self.pins.retain(|_, pins| !pins.is_empty());
        if self.libraries.keys().any(|name| Standards::name(name).is_some_and(|n| n != *name)) {
            for (name, library) in std::mem::take(&mut self.libraries) {
                let name = Standards::name(&name).unwrap_or(name);
                match self.libraries.get_mut(&name) {
                    Some(first) => first.absorb(library),
                    None => {
                        self.libraries.insert(name, library);
                    }
                }
            }
        }
        // The IDs go along; where two standards met, the ID of the first item stays.
        if self.ids.keys().any(|name| Standards::name(name).is_some_and(|n| n != *name)) {
            for (name, kinds) in std::mem::take(&mut self.ids) {
                let ids = self.ids.entry(Standards::name(&name).unwrap_or(name)).or_default();
                for (kind, keys) in kinds {
                    let of_kind = ids.entry(kind).or_default();
                    for (key, id) in keys {
                        of_kind.entry(key).or_insert(id);
                    }
                }
            }
        }
    }

    /// Takes everything about `kinds` out: the items, the lists and the pins, and the standards that
    /// hold nothing else. For a reader that must not depend on them (`report_queries::Area::Rest`).
    pub fn forget(&mut self, kinds: &[&str]) {
        for kind in kinds {
            self.kinds.remove(*kind);
            self.pins.remove(*kind);
            self.libraries.values_mut().for_each(|l| l.clear(kind));
            self.ids.values_mut().for_each(|ids| _ = ids.remove(*kind));
        }
        self.libraries.retain(|_, l| !l.is_empty());
        self.ids.retain(|_, ids| !ids.is_empty());
    }

    /// Takes the items of `kind` of `standard` with their IDs as `from` holds them, and nothing else of it.
    pub fn take(&mut self, standard: &str, kind: &str, from: &Standards) {
        let library = self.libraries.entry(standard.to_string()).or_default();
        library.take(kind, from.libraries.get(standard));
        if library.is_empty() {
            self.libraries.remove(standard);
        }
        let ids = self.ids.entry(standard.to_string()).or_default();
        match from.ids.get(standard).and_then(|ids| ids.get(kind)) {
            Some(taken) => _ = ids.insert(kind.to_string(), taken.clone()),
            None => _ = ids.remove(kind),
        }
        if ids.is_empty() {
            self.ids.remove(standard);
        }
    }

    /// The standards other than General the project names, in the order of their precedence, each once: those of its
    /// list, of the lists of single kinds, then those that hold items.
    pub fn named(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for s in self.order.iter().chain(self.kinds.values().flatten()).chain(self.libraries.keys()).map(String::as_str) {
            if s != GENERAL && !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    /// The list a lookup of `kind` walks: the kind's own, else the project's, each standard
    /// once and General last.
    pub fn list(&self, kind: &str) -> Vec<&str> {
        let own = self.kinds.get(kind).unwrap_or(&self.order);
        let mut out: Vec<&str> = Vec::with_capacity(own.len() + 1);
        for s in own.iter().map(String::as_str).filter(|s| *s != GENERAL) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out.push(GENERAL);
        out
    }

    /// The standard the item `key` of `kind` is pinned to, while that standard is in the
    /// kind's list: a pin to one outside it counts for nothing.
    pub fn pin(&self, kind: &str, key: &str) -> Option<&str> {
        let pin = self.pins.get(kind)?.get(key).map(String::as_str)?;
        self.list(kind).contains(&pin).then_some(pin)
    }
}

/// An item of a kind a standard keeps in a list ([`Items`]).
pub trait Item: Clone + Serialize + DeserializeOwned {
    /// The key the item is found by; an empty one is no item's.
    fn key(&self) -> Cow<'_, str>;
}

impl Item for PlotFrame {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for PanelMacro {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for PageTemplate {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for Form {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for ReportScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Owned(if self.name.is_empty() { String::new() } else { scheme_key(self.kind, &self.name) })
    }
}

impl Item for ReportDef {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for ReplacementTable {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for marking::Scheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for PropertyScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for CheckScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for RevisionStyle {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for IndexScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for ImportScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for ExportProfile {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

/// A kind of library item has one numbering scheme in a standard.
impl Item for ItemScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.kind)
    }
}

/// Under a `user:` key, or under the key of a shipped symbol it is drawn in place of.
impl Item for UserSymbol {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.key)
    }
}

impl Item for Shared<Macro> {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for WorkflowBundle {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for MacroUpdateScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for DesignationScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for MemberNumbering {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for PartsImportScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

impl Item for ComparisonScheme {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}

/// The key of the scheme `name` of a report: the reports have names of their own.
pub fn scheme_key(report: ReportId, name: &str) -> String {
    format!("{}/{name}", report.as_str())
}

/// The items of one kind as a standard holds them, whatever holds them: what the table of the
/// kinds ([`HELD`]) needs of a field.
pub trait Items: Sized {
    /// The keys of the items, in their order.
    fn keys(&self) -> Vec<Cow<'_, str>>;

    fn has(&self, key: &str) -> bool {
        self.keys().iter().any(|k| k == key)
    }

    /// Whether there is no item, also none without a key.
    fn none(&self) -> bool;

    /// Takes the items of `other` whose keys these do not have.
    fn absorb(&mut self, other: Self);

    /// The item `key` as JSON.
    fn item(&self, key: &str) -> Result<Option<Value>, String>;

    /// Puts `item` as the item `key`; `None` takes the item out.
    fn put(&mut self, key: &str, item: Option<Value>) -> Result<(), String>;
}

impl<T: Item> Items for Vec<T> {
    fn keys(&self) -> Vec<Cow<'_, str>> {
        self.iter().map(Item::key).filter(|k| !k.is_empty()).collect()
    }

    fn has(&self, key: &str) -> bool {
        !key.is_empty() && self.iter().any(|x| x.key() == key)
    }

    fn none(&self) -> bool {
        self.is_empty()
    }

    fn absorb(&mut self, other: Self) {
        for item in other {
            if !self.iter().any(|x| x.key() == item.key()) {
                self.push(item);
            }
        }
    }

    fn item(&self, key: &str) -> Result<Option<Value>, String> {
        self.iter().find(|x| x.key() == key).map(serde_json::to_value).transpose().map_err(|e| e.to_string())
    }

    fn put(&mut self, key: &str, item: Option<Value>) -> Result<(), String> {
        let at = self.iter().position(|x| x.key() == key);
        let item = item.map(serde_json::from_value::<T>).transpose().map_err(|e| e.to_string())?;
        match (at, item) {
            (Some(i), Some(item)) => self[i] = item,
            (None, Some(item)) => self.push(item),
            (Some(i), None) => {
                self.remove(i);
            }
            (None, None) => {}
        }
        Ok(())
    }
}

/// The symbols, whose list is shared until it is changed ([`SymbolList::same_snapshot`]).
impl Items for SymbolList {
    fn keys(&self) -> Vec<Cow<'_, str>> {
        Items::keys(&**self)
    }

    fn has(&self, key: &str) -> bool {
        Items::has(&**self, key)
    }

    fn none(&self) -> bool {
        self.is_empty()
    }

    fn absorb(&mut self, other: Self) {
        if !other.is_empty() {
            Items::absorb(&mut **self, other.to_vec());
        }
    }

    fn item(&self, key: &str) -> Result<Option<Value>, String> {
        Items::item(&**self, key)
    }

    fn put(&mut self, key: &str, item: Option<Value>) -> Result<(), String> {
        Items::put(&mut **self, key, item)
    }
}

/// A kind that is one item, under the key [`ONE`].
impl Items for Option<PlotTable> {
    fn keys(&self) -> Vec<Cow<'_, str>> {
        self.iter().map(|_| Cow::Borrowed(ONE)).collect()
    }

    fn none(&self) -> bool {
        self.is_none()
    }

    fn absorb(&mut self, other: Self) {
        if self.is_none() {
            *self = other;
        }
    }

    fn item(&self, key: &str) -> Result<Option<Value>, String> {
        self.as_ref().filter(|_| key == ONE).map(serde_json::to_value).transpose().map_err(|e| e.to_string())
    }

    fn put(&mut self, _: &str, item: Option<Value>) -> Result<(), String> {
        *self = item.map(serde_json::from_value).transpose().map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// The form of each report, by the name of the report.
impl Items for BTreeMap<ReportId, ReportForm> {
    fn keys(&self) -> Vec<Cow<'_, str>> {
        BTreeMap::keys(self).map(|r| Cow::Borrowed(r.as_str())).filter(|k| !k.is_empty()).collect()
    }

    fn none(&self) -> bool {
        self.is_empty()
    }

    fn absorb(&mut self, other: Self) {
        for (report, form) in other {
            self.entry(report).or_insert(form);
        }
    }

    fn item(&self, key: &str) -> Result<Option<Value>, String> {
        self.get(&ReportId::new(key)).map(serde_json::to_value).transpose().map_err(|e| e.to_string())
    }

    fn put(&mut self, key: &str, item: Option<Value>) -> Result<(), String> {
        let report = ReportId::new(key);
        match item.map(serde_json::from_value).transpose().map_err(|e| e.to_string())? {
            Some(form) => self.insert(report, form),
            None => self.remove(&report),
        };
        Ok(())
    }
}

/// Makes [`HELD`], [`Library`] and [`Shelf`] from the one table of the kinds a standard can hold: a
/// kind is added there, with a sentence of its own in [`Project::refuse_shadowed`] and, when the
/// check can tell its use, in `check_standards`.
macro_rules! held_kinds {
    ($($kind:tt $field:ident: $items:ty = |$prj:ident| $general:expr;)*) => {
        /// The kinds a standard other than General can hold: every path reads them through the
        /// standards. The other kinds of [`KINDS`] are General's alone for now, or for good
        /// ([`GENERAL_ONLY`]).
        pub const HELD: [&str; [$($kind),*].len()] = [$($kind),*];

        /// The items of one standard other than General, by kind; the files name the fields as
        /// the kinds ([`HELD`]).
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Library {
            $(#[serde(rename = $kind, skip_serializing_if = "Items::none")]
            pub $field: $items,)*
            /// Kinds and fields this version does not know (items of a kind a newer version lets a
            /// standard hold), kept as they are.
            #[serde(flatten, skip_serializing_if = "Extra::is_empty")]
            pub extra: Extra,
        }

        impl Library {
            /// Whether the standard holds no item (nor anything this version does not know).
            pub fn is_empty(&self) -> bool {
                $(Items::none(&self.$field) &&)* self.extra.is_empty()
            }

            /// Takes the items of `other` whose keys this library does not have.
            fn absorb(&mut self, other: Library) {
                $(Items::absorb(&mut self.$field, other.$field);)*
                if self.extra.is_empty() {
                    self.extra = other.extra;
                }
            }

            /// Takes all items of `kind` out.
            fn clear(&mut self, kind: &str) {
                match kind {
                    $($kind => self.$field = Default::default(),)*
                    _ => {}
                }
            }

            /// Takes the items of `kind` as `from` holds them (none: no item).
            fn take(&mut self, kind: &str, from: Option<&Library>) {
                match kind {
                    $($kind => self.$field = from.map(|l| l.$field.clone()).unwrap_or_default(),)*
                    _ => {}
                }
            }

            /// Puts `item` as the item `key` of `kind` into the standard; `None` takes the item out.
            /// A check scheme leaves the ID it holds in General behind: that of a standard's item is in [`Standards::ids`].
            pub fn put(&mut self, kind: &str, key: &str, mut item: Option<Value>) -> Result<(), String> {
                if let ("check_scheme", Some(Value::Object(fields))) = (kind, &mut item) {
                    fields.remove("id");
                }
                match kind {
                    $($kind => Items::put(&mut self.$field, key, item),)*
                    _ => Err(format!("no kind of a standard: {kind}")),
                }
            }

            pub fn shelf(&self) -> Shelf<'_> {
                Shelf { $($field: &self.$field,)* }
            }
        }

        /// The items of one standard, borrowed: General's from the project's fields, the others'
        /// from their [`Library`].
        #[derive(Clone, Copy)]
        pub struct Shelf<'a> {
            $(pub $field: &'a $items,)*
        }

        impl<'a> Shelf<'a> {
            /// The keys of the items by kind ([`HELD`], in that order); an empty key is no item's.
            pub fn keys(&self) -> Vec<(&'static str, Vec<Cow<'a, str>>)> {
                vec![$(($kind, Items::keys(self.$field)),)*]
            }

            /// The keys of the items of `kind`; an empty key is no item's.
            pub fn keys_of(&self, kind: &str) -> Vec<Cow<'a, str>> {
                match kind {
                    $($kind => Items::keys(self.$field),)*
                    _ => Vec::new(),
                }
            }

            /// Whether the standard has the item `key` of `kind`.
            pub fn has(&self, kind: &str, key: &str) -> bool {
                match kind {
                    $($kind => Items::has(self.$field, key),)*
                    _ => false,
                }
            }

            /// Whether the standard has any item of `kind`.
            pub fn holds(&self, kind: &str) -> bool {
                match kind {
                    $($kind => !Items::none(self.$field),)*
                    _ => false,
                }
            }

            /// The item `key` of `kind` as JSON.
            pub fn item(&self, kind: &str, key: &str) -> Result<Option<Value>, String> {
                match kind {
                    $($kind => Items::item(self.$field, key),)*
                    _ => Ok(None),
                }
            }
        }

        impl Project {
            /// The items of General: the project's own fields.
            pub fn general_shelf(&self) -> Shelf<'_> {
                $(let $field = { let $prj = self; $general };)*
                Shelf { $($field,)* }
            }
        }
    };
}

// The kind as the files and commands name it, its field and what holds the items, General's items.
held_kinds! {
    "plot_frame" plot_frame: Vec<PlotFrame> = |p| &p.forms.frames;
    "macro" macros: Vec<PanelMacro> = |p| &p.layout.macros;
    "page_template" page_template: Vec<PageTemplate> = |p| &p.page_templates;
    "plot_style_table" plot_style_table: Option<PlotTable> = |p| &p.plot_table;
    "title_block" title_block: Vec<Form> = |p| &p.forms.title_blocks;
    "report_form" report_form: BTreeMap<ReportId, ReportForm> = |p| &p.forms.reports;
    "report_scheme" report_scheme: Vec<ReportScheme> = |p| &p.forms.schemes;
    "report_definition" report_definition: Vec<ReportDef> = |p| &p.forms.report_defs;
    "table" table: Vec<ReplacementTable> = |p| &p.property_db.replacements;
    "labeling_scheme" labeling_scheme: Vec<marking::Scheme> = |p| &p.marking.schemes;
    "import_scheme" import_scheme: Vec<ImportScheme> = |p| &p.integration.import_schemes;
    "export_profile" export_profile: Vec<ExportProfile> = |p| &p.integration.export_profiles;
    "numbering_scheme" numbering_scheme: Vec<ItemScheme> = |p| &p.numbering_schemes;
    "comparison_scheme" comparison_scheme: Vec<ComparisonScheme> = |p| &p.comparison_schemes;
    "property_scheme" property_scheme: Vec<PropertyScheme> = |p| &p.property_db.schemes;
    "check_scheme" check_scheme: Vec<CheckScheme> = |p| &p.check_settings.schemes;
    "revision_style" revision_style: Vec<RevisionStyle> = |p| &p.revision_marking.styles;
    "revision_index_scheme" revision_index_scheme: Vec<IndexScheme> = |p| &p.revision_marking.index_schemes;
    "symbol" symbol: SymbolList = |p| &p.symbols;
    "component_class" component_class: Vec<Shared<Macro>> = |p| &p.component_classes;
    "workflow_bundle" workflow_bundle: Vec<WorkflowBundle> = |p| &p.scheme_bundles.bundles;
    "macro_update_scheme" macro_update_scheme: Vec<MacroUpdateScheme> = |p| &p.macro_update_schemes;
    "member_numbering" member_numbering: Vec<MemberNumbering> = |p| &p.member_numberings;
    "designation_scheme" designation_scheme: Vec<DesignationScheme> = |p| &p.designation_schemes;
    "parts_import_scheme" parts_import_scheme: Vec<PartsImportScheme> = |p| &p.parts_import_schemes;
}

/// Where a key resolved from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved<'a> {
    pub standard: &'a str,
    /// The item is pinned to its standard.
    pub pinned: bool,
}

/// An item of a standard further down the list ([`Project::lower_standard_items`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lower<'a> {
    pub kind: &'static str,
    pub key: String,
    pub standard: &'a str,
    /// The first standard of the list that has items of the kind.
    pub first: &'a str,
}

impl Project {
    /// The items of every standard the project's files hold: General's and those of all libraries,
    /// also of one no list names.
    pub fn shelves(&self) -> impl Iterator<Item = Shelf<'_>> {
        std::iter::once(self.general_shelf()).chain(self.standards.libraries.values().map(Library::shelf))
    }

    /// Drops the pin of `key` of `kind` to General once General no longer has the item: deleting
    /// General's item ends the choice made for it, and the check sees the standards again.
    pub fn drop_general_pin(&mut self, kind: &str, key: &str) {
        if self.general_shelf().has(kind, key) {
            return;
        }
        let Some(pins) = self.standards.pins.get_mut(kind) else { return };
        if pins.get(key).is_some_and(|s| s == GENERAL) {
            pins.remove(key);
        }
        if pins.is_empty() {
            self.standards.pins.remove(kind);
        }
    }

    /// Moves the pin of General's item `old` of `kind` to its new key.
    pub fn move_pin(&mut self, kind: &str, old: &str, new: &str) {
        if let Some(pins) = self.standards.pins.get_mut(kind) {
            if let Some(standard) = pins.remove(old) {
                pins.insert(new.to_string(), standard);
            }
        }
    }

    /// Whether a standard other than General in the list of `kind` has the item `key`: it is the one found once
    /// General has none.
    pub fn in_other_standard(&self, kind: &str, key: &str) -> bool {
        self.standards.list(kind).into_iter().any(|s| s != GENERAL && self.shelf(s).is_some_and(|shelf| shelf.has(kind, key)))
    }

    /// The items of the standard `standard` (`general`: the project's own fields).
    pub fn shelf(&self, standard: &str) -> Option<Shelf<'_>> {
        if standard == GENERAL {
            return Some(self.general_shelf());
        }
        self.standards.libraries.get(standard).map(Library::shelf)
    }

    /// Whether every key of `kind` resolves from General: no other standard holds an item of it.
    fn general_only(&self, kind: &str) -> bool {
        !Standards::holds_kind(kind) || self.standards.libraries.values().all(|l| !l.shelf().holds(kind))
    }

    /// The standard the item `key` of `kind` ([`HELD`]) resolves from: the one of its list it
    /// is pinned to while that has it, else the first of the kind's list that has it
    /// ([`Standards::list`]). `None` for a key no standard has, and for every kind outside
    /// [`HELD`]: those are General's own fields, which the shelves do not show.
    /// A key of a shipped symbol resolves as it is drawn ([`Project::symbol_standard`]).
    pub fn resolve(&self, kind: &str, key: &str) -> Option<Resolved<'_>> {
        if kind == "symbol" && !key.starts_with(crate::symlib::PREFIX) {
            return self.symbol_standard(key);
        }
        if self.general_only(kind) {
            let pinned = self.standards.pin(kind, key) == Some(GENERAL);
            return self.general_shelf().has(kind, key).then_some(Resolved { standard: GENERAL, pinned });
        }
        let has = |s: &str| self.shelf(s).is_some_and(|shelf| shelf.has(kind, key));
        let list = self.standards.list(kind);
        if let Some(pin) = self.standards.pin(kind, key) {
            if let Some(standard) = list.iter().copied().find(|s| *s == pin && has(s)) {
                return Some(Resolved { standard, pinned: true });
            }
        }
        list.into_iter().find(|s| has(s)).map(|standard| Resolved { standard, pinned: false })
    }

    /// The standard other than General the item `key` of `kind` resolves from: General's
    /// own item of that key, if it has one, is not the one used.
    pub fn shadowed(&self, kind: &str, key: &str) -> Option<&str> {
        self.resolve(kind, key).map(|r| r.standard).filter(|s| *s != GENERAL)
    }

    /// An edit of General's item `key` of `kind` while a standard shadows it
    /// ([`Project::shadowed`]) is refused: it would change nothing the project shows.
    pub fn refuse_shadowed(&self, kind: &str, key: &str) -> Result<(), String> {
        let Some(standard) = self.shadowed(kind, key) else { return Ok(()) };
        Err(match kind {
            "plot_style_table" => tr_fmt!("The plot style table comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", standard),
            "macro" => tr_fmt!("The 3D macro {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "page_template" => tr_fmt!("The page template {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "title_block" => tr_fmt!("The title block {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "report_form" => tr_fmt!("The form of the report {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "report_scheme" => tr_fmt!("The report scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "report_definition" => tr_fmt!("The report definition {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "table" => tr_fmt!("The replacement table {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "labeling_scheme" => tr_fmt!("The labeling scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "import_scheme" => tr_fmt!("The import scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "export_profile" => tr_fmt!("The export profile {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "numbering_scheme" => tr_fmt!("The numbering scheme of the kind {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "comparison_scheme" => tr_fmt!("The comparison scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "workflow_bundle" => tr_fmt!("The workflow bundle {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "property_scheme" => tr_fmt!("The property arrangement {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "check_scheme" => tr_fmt!("The check scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "symbol" => tr_fmt!("The symbol {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "member_numbering" => tr_fmt!("The numbering scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "designation_scheme" => tr_fmt!("The numbering scheme of wires and devices {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "parts_import_scheme" => tr_fmt!("The parts import scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "component_class" => tr_fmt!("The macro {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "macro_update_scheme" => tr_fmt!("The update scheme {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "revision_style" => tr_fmt!("The revision style {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            "revision_index_scheme" => tr_fmt!("The numbering scheme of the revision index {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
            _ => tr_fmt!("The plot frame {} comes from the standard {}: to change the project's own, remove it from the standard or take the standard out of the list", key, standard),
        })
    }

    /// The key of the item of `kind` that has the library ID `id`, in General or in any other standard of the project,
    /// also one no list names: a reference by ID stays as it is when the list changes, and the key it stands for is
    /// resolved ([`Project::resolve_with`]).
    pub fn key_of_id(&self, kind: &str, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        // A check scheme of General holds its ID itself.
        if let ("check_scheme", Some(s)) = (kind, self.check_settings.schemes.iter().find(|s| s.id == id && !s.name.is_empty())) {
            return Some(s.name.clone());
        }
        let others = self.standards.libraries.iter().filter(|(name, _)| *name != GENERAL).map(|(name, l)| (name.as_str(), l.shelf()));
        std::iter::once((GENERAL, self.general_shelf()))
            .chain(others)
            .filter(|(standard, _)| *standard != GENERAL || kind != "check_scheme")
            .find_map(|(standard, shelf)| shelf.keys_of(kind).into_iter().find(|key| self.standard_library_id(standard, kind, key) == id))
            .map(Cow::into_owned)
    }

    /// The library ID a reference to the item `key` of `kind` holds: that of General's item, else of the first standard of
    /// the list that has it, so that the reference outlives a standard taken off the list or a copy taken out of it.
    pub fn id_of_key(&self, kind: &str, key: &str) -> Option<String> {
        if self.general_shelf().has(kind, key) {
            let own = (kind == "check_scheme").then(|| self.check_settings.schemes.iter().find(|s| s.name == key)).flatten();
            return Some(own.map_or_else(|| self.library_id(kind, key), |s| s.id.clone()));
        }
        self.resolve(kind, key).map(|r| self.standard_library_id(r.standard, kind, key))
    }

    /// The item `pick` finds for `key` in the standard the key of `kind` resolves from
    /// ([`Project::resolve`]): the one lookup of every library item.
    pub fn resolve_with<'a, T: ?Sized>(&'a self, kind: &str, key: &str, pick: impl Fn(Shelf<'a>) -> Option<&'a T>) -> Option<&'a T> {
        if self.general_only(kind) {
            return pick(self.general_shelf());
        }
        let pinned = self.standards.pin(kind, key).and_then(|pin| self.shelf(pin)).and_then(&pick);
        pinned.or_else(|| self.standards.list(kind).into_iter().filter_map(|s| self.shelf(s)).find_map(&pick))
    }

    /// The items of `kind` the project resolves: General's in their order (each as it is
    /// while no other standard wins its key, else replaced, once, by the item the key
    /// resolves to), then the keys only other standards have, in the order of the list and
    /// of their items.
    pub fn resolved_items<'a, T: Item>(&'a self, kind: &str, list: impl Fn(Shelf<'a>) -> &'a [T]) -> Vec<&'a T> {
        let general = list(self.general_shelf());
        if self.general_only(kind) {
            return general.iter().collect();
        }
        // The item of every key the other standards have: the first standard of the list
        // wins, and in a standard its first item; a pin decides before.
        let mut found: HashMap<Cow<'a, str>, &'a T> = HashMap::new();
        let mut order: Vec<Cow<'a, str>> = Vec::new();
        for s in self.standards.list(kind).into_iter().filter(|s| *s != GENERAL) {
            for item in self.shelf(s).map(&list).unwrap_or_default() {
                let k = item.key();
                if !k.is_empty() && !found.contains_key(&k) {
                    found.insert(k.clone(), item);
                    order.push(k);
                }
            }
        }
        for k in &order {
            let Some(pin) = self.standards.pin(kind, k) else { continue };
            match self.shelf(pin).map(&list).unwrap_or_default().iter().find(|x| x.key() == *k) {
                Some(_) if pin == GENERAL => {
                    found.remove(k);
                }
                Some(item) => {
                    found.insert(k.clone(), item);
                }
                None => {}
            }
        }
        let general_keys: BTreeSet<Cow<str>> = general.iter().map(Item::key).collect();
        let mut out: Vec<&'a T> = Vec::with_capacity(general.len() + order.len());
        let mut replaced: BTreeSet<Cow<str>> = BTreeSet::new();
        for item in general {
            let k = item.key();
            match found.get(&k) {
                Some(other) if !k.is_empty() => {
                    if replaced.insert(k) {
                        out.push(other);
                    }
                }
                _ => out.push(item),
            }
        }
        out.extend(order.iter().filter(|k| !general_keys.contains(*k)).filter_map(|k| found.get(k).copied()));
        out
    }

    /// Every key of every kind the project's standards hold, with the standard it resolves
    /// from, by kind ([`HELD`] order) and key.
    pub fn resolved_keys(&self) -> Vec<(&'static str, Vec<(String, Resolved<'_>)>)> {
        HELD.iter()
            .map(|kind| {
                let mut keys: Vec<Cow<str>> = Vec::new();
                for s in self.standards.list(kind) {
                    if let Some(shelf) = self.shelf(s) {
                        let found = shelf.keys().into_iter().find(|(k, _)| k == kind).map(|(_, keys)| keys).unwrap_or_default();
                        keys.extend(found);
                    }
                }
                keys.sort_unstable();
                keys.dedup();
                (*kind, keys.into_iter().filter_map(|k| self.resolve(kind, &k).map(|r| (k.into_owned(), r))).collect())
            })
            .collect()
    }

    /// Of the items `used` (by kind and key: the plot frames and title blocks of the pages, the plot
    /// style table, the tables of the formats, the labeling scheme chosen), those taken from a standard
    /// further down the list of their kind than the first standard that has the kind
    /// (General aside): kind, key, the standard it comes from and that first one. A pinned
    /// item is where it was pinned on purpose and is not listed (a pin to General too, even
    /// with General's shelf empty, as the check sees it), so what General holds decides
    /// nothing: the standards alone give the list.
    pub fn lower_standard_items(&self, used: &BTreeSet<(&'static str, String)>) -> Vec<Lower<'_>> {
        let mut out = self.lower_standard_symbols(used);
        for (kind, keys) in self.resolved_keys() {
            let list = self.standards.list(kind);
            let Some(first) = list.iter().position(|s| *s != GENERAL && self.shelf(s).is_some_and(|shelf| shelf.holds(kind))) else { continue };
            for (key, at) in keys {
                let below = list.iter().position(|s| *s == at.standard).is_some_and(|i| i > first);
                let pinned = at.pinned || self.standards.pin(kind, &key).is_some();
                if below && !pinned && at.standard != GENERAL && used.contains(&(kind, key.clone())) {
                    out.push(Lower { kind, key, standard: at.standard, first: list[first] });
                }
            }
        }
        out
    }

    /// The standard the shipped symbol `key` resolves from: the one of the list for symbols it
    /// is pinned to, else the first of the list that draws it, else the first shipped standard
    /// that draws it (`symbols::STANDARDS`, as without a list); an alias (`ch_term`) from its
    /// own standard, as if pinned. A symbol the project holds for a standard is drawn before the shipped one of that
    /// standard. A user symbol resolves as every item ([`Project::resolve`]); `None` for a key no standard draws.
    pub fn symbol_standard(&self, key: &str) -> Option<Resolved<'_>> {
        let key = crate::symlib::library_key(key);
        if key.starts_with(crate::symlib::PREFIX) {
            return self.resolve("symbol", key);
        }
        let table = self.symbol_table();
        let own = table.standards.as_deref().and_then(|s| s.own_standard(key, false));
        if let Some((standard, pinned)) = own.and_then(|(s, pinned)| self.standards.libraries.get_key_value(s).map(|(s, _)| (s.as_str(), pinned))) {
            return Some(Resolved { standard, pinned });
        }
        crate::symlib::resolve(table.standards.as_deref(), key).map(|(standard, _, pinned)| Resolved { standard, pinned })
    }

    /// The symbols of `used` that resolve from a shipped standard further down the list for
    /// symbols than its first standard that draws symbols, or from one beyond the list (an IEC
    /// symbol in a project of NFPA). Pinned symbols, aliases and General's are not listed.
    fn lower_standard_symbols(&self, used: &BTreeSet<(&'static str, String)>) -> Vec<Lower<'_>> {
        let list = self.standards.list("symbol");
        let holds = |s: &str| crate::symbols::holds(s) || self.shelf(s).is_some_and(|shelf| shelf.holds("symbol"));
        let Some(first) = list.iter().position(|s| *s != GENERAL && holds(s)) else { return Vec::new() };
        let mut out = Vec::new();
        for (_, key) in used.iter().filter(|(kind, _)| *kind == "symbol") {
            let Some(at) = self.symbol_standard(key) else { continue };
            let below = list.iter().position(|s| *s == at.standard).is_none_or(|i| i > first);
            if below && !at.pinned && at.standard != GENERAL {
                out.push(Lower { kind: "symbol", key: key.clone(), standard: at.standard, first: list[first] });
            }
        }
        out
    }

    /// Rewrites the aliases of placed symbols (`gb_coil_km`, `ch_term`, `nfpa_no`) to the keys
    /// they draw (`coil`, `term`, `no`) and puts their standard first in the list for symbols,
    /// when they are of one standard only: what the project shows stays as it was. Refused,
    /// naming the placements, for aliases of several standards and when a symbol would be
    /// drawn otherwise (a plain `term` of a project that also places `ch_term`). The rewritten
    /// placements by alias.
    pub fn adopt_standard_keys(&mut self) -> Result<BTreeMap<String, usize>, String> {
        let mut aliases: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
        for page in &self.pages {
            for s in &page.symbols {
                if let Some((standard, _)) = crate::symbols::alias(s.library_key()) {
                    aliases.entry(standard).or_default().push(placement_name(page, s));
                }
            }
        }
        let standard = match aliases.len() {
            0 => return Ok(BTreeMap::new()),
            1 => *aliases.keys().next().expect("one standard"),
            _ => {
                let sets: Vec<String> = aliases.iter().map(|(s, at)| format!("{s} ({})", shortened(at))).collect();
                return Err(tr_fmt!("The project places old keys of several standards: {}", sets.join("; ")));
            }
        };
        let mut after = self.standards.clone();
        let mut list: Vec<String> = after.list("symbol").into_iter().filter(|s| *s != GENERAL && *s != standard).map(str::to_string).collect();
        let first = self.standards.list("symbol").first().copied() == Some(standard) || (standard == "iec" && SymbolStandards::is_default(&self.standards));
        if !first {
            list.insert(0, standard.to_string());
            after.kinds.insert("symbol".into(), list);
        }
        let table = |s: &Standards| crate::symlib::Symbols { standards: (!SymbolStandards::is_default(s)).then(|| SymbolStandards::of(s).into()), ..Default::default() };
        let (before_list, after_list) = (table(&self.standards), table(&after));
        let drawn = |list: &crate::symlib::Symbols, key: &str| list.get(crate::symlib::library_key(key)).map(|def| (def.prims.clone(), def.pins.iter().map(|p| (p.pos, p.label)).collect::<Vec<_>>()));
        let mut changed: Vec<String> = Vec::new();
        for page in &self.pages {
            for s in page.symbols.iter().filter(|s| !s.sym.starts_with(crate::symlib::PREFIX)) {
                let key = crate::symbols::alias(s.library_key()).map_or(s.sym.as_str(), |(_, key)| key);
                if drawn(&before_list, &s.sym) != drawn(&after_list, key) {
                    changed.push(placement_name(page, s));
                }
            }
        }
        if !changed.is_empty() {
            return Err(tr_fmt!("Taking the keys of the standard {} would change the drawing of {}", standard, shortened(&changed)));
        }
        let mut done: BTreeMap<String, usize> = BTreeMap::new();
        for s in self.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| crate::symbols::alias(s.library_key()).is_some())).flat_map(|p| p.symbols.iter_mut()) {
            if let Some((_, key)) = crate::symbols::alias(s.library_key()) {
                let key = crate::symlib::inputs::placed_as(key, &s.sym);
                *done.entry(std::mem::replace(&mut s.sym, key)).or_default() += 1;
            }
        }
        self.standards = after;
        Ok(done)
    }

    /// The symbols the project holds as its standards draw them: General's and those of the other standards that are
    /// found first, among them those drawn in place of a shipped symbol.
    pub fn own_symbols(&self) -> Vec<&UserSymbol> {
        let drawn = |u: &&UserSymbol| u.key.starts_with(crate::symlib::PREFIX) || crate::symlib::project_symbol(self, &u.key).is_some_and(|x| std::ptr::eq(x, *u));
        let found = self.resolved_items("symbol", |s| &s.symbol[..]);
        if self.general_only("symbol") { found } else { found.into_iter().filter(drawn).collect() }
    }

    /// The plot frame `name` of the project's standards.
    pub fn library_plot_frame(&self, name: &str) -> Option<&PlotFrame> {
        self.resolve_with("plot_frame", name, |s| s.plot_frame.iter().find(|f| f.name == name))
    }

    /// The title block `name` of the project's standards.
    pub fn library_title_block(&self, name: &str) -> Option<&Form> {
        self.resolve_with("title_block", name, |s| s.title_block.iter().find(|f| f.name == name))
    }

    /// The form of the report `report` for the pages and blocks that choose no scheme.
    pub fn library_report_form(&self, report: ReportId) -> Option<&ReportForm> {
        self.resolve_with("report_form", report.as_str(), |s| s.report_form.get(&report))
    }

    /// The scheme `name` of the report `report` of the project's standards.
    pub fn library_report_scheme(&self, report: ReportId, name: &str) -> Option<&ReportScheme> {
        self.resolve_with("report_scheme", &scheme_key(report, name), |s| s.report_scheme.iter().find(|x| x.kind == report && x.name == name))
    }

    /// The report definition `name` of the project's standards.
    pub fn library_report_definition(&self, name: &str) -> Option<&ReportDef> {
        self.resolve_with("report_definition", name, |s| s.report_definition.iter().find(|d| d.name == name))
    }

    /// The global replacement table `name` of the project's standards.
    pub fn library_table(&self, name: &str) -> Option<&ReplacementTable> {
        self.resolve_with("table", name, |s| s.table.iter().find(|t| t.name == name))
    }

    /// The numbering scheme the project's standards have for the items of `kind`; one that says nothing
    /// ([`ItemScheme::applies`]) counts for none.
    pub fn library_numbering_scheme(&self, kind: &str) -> Option<&ItemScheme> {
        self.resolve_with("numbering_scheme", kind, |s| s.numbering_scheme.iter().find(|x| x.kind == kind)).filter(|s| s.applies())
    }

    /// The comparison scheme `name` of the project's standards.
    pub fn library_comparison_scheme(&self, name: &str) -> Option<&ComparisonScheme> {
        self.resolve_with("comparison_scheme", name, |s| s.comparison_scheme.iter().find(|x| x.name == name))
    }

    /// The update scheme `name` of macros of the project's standards.
    pub fn library_macro_update_scheme(&self, name: &str) -> Option<&MacroUpdateScheme> {
        self.resolve_with("macro_update_scheme", name, |s| s.macro_update_scheme.iter().find(|x| x.name == name))
    }

    /// The numbering scheme `name` of wires or devices of the project's standards.
    pub fn library_designation_scheme(&self, name: &str) -> Option<&DesignationScheme> {
        self.resolve_with("designation_scheme", name, |s| s.designation_scheme.iter().find(|x| x.name == name))
    }

    /// The numbering rule `name` of terminals and pins of the project's standards.
    pub fn library_member_numbering(&self, name: &str) -> Option<&MemberNumbering> {
        self.resolve_with("member_numbering", name, |s| s.member_numbering.iter().find(|x| x.name == name))
    }

    /// The import scheme `name` of parts of the project's standards.
    pub fn library_parts_import_scheme(&self, name: &str) -> Option<&PartsImportScheme> {
        self.resolve_with("parts_import_scheme", name, |s| s.parts_import_scheme.iter().find(|x| x.name == name))
    }

    /// The window or page macro `name` of the project's standards. The macro library of the application is not asked:
    /// `crate::macros::find` of `openecraft-design` is the lookup of every insertion by name.
    pub fn library_component_class(&self, name: &str) -> Option<&Macro> {
        self.resolve_with("component_class", name, |s| s.component_class.iter().find(|m| m.name == name)).map(|m| &**m)
    }

    /// The import scheme `name` of the project's standards.
    pub fn library_import_scheme(&self, name: &str) -> Option<&ImportScheme> {
        self.resolve_with("import_scheme", name, |s| s.import_scheme.iter().find(|x| x.name == name))
    }

    /// The export profile `name` of the project's standards.
    pub fn library_export_profile(&self, name: &str) -> Option<&ExportProfile> {
        self.resolve_with("export_profile", name, |s| s.export_profile.iter().find(|p| p.name == name))
    }

    /// The plot style table of the project's standards.
    pub fn library_plot_table(&self) -> Option<&PlotTable> {
        self.resolve_with("plot_style_table", ONE, |s| s.plot_style_table.as_ref())
    }
}

/// A placement as the messages name it: page and tag, else page and key.
fn placement_name(page: &Page, s: &SymbolInst) -> String {
    let what = if s.tag.is_empty() { s.sym.as_str() } else { s.tag.as_str() };
    format!("{} {}", page.name, what)
}

/// At most five names, then `…`.
fn shortened(names: &[String]) -> String {
    if names.len() > 5 {
        format!("{}, …", names[..5].join(", "))
    } else {
        names.join(", ")
    }
}

#[cfg(test)]
mod tests;
