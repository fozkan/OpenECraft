//! The library items of a project that nothing in it refers to (roadmap 3.23): listed ([`plan`])
//! and removed in one go ([`remove`]).
//!
//! The fields that name an item are spread over the whole model, scripts and formats name items in
//! their text, and a reference missed here would delete an item in use. So any text of the project
//! that mentions the key or an ID of an item counts as a reference to it, as
//! [`crate::parts::unused_and_shown`] does for parts: from the texts outside the definitions of the
//! items the mentions are followed to the items in use, and from their definitions to further ones.
//! An item that is mentioned by chance stays; one that is used is never listed.

use crate::model::page_graphics::drawings_read;
use crate::model::standards::{scheme_key, HELD};
use crate::model::{page_types, Project};
use crate::{forms, frame, functions, marking, preplanning, properties};
use openecraft_i18n::tr;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub mod property_uses;

/// The kinds whose use the project records: a page, an object, a format or a setting names the item.
pub const JUDGED: [&str; 15] = [
    "symbol",
    "title_block",
    "plot_frame",
    "report_scheme",
    "function_definition",
    "property",
    "table",
    "layer",
    "rule_set",
    "labeling_scheme",
    "page_type",
    "check_scheme",
    "revision_style",
    "revision_index_scheme",
    "segment_definition",
];

/// The kinds a person starts by hand, which leaves no trace of the item in the project: one nothing
/// mentions may be in use all the same. It stays and is named.
pub const BY_HAND: [&str; 15] =
    ["macro", "component_class", "page_template", "report_form", "report_definition", "view_definition", "import_scheme", "export_profile", "script", "comparison_scheme", "workflow_bundle", "macro_update_scheme", "member_numbering", "designation_scheme", "parts_import_scheme"];

/// The kinds this module leaves alone: [`crate::maintenance::compress`] judges the parts, the property
/// arrangements and the dictionary; the plot style table is in effect for every page, a numbering scheme for
/// every item of the kind it numbers.
pub const ELSEWHERE: [&str; 5] = ["part", "property_scheme", "dictionary", "plot_style_table", "numbering_scheme"];

/// Why an item nothing refers to stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    /// Its kind is used by hand ([`BY_HAND`]).
    ByHand,
    /// It takes the place of a built-in item, also where nothing names it.
    ReplacesBuiltin,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Reason::ByHand => "used_by_hand",
            Reason::ReplacesBuiltin => "replaces_built_in",
        }
    }
}

/// Items by kind, their keys in the order of the project.
pub type Items = BTreeMap<&'static str, Vec<String>>;

/// The items nothing refers to: those [`remove`] takes out, those only a revision or the project kept
/// with one refers to, and those that cannot be judged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub remove: Items,
    pub kept: Items,
    pub unjudged: BTreeMap<(&'static str, Reason), Vec<String>>,
}

impl Plan {
    /// How many items [`remove`] takes out.
    pub fn count(&self) -> usize {
        self.remove.values().map(Vec::len).sum()
    }
}

/// The name of the kind for a list of its items.
pub fn title(kind: &str) -> &'static str {
    match kind {
        "symbol" => tr("Symbols"),
        "title_block" => tr("Title blocks"),
        "plot_frame" => tr("Plot frames"),
        "report_scheme" => tr("Report schemes"),
        "function_definition" => tr("Function definitions"),
        "property" => tr("Properties"),
        "table" => tr("Replacement tables"),
        "layer" => tr("Layers"),
        "rule_set" => tr("Rule sets"),
        "labeling_scheme" => tr("Labeling schemes"),
        "page_type" => tr("Page types"),
        "check_scheme" => tr("Check schemes"),
        "revision_style" => tr("Revision styles"),
        "revision_index_scheme" => tr("Numbering schemes of the revision index"),
        "macro" => tr("3D macros"),
        "component_class" => tr("Macros"),
        "page_template" => tr("Page templates"),
        "report_form" => tr("Report forms"),
        "report_definition" => tr("Report definitions"),
        "view_definition" => tr("View definitions"),
        "segment_definition" => tr("Segment definitions"),
        "import_scheme" => tr("Import schemes"),
        "export_profile" => tr("Export profiles"),
        "script" => tr("Stored scripts"),
        "comparison_scheme" => tr("Comparison schemes"),
        "workflow_bundle" => tr("Workflow bundles"),
        "macro_update_scheme" => tr("Update schemes of macros"),
        "member_numbering" => tr("Numbering schemes of terminals and pins"),
        "designation_scheme" => tr("Numbering schemes of wires and devices"),
        "parts_import_scheme" => tr("Import schemes of parts"),
        _ => tr("Library items"),
    }
}

/// An item of General, the project's own; those of the other standards are the company's and stay.
struct Item {
    kind: &'static str,
    key: String,
    /// The texts a reference may name it by, in lower case.
    names: Vec<String>,
    /// It replaces the built-in item of its key.
    builtin: bool,
    /// It is in effect by a mark of its own (an active rule set).
    active: bool,
    definition: Value,
}

struct List<'a> {
    prj: &'a Project,
    items: Vec<Item>,
}

impl List<'_> {
    /// Adds the item `key`, which a reference may also name by a text of `more`. An item without a key is
    /// none that can be named: it stays.
    fn add(&mut self, kind: &'static str, key: &str, more: &[&str], builtin: bool, item: &impl Serialize) -> Result<(), String> {
        if key.is_empty() {
            return Ok(());
        }
        let id = self.prj.library_id(kind, key);
        let names = [key, id.as_str()].into_iter().chain(more.iter().copied()).map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()).collect();
        let definition = serde_json::to_value(item).map_err(|e| e.to_string())?;
        self.items.push(Item { kind, key: key.into(), names, builtin, active: false, definition });
        Ok(())
    }
}

/// What a placeholder in a text says for the property `key` by its short name: `prop:area` for `user.area`.
fn placeholder(key: &str) -> String {
    format!("prop:{}", crate::schema::short_name(key))
}

/// The items of the kinds judged here and of those used by hand, in the order of the project.
fn items(prj: &Project) -> Result<Vec<Item>, String> {
    let mut l = List { prj, items: Vec::new() };
    let (forms, db) = (&prj.forms, &prj.property_db);
    prj.symbols.iter().try_for_each(|x| l.add("symbol", &x.key, &[], false, x))?;
    let own = forms::builtin();
    forms.title_blocks.iter().try_for_each(|x| l.add("title_block", &x.name, &[], own.iter().any(|b| b.name == x.name), x))?;
    forms.frames.iter().try_for_each(|x| l.add("plot_frame", &x.name, &[], frame::is_builtin(&x.name), x))?;
    // The reports have scheme names of their own: the key names the report too, a page or block the name alone.
    forms.schemes.iter().filter(|x| !x.name.is_empty()).try_for_each(|x| l.add("report_scheme", &scheme_key(x.kind, &x.name), &[&x.name, &prj.library_id("report_scheme", &x.name)], false, x))?;
    db.functions.iter().try_for_each(|x| l.add("function_definition", &x.key, &[], functions::builtin_def(&x.key).is_some(), x))?;
    for x in &db.properties {
        // Values name the property by its ID, formats by its key or its names.
        let id = serde_json::to_value(x.id).ok().and_then(|v| v.as_str().map(str::to_string)).filter(|_| !x.id.is_none()).unwrap_or_default();
        l.add("property", &x.key, &[&id, &x.name, &x.display_name, &placeholder(&x.key)], properties::builtin_def(&x.key).is_some(), x)?;
    }
    db.replacements.iter().try_for_each(|x| l.add("table", &x.name, &[], false, x))?;
    prj.layers.iter().try_for_each(|x| l.add("layer", &x.name, &[], false, x))?;
    for x in &prj.electrical.rule_sets {
        l.add("rule_set", &x.name, &[&x.id], false, x)?;
        if let Some(item) = l.items.last_mut().filter(|_| !x.name.is_empty()) {
            item.active = x.active;
        }
    }
    prj.marking.schemes.iter().try_for_each(|x| l.add("labeling_scheme", &x.name, &[], marking::is_builtin(&x.name), x))?;
    prj.page_types.iter().try_for_each(|x| l.add("page_type", &x.key, &[], page_types::builtin(&x.key).is_some(), x))?;
    prj.check_settings.schemes.iter().try_for_each(|x| l.add("check_scheme", &x.name, &[&x.id], false, x))?;
    prj.revision_marking.styles.iter().try_for_each(|x| l.add("revision_style", &x.name, &[], false, x))?;
    prj.revision_marking.index_schemes.iter().try_for_each(|x| l.add("revision_index_scheme", &x.name, &[], false, x))?;
    let own = preplanning::builtin_definitions();
    prj.preplanning.definitions.iter().try_for_each(|x| l.add("segment_definition", &x.key, &[], own.iter().any(|b| b.key == x.key), x))?;
    prj.layout.macros.iter().try_for_each(|x| l.add("macro", &x.name, &[], false, x))?;
    prj.component_classes.iter().try_for_each(|x| l.add("component_class", &x.name, &[], false, &**x))?;
    prj.page_templates.iter().try_for_each(|x| l.add("page_template", &x.name, &[], false, x))?;
    forms.reports.iter().try_for_each(|(report, x)| l.add("report_form", report.as_str(), &[], false, x))?;
    forms.report_defs.iter().try_for_each(|x| l.add("report_definition", &x.name, &[], false, x))?;
    forms.view_defs.iter().try_for_each(|x| l.add("view_definition", &x.name, &[], false, x))?;
    prj.integration.import_schemes.iter().try_for_each(|x| l.add("import_scheme", &x.name, &[], false, x))?;
    prj.integration.export_profiles.iter().try_for_each(|x| l.add("export_profile", &x.name, &[], false, x))?;
    prj.scripts.iter().try_for_each(|x| l.add("script", &x.name, &[], false, x))?;
    prj.comparison_schemes.iter().try_for_each(|x| l.add("comparison_scheme", &x.name, &[], false, x))?;
    prj.scheme_bundles.bundles.iter().try_for_each(|x| l.add("workflow_bundle", &x.name, &[], false, x))?;
    prj.macro_update_schemes.iter().try_for_each(|x| l.add("macro_update_scheme", &x.name, &[], false, x))?;
    prj.member_numberings.iter().try_for_each(|x| l.add("member_numbering", &x.name, &[], false, x))?;
    prj.designation_schemes.iter().try_for_each(|x| l.add("designation_scheme", &x.name, &[], false, x))?;
    prj.parts_import_schemes.iter().try_for_each(|x| l.add("parts_import_scheme", &x.name, &[], false, x))?;
    Ok(l.items)
}

/// Takes the definitions of the items of [`items`] and the table of their IDs out of `prj`: what is left
/// only names items. The items of the other standards stay in it, so what they name is in use.
fn without_items(prj: &mut Project) {
    prj.library_ids = Default::default();
    prj.symbols = Default::default();
    prj.forms.title_blocks.clear();
    prj.forms.frames.clear();
    prj.forms.schemes.clear();
    prj.forms.reports.clear();
    prj.forms.report_defs.clear();
    prj.forms.view_defs.clear();
    prj.property_db.functions.clear();
    prj.property_db.properties.clear();
    prj.property_db.replacements.clear();
    prj.layers.clear();
    prj.electrical.rule_sets.clear();
    prj.marking.schemes.clear();
    prj.page_types.clear();
    prj.check_settings.schemes.clear();
    prj.revision_marking.styles.clear();
    prj.revision_marking.index_schemes.clear();
    prj.preplanning.definitions.clear();
    prj.layout.macros.clear();
    prj.component_classes.clear();
    prj.page_templates.clear();
    prj.integration.import_schemes.clear();
    prj.integration.export_profiles.clear();
    prj.scripts.clear();
    prj.comparison_schemes.clear();
    prj.scheme_bundles.bundles.clear();
    prj.macro_update_schemes.clear();
    prj.member_numberings.clear();
    prj.designation_schemes.clear();
    prj.parts_import_schemes.clear();
}

/// Texts of a project, in lower case, that may name items.
#[derive(Default)]
struct Texts(HashSet<String>);

impl Texts {
    fn add(&mut self, v: &Value) {
        match v {
            Value::String(s) => self.text(s),
            Value::Array(a) => a.iter().for_each(|v| self.add(v)),
            Value::Object(m) => m.iter().for_each(|(k, v)| {
                self.text(k);
                self.add(v);
            }),
            _ => {}
        }
    }

    fn text(&mut self, s: &str) {
        if !s.is_empty() {
            self.0.insert(s.to_lowercase());
        }
        if s.contains('\\') {
            self.0.insert(unescaped(s).to_lowercase());
        }
    }

    fn of(&mut self, item: &impl Serialize) -> Result<(), String> {
        self.add(&serde_json::to_value(item).map_err(|e| e.to_string())?);
        Ok(())
    }

    /// What `prj` names outside the definitions of its items; its revisions are left out.
    fn project(&mut self, prj: &Project) -> Result<(), String> {
        prj.pages.iter().try_for_each(|pg| self.of(pg))?;
        let mut rest = prj.without_pages();
        without_items(&mut rest);
        rest.revisions.clear();
        self.of(&rest)
    }

    /// The items `open` a text names, at whole words: as the text or inside it (a format, a script).
    fn named(&self, items: &[Item], open: &[usize]) -> Vec<usize> {
        let mut found: Vec<usize> = open.iter().copied().filter(|&i| items[i].names.iter().any(|n| self.0.contains(n))).collect();
        let left: Vec<usize> = open.iter().copied().filter(|i| !found.contains(i)).collect();
        if !left.is_empty() {
            let all = self.0.iter().map(String::as_str).collect::<Vec<_>>().join("\n");
            found.extend(left.into_iter().filter(|&i| items[i].names.iter().any(|n| holds(&all, n, items[i].kind == "symbol"))));
        }
        found
    }
}

/// `text` with the escapes of the texts in a format or script read: a name with a quote is written `\"` there.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, chars.clone().next()) {
            ('\\', Some(e @ ('"' | '\'' | '\\'))) => out.push(e),
            ('\\', Some('n' | 't' | 'r')) => out.push('\n'),
            _ => {
                out.push(c);
                continue;
            }
        }
        chars.next();
    }
    out
}

/// Whether `text` holds `name` as a word of its own. The keys of symbols have words joined by `-`
/// (`user:motor-2` is not `user:motor`).
fn holds(text: &str, name: &str, dashes: bool) -> bool {
    places(text, name, dashes).next().is_some()
}

/// Where `text` holds `name` as a word of its own ([`holds`]).
fn places<'t>(text: &'t str, name: &'t str, dashes: bool) -> impl Iterator<Item = usize> + 't {
    let word = move |c: char| c.is_alphanumeric() || c == '_' || (dashes && c == '-');
    text.match_indices(name).map(|(at, _)| at).filter(move |&at| {
        let (before, after) = (text[..at].chars().next_back(), text[at + name.len()..].chars().next());
        let open = |edge: Option<char>, beside: Option<char>| !(edge.is_some_and(word) && beside.is_some_and(word));
        open(name.chars().next(), before) && open(name.chars().next_back(), after)
    })
}

/// Takes the items `texts` names out of `open`, then those their definitions name, and so on.
fn follow(items: &[Item], open: &mut Vec<usize>, mut texts: Texts) {
    loop {
        let found = texts.named(items, open);
        if found.is_empty() {
            return;
        }
        open.retain(|i| !found.contains(i));
        texts = Texts::default();
        found.iter().for_each(|&i| texts.add(&items[i].definition));
    }
}

/// What [`remove`] would take out of the kinds `wanted`, without changing the project. An item of another kind
/// stays, and with it what it names. Fails when a drawing cannot be read: what it names is not known.
pub fn plan(prj: &Project, wanted: &dyn Fn(&str) -> bool) -> Result<Plan, String> {
    let items = items(prj)?;
    let mut p = Plan::default();
    if items.is_empty() {
        return Ok(p);
    }
    let mut open: Vec<usize> = (0..items.len()).collect();
    drawings_read(|| {
        let mut texts = Texts::default();
        texts.project(prj)?;
        // A format may name a property by its short name alone; what a property reads is followed from its definition.
        for (place, id) in property_uses::formats(prj) {
            if let Some(d) = prj.property_db.properties.iter().find(|d| d.id == id && place.user != property_uses::User::Item("property")) {
                texts.text(&d.key);
            }
        }
        items.iter().filter(|i| i.active).for_each(|i| {
            i.names.iter().for_each(|n| texts.text(n));
        });
        follow(&items, &mut open, texts);
        // What cannot be judged stays, and what it names with it.
        let reason = |i: &Item| match i {
            i if BY_HAND.contains(&i.kind) => Some(Reason::ByHand),
            i if i.builtin => Some(Reason::ReplacesBuiltin),
            _ => None,
        };
        let mut texts = Texts::default();
        for item in open.iter().map(|&i| &items[i]) {
            let reason = reason(item);
            if let Some(reason) = reason.filter(|_| wanted(item.kind)) {
                p.unjudged.entry((item.kind, reason)).or_default().push(item.key.clone());
            }
            if reason.is_some() || !wanted(item.kind) {
                texts.add(&item.definition);
            }
        }
        open.retain(|&i| reason(&items[i]).is_none() && wanted(items[i].kind));
        follow(&items, &mut open, texts);
        if open.is_empty() {
            return Ok(());
        }
        // The pages of the revisions are drawn with the items of today; the project kept with one has items of
        // its own, but what its pages name stays too, so that they can be compared and copied.
        let before = open.clone();
        let mut texts = Texts::default();
        for r in &prj.revisions {
            r.pages.0.iter().try_for_each(|pg| texts.of(pg))?;
            texts.project(&r.project.0)?;
        }
        follow(&items, &mut open, texts);
        for i in before {
            let list = if open.contains(&i) { &mut p.remove } else { &mut p.kept };
            list.entry(items[i].kind).or_default().push(items[i].key.clone());
        }
        Ok(())
    })
    .and_then(|r: Result<(), String>| r)?;
    Ok(p)
}

/// Removes the items of the kinds `wanted` nothing refers to. Returns what it removed and what stays.
pub fn remove(prj: &mut Project, wanted: &dyn Fn(&str) -> bool) -> Result<Plan, String> {
    let p = plan(prj, wanted)?;
    for (kind, keys) in &p.remove {
        let gone = |key: &str| keys.iter().any(|k| k == key);
        match *kind {
            "symbol" => prj.symbols.retain(|x| !gone(&x.key)),
            "title_block" => prj.forms.title_blocks.retain(|x| !gone(&x.name)),
            "plot_frame" => prj.forms.frames.retain(|x| !gone(&x.name)),
            "report_scheme" => prj.forms.schemes.retain(|x| x.name.is_empty() || !gone(&scheme_key(x.kind, &x.name))),
            "function_definition" => prj.property_db.functions.retain(|x| !gone(&x.key)),
            "property" => prj.property_db.properties.retain(|x| !gone(&x.key)),
            "table" => prj.property_db.replacements.retain(|x| !gone(&x.name)),
            "layer" => prj.layers.retain(|x| !gone(&x.name)),
            "rule_set" => prj.electrical.rule_sets.retain(|x| !gone(&x.name)),
            "labeling_scheme" => prj.marking.schemes.retain(|x| !gone(&x.name)),
            "page_type" => prj.page_types.retain(|x| !gone(&x.key)),
            "member_numbering" => prj.member_numberings.retain(|x| !gone(&x.name)),
            "designation_scheme" => prj.designation_schemes.retain(|x| !gone(&x.name)),
            "parts_import_scheme" => prj.parts_import_schemes.retain(|x| !gone(&x.name)),
            "check_scheme" => prj.check_settings.schemes.retain(|x| !gone(&x.name)),
            "revision_style" => prj.revision_marking.styles.retain(|x| !gone(&x.name)),
            "revision_index_scheme" => prj.revision_marking.index_schemes.retain(|x| !gone(&x.name)),
            "segment_definition" => prj.preplanning.definitions.retain(|x| !gone(&x.key)),
            _ => {}
        }
        if HELD.contains(kind) {
            keys.iter().for_each(|key| prj.drop_general_pin(kind, key));
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests;
