//! Library items as files of the project folder: `library/<standard>/<kind>/<stem>.json`,
//! one item (a part, a symbol, a title block, a plot frame, a macro, a report scheme, a
//! property arrangement, a function definition, a property definition, a replacement
//! table, a page template, a layer, the form of a report kind, a rule set, the plot style
//! table, the dictionary, a labeling scheme, a page type, a report definition, a check scheme, a view definition, a revision style, an
//! import scheme, an export profile, a numbering scheme of the revision index, a segment definition, a stored script, a numbering scheme of the library items, a comparison scheme, a macro with parameters, an update scheme of macros, a numbering scheme of terminals and pins, one of wires or devices) in a minimal envelope (format version, ID, kind, standard, key,
//! name, the item). The form of a report kind is keyed by its report (`parts_list`); the
//! plot style table and the dictionary are one item each, keyed `project`; a labeling scheme,
//! keyed by its name, is taken out of the marking settings of the index (`marking/schemes`); a
//! report definition and a view definition are keyed by their names; a check scheme, keyed by its
//! name, is taken out of the check settings of the index (`check_settings/schemes`), its file
//! has the ID the scheme holds (#1126); a revision style, keyed by its name, out of the
//! revision marking of the index (`revision_marking/styles`); an import scheme and an export profile,
//! keyed by their names, out of the integration of the index (`integration/import_schemes`,
//! `integration/export_profiles`, plan 3.22 follow-ups PR 2); a numbering
//! scheme of the revision index, keyed by its name, out of the revision marking of the index
//! (`revision_marking/index_schemes`); a segment definition, keyed by its key, out of the
//! pre-planning (`data/preplanning.json`, `definitions`, roadmap 2.28); a stored script, keyed by its name,
//! out of the index (`scripts`, roadmap 2.44); a numbering scheme, keyed by the kind it numbers, out of the
//! index (`numbering_schemes`, roadmap 3.7); a comparison scheme, keyed by its name, out of the index
//! (`comparison_schemes`, roadmap 2.25); a macro with parameters, keyed by its name, too
//! (`component_classes`, roadmap 2.49), an update scheme of macros (`macro_update_schemes`, roadmap F12.5),
//! and an import scheme of parts (`parts_import_schemes`, roadmap F13.14). The
//! file is written by `storage::canonical`, as the split files are: one property per
//! line, the keys of the item in its own order, so that it is the same bytes under
//! every save and merges as text. The order of the items
//! of a kind is `library/<standard>/<kind>.order.json`.
//!
//! The project keeps its items in the same fields as before: [`extract`] takes them
//! out of the files of the split format (`storage::split`) and [`restore`] puts them
//! back, so that `Project` and its callers do not change. An item has the stem of its
//! record file in `data/`, so a folder written before has the same items under
//! `data/`: both are read (the library file wins) and the next save moves them.
//! The ID is the item's hidden ID (`Project::library_ids`, kept by kind and key and
//! following a rename): the split files hold the IDs in the index, [`extract`] moves
//! them into the envelopes and [`restore`] back; those of a kind whose items stay in
//! their record (an empty or a repeated key) stay in the index. An item the project has
//! no ID for is written with the ID derived from standard, kind and key
//! (`Project::derived_library_id`), which is all files of version 1 named; it keeps that
//! ID, also through a rename (`Project::follow_library_ids`), and an item added gets a
//! UUIDv7.
//! The standard here is `general`; the items of the other standards of a project are files alike ([`standards`]).
//!
//! A part has the file its record has in `data/parts/` (`storage::part_file`), in the folder of
//! its prefix: `library/general/part/SIE/3RT2015-1BB41.json` holds the part whose record file
//! is `data/parts/SIE/3RT2015-1BB41.json`, the record as its `item`. A folder written before
//! (`library/general/part/<name>~<hash>.json`) is read as before; the first save or commit
//! that writes the parts removes those files.

use crate::model::Project;
use crate::storage::canonical::Node;
use crate::storage::{canonical, Filed, file_stem as stem_of, Index, list_path, part_file, Files, Ungrouped, INDEX};
use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

mod standards;

pub(crate) use standards::{keys_held, kind_of, named_in};
pub use standards::{kind_in, standard_of, Named, STANDARDS_LAYOUT};
#[cfg(test)]
pub(crate) use standards::with_standards;

/// The folder of the library files in a project folder.
pub const DIR: &str = "library";
/// The standard whose items are the project's own fields.
pub const STANDARD: &str = "general";
/// Version of the envelope.
pub const VERSION: u32 = 1;

/// The version of the library files the index of a project folder names (its field `library`): 1
/// from folder layout 11, whose labeling schemes are files; 2 from layout 13, whose report
/// definitions are files; none before. Layouts 15 to 35 kept 2: no version wrote its view definitions,
/// its revision styles, its import schemes, its export profiles, its numbering schemes of the revision index, its
/// segment definitions, its stored scripts, its numbering schemes, its comparison schemes, its macros with parameters, its workflow bundles or its numbering schemes of terminals and pins, of wires and devices into a record of a folder. Reading takes a record item
/// that differs from the file of its key for a conflict only beside an index of the version the kind is
/// in files from ([`filed_from`]): beside an older one the record is that of an upgrade save that
/// stopped after the library files, and the files win.
pub const INDEX_LIBRARY: u32 = 2;

/// The first [`INDEX_LIBRARY`] whose folders hold the items of `kind` in files.
fn filed_from(kind: &Kind) -> u32 {
    if kind.name == "report_definition" {
        2
    } else {
        1
    }
}

/// The field of the index that holds the IDs of the items (`Project::library_ids`).
const IDS: &str = "library_ids";

/// Where the project keeps the items of a kind.
enum Source {
    /// A list stored as one record file per item (`data/<folder>/`), named by this field;
    /// `nested`: the record file is in a folder of its own below `data/<folder>/` that the
    /// library file keeps (the prefix of a part), not in one of the 16 folders that spread them.
    List { folder: &'static str, key: &'static str, nested: bool },
    /// A list field of a whole-file record (`data/forms.json`, `data/layout.json`) or of
    /// the index ([`INDEX`]), or the whole record when `field` is empty
    /// (`data/page_templates.json`); its items named by their field `key`. A `field` with a `/`
    /// is the list field after it of the object field before it (`marking/schemes`).
    Whole { file: &'static str, field: &'static str, key: &'static str },
    /// A map field of a whole-file record: one item per entry, named by its key, which the
    /// item does not hold; no order (the map is sorted by its keys).
    Map { file: &'static str, field: &'static str },
    /// A field of a whole-file record or of the index that is one item, named `key`; absent
    /// or empty: no item.
    One { file: &'static str, field: &'static str, key: &'static str },
}

struct Kind {
    name: &'static str,
    source: Source,
    /// An item as the model reads it, its defaults written out (a list or map kind): a record item
    /// and the file of its key are the same item when they read the same.
    read: Option<Read>,
    /// The keys of its items in files are named in the index of a project folder (`filed`), so that
    /// the merge driver tells a branch that moved them out of their record from one that removed
    /// them (the labeling schemes, folder layout 11).
    traced: bool,
}

type Read = fn(&RawValue) -> Option<Value>;

/// The item `raw` read as `T` and written with every field.
fn read<T: serde::de::DeserializeOwned + Serialize>(raw: &RawValue) -> Option<Value> {
    serde_json::from_str::<T>(raw.get()).ok().and_then(|item| serde_json::to_value(&item).ok())
}

const FORMS: &str = "data/forms.json";
const PROPERTY_DB: &str = "data/property_db.json";
/// The key of a kind that is one item (`Project::library_keys`).
const ONE: &str = "project";

/// The kinds, with the names of `Project::library_keys`.
const KINDS: [Kind; 35] = [
    Kind { name: "part", source: Source::List { folder: "parts", key: "number", nested: true }, read: None, traced: false },
    Kind { name: "symbol", source: Source::List { folder: "symbols", key: "key", nested: false }, read: None, traced: false },
    Kind { name: "title_block", source: Source::Whole { file: FORMS, field: "title_blocks", key: "name" }, read: Some(read::<crate::model::forms::Form> as Read), traced: false },
    Kind { name: "plot_frame", source: Source::Whole { file: FORMS, field: "frames", key: "name" }, read: Some(read::<crate::model::frame::PlotFrame> as Read), traced: false },
    Kind { name: "macro", source: Source::Whole { file: "data/layout.json", field: "macros", key: "name" }, read: Some(read::<crate::model::panel::PanelMacro> as Read), traced: false },
    Kind { name: "report_scheme", source: Source::Whole { file: FORMS, field: "schemes", key: "name" }, read: Some(read::<crate::model::forms::ReportScheme> as Read), traced: false },
    Kind { name: "property_scheme", source: Source::Whole { file: PROPERTY_DB, field: "schemes", key: "name" }, read: Some(read::<crate::model::props::Scheme> as Read), traced: false },
    Kind { name: "function_definition", source: Source::Whole { file: PROPERTY_DB, field: "functions", key: "key" }, read: Some(read::<crate::model::functions::FunctionDef> as Read), traced: false },
    Kind { name: "property", source: Source::Whole { file: PROPERTY_DB, field: "properties", key: "key" }, read: Some(read::<crate::model::properties::PropDef> as Read), traced: false },
    Kind { name: "table", source: Source::Whole { file: PROPERTY_DB, field: "replacements", key: "name" }, read: Some(read::<crate::model::properties::ReplacementTable> as Read), traced: false },
    Kind { name: "page_template", source: Source::Whole { file: "data/page_templates.json", field: "", key: "name" }, read: Some(read::<crate::model::page_templates::PageTemplate> as Read), traced: false },
    Kind { name: "layer", source: Source::Whole { file: INDEX, field: "layers", key: "name" }, read: Some(read::<crate::model::graphics::Layer> as Read), traced: false },
    Kind { name: "report_form", source: Source::Map { file: FORMS, field: "reports" }, read: Some(read::<crate::model::forms::ReportForm> as Read), traced: false },
    Kind { name: "rule_set", source: Source::Whole { file: "data/electrical.json", field: "rule_sets", key: "name" }, read: Some(read::<crate::model::rules::RuleSet> as Read), traced: false },
    Kind { name: "plot_style_table", source: Source::One { file: INDEX, field: "plot_table", key: ONE }, read: None, traced: false },
    Kind { name: "dictionary", source: Source::One { file: "data/languages.json", field: "dictionary", key: ONE }, read: None, traced: false },
    Kind { name: "labeling_scheme", source: Source::Whole { file: INDEX, field: "marking/schemes", key: "name" }, read: Some(read::<crate::model::marking::Scheme> as Read), traced: true },
    Kind { name: "page_type", source: Source::Whole { file: INDEX, field: "page_types", key: "key" }, read: Some(read::<crate::model::page_types::PageType> as Read), traced: false },
    Kind { name: "report_definition", source: Source::Whole { file: FORMS, field: "report_defs", key: "name" }, read: Some(read::<crate::model::forms::ReportDef> as Read), traced: false },
    Kind { name: "check_scheme", source: Source::Whole { file: INDEX, field: "check_settings/schemes", key: "name" }, read: Some(read::<crate::model::checks::CheckScheme> as Read), traced: false },
    Kind { name: "view_definition", source: Source::Whole { file: FORMS, field: "view_defs", key: "name" }, read: Some(read::<crate::model::forms::ViewDef> as Read), traced: false },
    Kind { name: "revision_style", source: Source::Whole { file: INDEX, field: "revision_marking/styles", key: "name" }, read: Some(read::<crate::model::revision_style::RevisionStyle> as Read), traced: false },
    Kind { name: "import_scheme", source: Source::Whole { file: INDEX, field: "integration/import_schemes", key: "name" }, read: Some(read::<crate::model::integration::ImportScheme> as Read), traced: false },
    Kind { name: "export_profile", source: Source::Whole { file: INDEX, field: "integration/export_profiles", key: "name" }, read: Some(read::<crate::model::integration::ExportProfile> as Read), traced: false },
    Kind { name: "revision_index_scheme", source: Source::Whole { file: INDEX, field: "revision_marking/index_schemes", key: "name" }, read: Some(read::<crate::model::revision_index::IndexScheme> as Read), traced: false },
    Kind { name: "segment_definition", source: Source::Whole { file: "data/preplanning.json", field: "definitions", key: "key" }, read: Some(read::<crate::model::preplanning::SegmentDefinition> as Read), traced: false },
    Kind { name: "script", source: Source::Whole { file: INDEX, field: "scripts", key: "name" }, read: Some(read::<crate::model::scripts::Script> as Read), traced: false },
    Kind { name: "numbering_scheme", source: Source::Whole { file: INDEX, field: "numbering_schemes", key: "kind" }, read: Some(read::<crate::model::numbering_schemes::ItemScheme> as Read), traced: false },
    Kind { name: "comparison_scheme", source: Source::Whole { file: INDEX, field: "comparison_schemes", key: "name" }, read: Some(read::<crate::model::comparison::ComparisonScheme> as Read), traced: false },
    Kind { name: "component_class", source: Source::Whole { file: INDEX, field: "component_classes", key: "name" }, read: Some(read::<crate::model::macros::Macro> as Read), traced: false },
    Kind { name: "workflow_bundle", source: Source::Whole { file: INDEX, field: "scheme_bundles/bundles", key: "name" }, read: Some(read::<crate::model::workflow_bundle::WorkflowBundle> as Read), traced: false },
    Kind { name: "macro_update_scheme", source: Source::Whole { file: INDEX, field: "macro_update_schemes", key: "name" }, read: Some(read::<crate::model::macro_box::MacroUpdateScheme> as Read), traced: false },
    Kind { name: "member_numbering", source: Source::Whole { file: INDEX, field: "member_numberings", key: "name" }, read: Some(read::<crate::model::member_numbering::MemberNumbering> as Read), traced: false },
    Kind { name: "designation_scheme", source: Source::Whole { file: INDEX, field: "designation_schemes", key: "name" }, read: Some(read::<crate::model::designation_schemes::DesignationScheme> as Read), traced: false },
    Kind { name: "parts_import_scheme", source: Source::Whole { file: INDEX, field: "parts_import_schemes", key: "name" }, read: Some(read::<crate::model::parts_import_scheme::PartsImportScheme> as Read), traced: false },
];

/// The kinds of a folder of layout 9 and before (the first slice of 3.4).
#[cfg(test)]
const FIRST_KINDS: usize = 12;
/// The kinds of a folder of layout 10 (the second slice of 3.4).
#[cfg(test)]
const LAYOUT_10_KINDS: usize = 16;
/// The kinds of a folder of layout 12: the labeling schemes of layout 11, then the page types.
#[cfg(test)]
const LAYOUT_12_KINDS: usize = 18;
/// The kinds of a folder of layout 19, before the import schemes and export profiles of layout 20.
#[cfg(test)]
const LAYOUT_19_KINDS: usize = 22;

/// The IDs of the items by kind and key.
type Ids = BTreeMap<String, BTreeMap<String, String>>;

/// A library file: the item as its record file holds it (keys in their order), or read as the
/// model type `T` (the merge driver of a part file, `Envelope<Part>`).
#[derive(Serialize, Deserialize)]
pub(crate) struct Envelope<T = Box<RawValue>> {
    format: u32,
    id: String,
    kind: String,
    standard: String,
    key: String,
    name: String,
    item: T,
}

fn item_dir(kind: &Kind) -> String {
    item_dir_of(STANDARD, kind)
}

fn item_dir_of(standard: &str, kind: &Kind) -> String {
    format!("{DIR}/{standard}/{}/", kind.name)
}

fn order_path(kind: &Kind) -> String {
    order_path_of(STANDARD, kind)
}

fn order_path_of(standard: &str, kind: &Kind) -> String {
    format!("{DIR}/{standard}/{}.order.json", kind.name)
}

/// The path is a library file of General this version reads and writes (other files stay as they are). Those of the
/// other standards: [`standard_of`], [`Named::is_file`].
pub fn is_file(rel: &str) -> bool {
    let Some(rest) = rel.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')).and_then(|r| r.strip_prefix(STANDARD)).and_then(|r| r.strip_prefix('/')) else { return false };
    let item = |file: &str| file.ends_with(".json") && file != ".json";
    match rest.split('/').collect::<Vec<_>>()[..] {
        [kind, file] => KINDS.iter().any(|k| k.name == kind) && item(file),
        [kind, folder, file] => KINDS.iter().any(|k| k.name == kind && matches!(k.source, Source::List { nested: true, .. })) && !folder.is_empty() && item(file),
        [file] => file.strip_suffix(".order.json").is_some_and(|kind| KINDS.iter().any(|k| k.name == kind)),
        _ => false,
    }
}

/// Whether `path` (`/` or `\\` separated, relative or not) is the file of the item of a kind
/// of one item (`library/general/dictionary/project~<hash>.json`).
pub(crate) fn one_item_file(path: &str) -> bool {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    parts.iter().rposition(|part| *part == DIR).is_some_and(|at| {
        parts.len() == at + 4 && parts[at + 3].ends_with(".json") && KINDS.iter().any(|k| matches!(k.source, Source::One { .. }) && k.name == parts[at + 2])
    })
}

/// The record the item of the library file `rel` is taken out of: a file of `data/`, its folder (`data/parts/`) or the index.
pub(crate) fn record_of(rel: &str) -> Option<String> {
    let kind = kind_of(rel)?;
    let own = KINDS.iter().find(|k| k.name == kind && standard_of(rel) == Some(STANDARD));
    Some(match own.map(|k| &k.source) {
        Some(Source::List { folder, .. }) => format!("data/{folder}/"),
        Some(Source::Whole { file, .. } | Source::Map { file, .. } | Source::One { file, .. }) => file.to_string(),
        // The index holds all items of the other standards.
        None => INDEX.to_string(),
    })
}

/// The kind of the item of the library file `rel` as [`with_files`] names it.
pub(crate) fn kind_of_file(rel: &str) -> Option<String> {
    Some(kind_in(standard_of(rel)?, kind_of(rel)?))
}

/// Whether `rel` is a library file of the parts: of a part, or their order.
pub(crate) fn part_file(rel: &str) -> bool {
    rel.starts_with(&item_dir(&KINDS[0])) || rel == order_path(&KINDS[0])
}

/// The folder of the library files of the parts: `library/general/part/`.
pub fn part_dir() -> String {
    item_dir(&KINDS[0])
}

/// The parts the library file of a part holds (`content`), its variants after it, each whole
/// ([`openecraft_parts::variant::PartRecord`]); none when it holds none.
pub fn read_parts(content: &[u8]) -> Option<Vec<openecraft_parts::Part>> {
    openecraft_parts::variant::read_parts(content)
}

/// Whether `rel` may be the library file of a part as a folder before layout 9 named it
/// (`library/general/part/<name>~<hash>.json`); [`old_part`] tells by the number it holds.
pub(crate) fn old_part_file(rel: &str) -> bool {
    rel.strip_prefix(item_dir(&KINDS[0]).as_str()).and_then(|file| file.strip_suffix(".json")).is_some_and(|stem| !stem.contains('/') && stem.contains('~'))
}

/// [`Ungrouped`] of the library file of a part a folder before layout 9 named `rel` (holding
/// `content`) against the library file of its number in `files` (none: `rel` is no such file).
pub(crate) fn old_part(rel: &str, content: &[u8], files: &Files) -> Option<Ungrouped> {
    let dir = item_dir(&KINDS[0]);
    let stem = rel.strip_prefix(dir.as_str()).and_then(|file| file.strip_suffix(".json")).filter(|stem| !stem.contains('/'))?;
    let envelope: Envelope = serde_json::from_slice(content).ok()?;
    let number = Head::of(&envelope.item).text("number").filter(|number| stem_of(number) == stem)?;
    let ours = files.get(&format!("{dir}{}.json", part_file::stem(&number))).and_then(|file| serde_json::from_slice::<Envelope>(file).ok());
    Some(match ours {
        None => Ungrouped::Absent,
        Some(ours) if canonical(&ours.item).ok() == canonical(&envelope.item).ok() => Ungrouped::Same,
        Some(_) => Ungrouped::Other,
    })
}

/// The stem of the library file of the record file `path` of a list kind (`data/<folder>/…`):
/// the path below the folder for a nested kind (`SIE/3RT2015-1BB41`), else the file name.
fn record_stem<'a>(path: &'a str, folder: &str, nested: bool) -> &'a str {
    let below = path.strip_prefix("data/").and_then(|p| p.strip_prefix(folder)).and_then(|p| p.strip_prefix('/')).and_then(|p| p.strip_suffix(".json"));
    match below {
        Some(below) if nested => below,
        _ => stem_of_path(path),
    }
}

/// The stem of the library file `path` of a kind: the path below the folder of its kind.
fn item_stem<'a>(path: &'a str, kind: &Kind) -> &'a str {
    let dir = item_dir(kind);
    path.strip_prefix(dir.as_str()).and_then(|p| p.strip_suffix(".json")).unwrap_or_else(|| stem_of_path(path))
}

/// The ID an item without one of its own has: that of version 1.
fn derived_id(kind: &Kind, key: &str) -> String {
    Project::derived_library_id(kind.name, key)
}

/// The file of an item with its name (none: the key). A check scheme holds its ID (#1126): its file has that one.
fn wrap(kind: &Kind, key: &str, name: Option<String>, item: Box<RawValue>, ids: &Ids) -> Result<Vec<u8>, String> {
    wrap_of(STANDARD, kind, key, name, item, ids)
}

/// [`wrap`] of an item of `standard`.
fn wrap_of(standard: &str, kind: &Kind, key: &str, name: Option<String>, item: Box<RawValue>, ids: &Ids) -> Result<Vec<u8>, String> {
    let name = name.unwrap_or_else(|| key.to_string());
    let held = (kind.name == "check_scheme" && standard == STANDARD).then(|| Head::of(&item).text("id")).flatten().filter(|id| !id.is_empty());
    let id = held.or_else(|| ids.get(kind.name).and_then(|ids| ids.get(key)).cloned()).unwrap_or_else(|| Project::derived_standard_library_id(standard, kind.name, key));
    let envelope = Envelope { format: VERSION, id, kind: kind.name.into(), standard: standard.into(), key: key.into(), name, item };
    canonical(&envelope)
}

fn order_file(stems: &[String]) -> Result<Vec<u8>, String> {
    canonical(stems)
}

/// The fields of an item that name it, read without the rest.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Head {
    id: Option<Value>,
    name: Option<Value>,
    number: Option<Value>,
    key: Option<Value>,
    kind: Option<Value>,
}

impl Head {
    fn of(item: &RawValue) -> Head {
        serde_json::from_str(item.get()).unwrap_or_default()
    }

    /// The text of the field `key`, if it is one.
    fn text(&self, key: &str) -> Option<String> {
        let value = match key {
            "id" => &self.id,
            "name" => &self.name,
            "number" => &self.number,
            "kind" => &self.kind,
            _ => &self.key,
        };
        value.as_ref()?.as_str().map(String::from)
    }
}

fn stem_of_path(path: &str) -> &str {
    path.rsplit('/').next().and_then(|f| f.strip_suffix(".json")).unwrap_or_default()
}

type Fields = BTreeMap<String, Box<RawValue>>;

/// The records of the whole-file kinds and the index, each read once and written once
/// when it changed.
#[derive(Default)]
struct Records {
    /// The fields of each file (those of the project for the index; none when there is no such
    /// file) and whether they changed.
    fields: BTreeMap<&'static str, (Fields, bool)>,
    /// The index once read, without the fields of the project.
    index: Option<Index>,
}

impl Records {
    fn get(&mut self, files: &Files, file: &'static str) -> Result<&mut (Fields, bool), String> {
        Ok(match self.fields.entry(file) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let fields = match files.get(file) {
                    None => Fields::new(),
                    Some(content) if file == INDEX => {
                        let mut index: Index = serde_json::from_slice(content).map_err(|e| e.to_string())?;
                        let fields = std::mem::take(&mut index.project);
                        self.index = Some(index);
                        fields
                    }
                    Some(content) => serde_json::from_slice(content).map_err(|e| e.to_string())?,
                };
                e.insert((fields, false))
            }
        })
    }

    /// The index names the version `library` of the library files and the items `filed`.
    fn mark(&mut self, files: &Files, library: u32, filed: Filed) -> Result<(), String> {
        self.get(files, INDEX)?;
        if let Some(index) = self.index.as_mut().filter(|index| index.library != library || index.filed != filed) {
            (index.library, index.filed) = (library, filed);
            self.get(files, INDEX)?.1 = true;
        }
        Ok(())
    }

    fn write(mut self, files: &mut Files) -> Result<(), String> {
        for (file, (fields, _)) in self.fields.into_iter().filter(|(_, (_, changed))| *changed) {
            let content = match self.index.take_if(|_| file == INDEX) {
                Some(index) => canonical(&Index { project: fields, ..index })?,
                None => canonical(&fields)?,
            };
            files.insert(file.into(), content);
        }
        Ok(())
    }
}

fn ids_of(raw: Option<&RawValue>) -> Result<Ids, String> {
    raw.map_or(Ok(Ids::new()), |raw| serde_json::from_str(raw.get()).map_err(|e| e.to_string()))
}

fn to_raw<T: Serialize + ?Sized>(value: &T) -> Result<Box<RawValue>, String> {
    serde_json::value::to_raw_value(value).map_err(|e| e.to_string())
}

/// `value` with what `held` holds beyond it: the keys of an object one side has are taken, those of
/// both merged; two other values that differ are a conflict, named by their path (`/Motor/de`), if
/// `strict` (otherwise `value` wins).
fn overlay(value: &mut Value, held: Value, at: &str, strict: bool) -> Result<(), String> {
    match (value, held) {
        (Value::Object(ours), Value::Object(theirs)) => {
            for (key, held) in theirs {
                match ours.get_mut(&key) {
                    Some(value) => overlay(value, held, &format!("{at}/{key}"), strict)?,
                    None => {
                        ours.insert(key, held);
                    }
                }
            }
            Ok(())
        }
        (value, held) if !strict || *value == held => Ok(()),
        _ => Err(at.to_string()),
    }
}

/// Whether the value is no item: null, an empty object or list.
fn empty(raw: &RawValue) -> bool {
    let start: String = raw.get().chars().filter(|c| !c.is_whitespace()).take(5).collect();
    matches!(start.as_str(), "null" | "{}" | "[]")
}

/// Whether two items of `kind` are the same item: they read the same as the model type of the kind
/// (a field one leaves out at its default is the same), else they hold the same JSON, whatever the
/// order of their keys and the form of their whole numbers.
fn same_item(kind: &Kind, a: &RawValue, b: &RawValue) -> Result<bool, String> {
    if let Some((a, b)) = kind.read.and_then(|read| read(a).zip(read(b))) {
        return Ok(a == b);
    }
    let value = |raw: &RawValue| -> Result<Value, String> { serde_json::from_slice(&canonical(raw)?).map_err(|e| e.to_string()) };
    Ok(value(a)? == value(b)?)
}

fn node_of(raw: &RawValue) -> Result<Node, String> {
    serde_json::from_str(raw.get()).map_err(|e| e.to_string())
}

/// The field `field` of `fields`; a `field` with a `/`: the field after it of the object field
/// before it (`marking/schemes`), none when either is absent.
fn field_of<'a>(fields: &'a Fields, field: &str) -> Result<Option<Cow<'a, RawValue>>, String> {
    let Some((outer, inner)) = field.split_once('/') else { return Ok(fields.get(field).map(|raw| Cow::Borrowed(&**raw))) };
    let Some(Node::Map(entries)) = fields.get(outer).map(|raw| node_of(raw)).transpose()? else { return Ok(None) };
    entries.into_iter().find(|(key, _)| key == inner).map(|(_, node)| to_raw(&node).map(Cow::Owned)).transpose()
}

/// Removes the field `field` of `fields` (see [`field_of`]); an object field left empty goes too.
fn take_field(fields: &mut Fields, field: &str) -> Result<(), String> {
    let Some((outer, inner)) = field.split_once('/') else {
        fields.remove(field);
        return Ok(());
    };
    let Some(Node::Map(mut entries)) = fields.get(outer).map(|raw| node_of(raw)).transpose()? else { return Ok(()) };
    entries.retain(|(key, _)| key != inner);
    if entries.is_empty() {
        fields.remove(outer);
    } else {
        fields.insert(outer.into(), to_raw(&Node::Map(entries))?);
    }
    Ok(())
}

/// Sets the field `field` of `fields` (see [`field_of`]) to `value`; an object field it lacks is
/// made, a field new to it goes after the others.
fn set_field(fields: &mut Fields, field: &str, value: Box<RawValue>) -> Result<(), String> {
    let Some((outer, inner)) = field.split_once('/') else {
        fields.insert(field.into(), value);
        return Ok(());
    };
    let mut entries = match fields.get(outer).map(|raw| node_of(raw)).transpose()? {
        Some(Node::Map(entries)) => entries,
        Some(_) => return Err(format!("{outer}: not an object")),
        None => Vec::new(),
    };
    let node = node_of(&value)?;
    match entries.iter_mut().find(|(key, _)| key == inner) {
        Some((_, held)) => *held = node,
        None => entries.push((inner.into(), node)),
    }
    fields.insert(outer.into(), to_raw(&Node::Map(entries))?);
    Ok(())
}

/// Takes the items out of the files of the split format and puts them into library
/// files (in place, the content of every file as the project writes it). Returns the
/// paths in `data/` the items came from. An item without a usable key stays where it
/// was.
pub fn extract(files: &mut Files) -> Result<Vec<String>, String> {
    extract_with(files, |_| true, &BTreeSet::new())
}

/// [`extract`] of some of the files of a project: `on_disk` tells whether the folder
/// holds library files of a kind (by its folder) whose record `files` lack, so that the
/// IDs of a kind whose items stay in their record stay in the index. The items of the standards `held` stay in
/// the index: the folder has files of somebody else in their place.
pub(crate) fn extract_with(files: &mut Files, on_disk: impl Fn(&str) -> bool, held: &BTreeSet<String>) -> Result<Vec<String>, String> {
    extract_kinds(files, &KINDS, on_disk, Some(INDEX_LIBRARY), Some(held))
}

/// [`extract_with`] of the kinds `kinds`: the IDs of the others are dropped. The index names the
/// version `library` of the library files, if any, and the keys of the items of a traced kind moved. The items of the
/// standards go too but for those `held` (none: all stay, as before folder layout 29).
fn extract_kinds(files: &mut Files, kinds: &[Kind], on_disk: impl Fn(&str) -> bool, library: Option<u32>, held: Option<&BTreeSet<String>>) -> Result<Vec<String>, String> {
    let (mut moved, mut filed) = (Vec::new(), Filed::new());
    let mut records = Records::default();
    let mut ids = {
        let (index, changed) = records.get(files, INDEX)?;
        let raw = index.remove(IDS);
        *changed |= raw.is_some();
        ids_of(raw.as_deref())?
    };
    let mut left = Ids::new();
    for kind in kinds {
        match kind.source {
            Source::List { folder, key, nested } => {
                let prefix = format!("data/{folder}/");
                let paths: Vec<String> = files.keys().filter(|p| p.starts_with(&prefix) && p.ends_with(".json")).cloned().collect();
                // A list kept whole (a repeated key), or not written now and held by the folder as records: its IDs stay in the index.
                if files.contains_key(&format!("data/{folder}.json")) || (paths.is_empty() && !on_disk(&item_dir(kind))) {
                    left.extend(ids.remove_entry(kind.name));
                }
                for path in paths {
                    if path == format!("{prefix}order.json") {
                        let stems: Vec<String> = serde_json::from_slice(&files[&path]).map_err(|e| e.to_string())?;
                        files.remove(&path);
                        files.insert(order_path(kind), order_file(&stems)?);
                        moved.push(path);
                        continue;
                    }
                    let item: Box<RawValue> = serde_json::from_slice(&files[&path]).map_err(|e| e.to_string())?;
                    let head = Head::of(&item);
                    let Some(text) = head.text(key) else { continue };
                    let file = format!("{}{}.json", item_dir(kind), record_stem(&path, folder, nested));
                    let content = wrap(kind, &text, head.text("name"), item, &ids)?;
                    files.remove(&path);
                    files.insert(file, content);
                    moved.push(path);
                }
            }
            Source::Whole { file, field, key } => {
                let list = if field.is_empty() {
                    files.get(file).and_then(|content| serde_json::from_slice::<Vec<Box<RawValue>>>(content).ok())
                } else {
                    let (fields, _) = records.get(files, file)?;
                    field_of(fields, field)?.and_then(|raw| serde_json::from_str::<Vec<Box<RawValue>>>(raw.get()).ok())
                };
                let Some(list) = list else {
                    // A record not written now: the IDs of its items are where the folder has them.
                    if !on_disk(&item_dir(kind)) {
                        left.extend(ids.remove_entry(kind.name));
                    }
                    continue;
                };
                let heads: Vec<Head> = list.iter().map(|item| Head::of(item)).collect();
                let keys: Vec<Option<String>> = heads.iter().map(|head| head.text(key).filter(|n| !n.is_empty())).collect();
                let stems: Vec<String> = keys.iter().flatten().map(|n| stem_of(n)).collect();
                // Items without a unique key stay in their record, their IDs in the index.
                if list.is_empty() || stems.len() != list.len() || stems.iter().collect::<BTreeSet<_>>().len() != list.len() {
                    left.extend(ids.remove_entry(kind.name));
                    continue;
                }
                for (((item, head), key), stem) in list.into_iter().zip(&heads).zip(&keys).zip(&stems) {
                    files.insert(format!("{}{stem}.json", item_dir(kind)), wrap(kind, key.as_deref().unwrap_or_default(), head.text("name"), item, &ids)?);
                    if kind.traced {
                        filed.entry(kind.name.into()).or_default().insert(key.clone().unwrap_or_default());
                    }
                }
                files.insert(order_path(kind), order_file(&stems)?);
                if field.is_empty() {
                    files.remove(file);
                    moved.push(file.to_string());
                } else {
                    let (fields, changed) = records.get(files, file)?;
                    take_field(fields, field)?;
                    *changed = true;
                }
            }
            Source::Map { file, field } => {
                let (fields, _) = records.get(files, file)?;
                let Some(map) = fields.get(field).and_then(|raw| serde_json::from_str::<BTreeMap<String, Box<RawValue>>>(raw.get()).ok()) else {
                    if !on_disk(&item_dir(kind)) {
                        left.extend(ids.remove_entry(kind.name));
                    }
                    continue;
                };
                let stems: BTreeSet<String> = map.keys().map(|key| stem_of(key)).collect();
                // Entries without a key, or whose keys share a file, stay in their record.
                if map.is_empty() || map.contains_key("") || stems.len() != map.len() {
                    left.extend(ids.remove_entry(kind.name));
                    continue;
                }
                for (key, item) in map {
                    files.insert(format!("{}{}.json", item_dir(kind), stem_of(&key)), wrap(kind, &key, None, item, &ids)?);
                }
                let (fields, changed) = records.get(files, file)?;
                fields.remove(field);
                *changed = true;
            }
            Source::One { file, field, key } => {
                let (fields, _) = records.get(files, file)?;
                let Some(item) = fields.get(field).filter(|raw| !empty(raw)).cloned() else {
                    if fields.contains_key(field) || !on_disk(&item_dir(kind)) {
                        left.extend(ids.remove_entry(kind.name));
                    }
                    continue;
                };
                files.insert(format!("{}{}.json", item_dir(kind), stem_of(key)), wrap(kind, key, None, item, &ids)?);
                let (fields, changed) = records.get(files, file)?;
                fields.remove(field);
                *changed = true;
            }
        }
    }
    if !left.is_empty() {
        let (index, changed) = records.get(files, INDEX)?;
        index.insert(IDS.into(), to_raw(&left)?);
        *changed = true;
    }
    if let Some(held) = held {
        standards::extract(files, &mut records, held, &mut filed)?;
    }
    if let Some(library) = library {
        records.mark(files, library, filed)?;
    }
    records.write(files)?;
    Ok(moved)
}

/// The fields of the project whose items have other ids in `a` than in `b`: their
/// records are written again, so that the library files name the new ids.
pub(crate) fn fields_with_other_ids(a: &Ids, b: &Ids) -> Vec<&'static str> {
    KINDS
        .iter()
        .filter(|k| a.get(k.name) != b.get(k.name))
        .filter_map(|k| match k.source {
            Source::List { folder, .. } => Some(folder),
            Source::Whole { file, .. } | Source::Map { file, .. } | Source::One { file, .. } => file.strip_prefix("data/").and_then(|f| f.strip_suffix(".json")),
        })
        .collect()
}

/// The record files of `data/` that a folder before layout 11 may hold items of the library in
/// beside their files, where [`restore`] compares them with their files beside a marked index: a
/// write marks the index only if every one the folder has is written with it (or was before).
pub fn record_files() -> BTreeSet<&'static str> {
    KINDS
        .iter()
        .filter_map(|k| match k.source {
            Source::Whole { file, field, .. } if !field.is_empty() => Some(file),
            Source::Map { file, .. } | Source::One { file, .. } => Some(file),
            _ => None,
        })
        .filter(|file| *file != INDEX)
        .collect()
}

/// The library files that replace removed record files of `data/`.
pub fn removals(removed: &BTreeSet<String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for kind in &KINDS {
        if let Source::List { folder, nested, .. } = kind.source {
            let prefix = format!("data/{folder}/");
            for path in removed.iter().filter(|p| p.starts_with(&prefix) && p.ends_with(".json")) {
                out.insert(if *path == format!("{prefix}order.json") { order_path(kind) } else { format!("{}{}.json", item_dir(kind), record_stem(path, folder, nested)) });
            }
        }
    }
    out
}

/// Of the library files that the folder knows, those of items of a whole-file record
/// that `changed` holds (before [`extract`]) or `removed` names (a record without items
/// is not written at all), or of a list kind whose records `changed` or `removed` name
/// (a list is written whole: a file of an older name goes), which the new `files` (after
/// it) no longer hold. `known`: the files the folder knows whose path begins with a text, asked
/// for those kinds only.
pub fn stale(files: &Files, changed: &Files, removed: &BTreeSet<String>, known: impl Fn(&str) -> Vec<String>) -> BTreeSet<String> {
    let named = |name: &String, folder: &str| name.strip_prefix("data/").and_then(|n| n.strip_prefix(folder)).is_some_and(|end| end == ".json" || end.starts_with('/'));
    let written = |folder: &str| changed.keys().chain(removed).any(|name| named(name, folder));
    let forms = KINDS.iter().filter(|k| match k.source {
        Source::Whole { file, .. } | Source::Map { file, .. } | Source::One { file, .. } => changed.contains_key(file) || removed.contains(file),
        Source::List { folder, .. } => written(folder),
    });
    let mut out: BTreeSet<String> = forms
        .flat_map(|k| {
            let order = order_path(k);
            known(&item_dir(k)).into_iter().chain(known(&order).into_iter().filter(move |rel| *rel == order))
        })
        .filter(|rel| !files.contains_key(rel))
        .collect();
    // The index holds all items of the other standards.
    if changed.contains_key(INDEX) {
        out.extend(standards::stale(files, known(&format!("{DIR}/"))));
    }
    out
}

/// The record file `file` and the field `field` of an item as the folder names them: the index is
/// `project.json`, its fields named as the merge driver names them (`project.marking.schemes`).
fn record_names(file: &str, field: &str) -> (String, String) {
    if file == INDEX {
        ("project.json".into(), format!("project.{}", field.replace('/', ".")))
    } else {
        (file.into(), field.into())
    }
}

/// Puts the items of library files (by their path in the folder) into the files of
/// the split format, which `storage::join` reads. Items of the same stem replace
/// those of `data/`; the order of a kind replaces its order.
pub fn restore(files: &mut Files, library: &Files) -> Result<(), String> {
    let mut records = Records::default();
    let mut ids = ids_of(records.get(files, INDEX)?.0.get(IDS).map(|raw| &**raw))?;
    // The version of the library files the index was written with (layout 11 and later).
    let written = files.get(INDEX).map(|index| crate::storage::index_library(index)).transpose()?.unwrap_or_default();
    // The IDs the envelopes name: kind, key, ID and whether the file is that of the key.
    let mut claims: Vec<(&'static str, String, String, bool)> = Vec::new();
    for kind in &KINDS {
        let marked = written >= filed_from(kind);
        let dir = item_dir(kind);
        let mut items: Vec<(String, Envelope)> = Vec::new();
        for (path, content) in library.range(dir.clone()..).take_while(|(p, _)| p.starts_with(&dir)) {
            let invalid = |why: String| tr_fmt!("Not a valid project file: {}", format!("{path}: {why}"));
            let envelope: Envelope = serde_json::from_slice(content).map_err(|e| invalid(e.to_string()))?;
            // A project keeps each part it uses in a file of its own: the variants beside a part would be lost.
            if kind.name == KINDS[0].name && envelope.format == openecraft_parts::variant::FILE_FORMAT {
                return Err(invalid(tr("a part file with variants belongs in a parts folder, not in a project").into()));
            }
            if envelope.format > VERSION {
                return Err(invalid(format!("format {}", envelope.format)));
            }
            items.push((item_stem(path, kind).to_string(), envelope));
        }
        for (stem, envelope) in &items {
            // The key the item holds, else the one its envelope names (an entry of a map), or the
            // key of the one item; the file of the key is that of the item, a copy has another.
            let (key, own) = match kind.source {
                Source::List { key, .. } | Source::Whole { key, .. } => {
                    let key = Head::of(&envelope.item).text(key).unwrap_or_else(|| envelope.key.clone());
                    let own = envelope.key == key;
                    (key, own)
                }
                Source::Map { .. } => (envelope.key.clone(), *stem == stem_of(&envelope.key)),
                Source::One { key, .. } => (key.to_string(), *stem == stem_of(key)),
            };
            // A derived ID is that of an item without one; that of the key a file names, of a copied
            // file; the one item of a kind has the derived ID only (`Project::ONE_ITEM_KINDS`).
            if !matches!(kind.source, Source::One { .. }) && !envelope.id.is_empty() && !key.is_empty() && envelope.id != derived_id(kind, &key) && envelope.id != derived_id(kind, &envelope.key) {
                claims.push((kind.name, key, envelope.id.clone(), own));
            }
        }
        let order: Option<Vec<String>> = match library.get(&order_path(kind)) {
            Some(content) => Some(serde_json::from_slice(content).map_err(|e| tr_fmt!("Not a valid project file: {}", format!("{}: {e}", order_path(kind))))?),
            None => None,
        };
        match kind.source {
            Source::List { folder, .. } => {
                let folder = format!("data/{folder}");
                for (stem, envelope) in items {
                    files.insert(list_path(&folder, &stem, true), canonical(&envelope.item)?);
                }
                if let Some(mut stems) = order {
                    stems.retain(|stem| files.contains_key(&list_path(&folder, stem, true)));
                    files.insert(format!("{folder}/order.json"), canonical(&stems)?);
                }
            }
            Source::Whole { file, field, key } => {
                if items.is_empty() {
                    continue;
                }
                let order = order.unwrap_or_default();
                let rank = |stem: &str| order.iter().position(|s| s == stem).unwrap_or(usize::MAX);
                items.sort_by_key(|(stem, _)| rank(stem));
                let mut list: Vec<&RawValue> = items.iter().map(|(_, envelope)| &*envelope.item).collect();
                // Items the record still holds (a merge with a branch of an older layout) whose key
                // has no file stay, after those of the files; the next save moves them. One the
                // record holds otherwise than the file of its key is a conflict the user resolves.
                let held: Option<Vec<Box<RawValue>>> = if field.is_empty() {
                    files.get(file).and_then(|content| serde_json::from_slice(content).ok())
                } else {
                    field_of(&records.get(files, file)?.0, field)?.and_then(|raw| serde_json::from_str(raw.get()).ok())
                };
                let own: BTreeMap<Option<String>, (&str, &RawValue)> = items.iter().map(|(stem, envelope)| (Head::of(&envelope.item).text(key), (stem.as_str(), &*envelope.item))).collect();
                let held = held.unwrap_or_default();
                // Only a record of keys this version would have moved, beside an index this version
                // wrote, can be a merge leftover; otherwise the record is that of a save that stopped
                // after the library files (an upgrade, a repeated key resolved), and the files win.
                let stems: BTreeSet<Option<String>> = held.iter().map(|item| Head::of(item).text(key).filter(|k| !k.is_empty()).map(|k| stem_of(&k))).collect();
                // A record kept as a whole file (the page templates) is removed after the index is
                // written: one beside a marked index is that of an interrupted save as well.
                let leftover = marked && !field.is_empty() && !stems.contains(&None) && stems.len() == held.len();
                for item in &held {
                    let at = Head::of(item).text(key);
                    match own.get(&at) {
                        None => list.push(item),
                        Some((_, filed)) if !leftover || same_item(kind, filed, item)? => {}
                        Some((stem, _)) => {
                            let at = at.unwrap_or_default();
                            let (file, field) = record_names(file, field);
                            return Err(tr_fmt!("Not a valid project file: {}", format!("{file}: {field}[{at}] differs from {dir}{stem}.json")));
                        }
                    }
                }
                if field.is_empty() {
                    files.insert(file.into(), canonical(&list)?);
                    continue;
                }
                let (fields, changed) = records.get(files, file)?;
                set_field(fields, field, to_raw(&list)?)?;
                *changed = true;
            }
            Source::Map { file, field } => {
                if items.is_empty() {
                    continue;
                }
                // The file of its key last: it wins over a copy that names the same key.
                items.sort_by_key(|(stem, envelope)| *stem == stem_of(&envelope.key));
                let (fields, changed) = records.get(files, file)?;
                // Entries the record still holds (a merge with a branch of an older layout) whose
                // key has no file stay; the next save moves them. One the record holds otherwise
                // than the file of its key is a conflict the user resolves.
                let mut map: BTreeMap<String, Box<RawValue>> = fields.get(field).and_then(|raw| serde_json::from_str(raw.get()).ok()).unwrap_or_default();
                let own: BTreeMap<&str, (&str, &RawValue)> = items.iter().map(|(stem, envelope)| (envelope.key.as_str(), (stem.as_str(), &*envelope.item))).collect();
                // As for a list: only beside an index this version wrote, keys it would have moved.
                let leftover = marked && !map.contains_key("") && map.keys().map(|key| stem_of(key)).collect::<BTreeSet<_>>().len() == map.len();
                for (at, item) in map.iter().filter(|_| leftover) {
                    if let Some((stem, filed)) = own.get(at.as_str()) {
                        if !same_item(kind, filed, item)? {
                            let (file, field) = record_names(file, field);
                            return Err(tr_fmt!("Not a valid project file: {}", format!("{file}: {field}/{at} differs from {dir}{stem}.json")));
                        }
                    }
                }
                map.extend(items.iter().map(|(_, envelope)| (envelope.key.clone(), envelope.item.clone())));
                fields.insert(field.into(), to_raw(&map)?);
                *changed = true;
            }
            Source::One { file, field, key } => {
                // The file of the key, else the first.
                let Some((stem, envelope)) = items.iter().find(|(stem, _)| *stem == stem_of(key)).or(items.first()) else { continue };
                let (fields, changed) = records.get(files, file)?;
                // A value the record still holds (a merge with a branch of an older layout): what it
                // holds beyond the file is taken (the entries of a dictionary); a value both hold
                // differently is a conflict the user resolves, beside a marked index only (as for a
                // list: otherwise the record may be that of an interrupted save, and the file wins).
                let item = match fields.get(field).filter(|raw| !empty(raw)) {
                    Some(held) => {
                        let mut value: Value = serde_json::from_str(envelope.item.get()).map_err(|e| e.to_string())?;
                        let held: Value = serde_json::from_str(held.get()).map_err(|e| e.to_string())?;
                        overlay(&mut value, held, "", marked).map_err(|at| {
                            let (file, field) = record_names(file, &format!("{field}{at}"));
                            tr_fmt!("Not a valid project file: {}", format!("{file}: {field} differs from {dir}{stem}.json"))
                        })?;
                        to_raw(&value)?
                    }
                    None => envelope.item.clone(),
                };
                fields.insert(field.into(), item);
                *changed = true;
            }
        }
    }
    standards::restore(files, library, &mut records)?;
    // An ID two files name (a copy, a merge) stays with the file of its key, else with the first.
    claims.sort_by_key(|claim| !claim.3);
    let mut taken: BTreeSet<String> = ids.values().flat_map(|ids| ids.values().cloned()).collect();
    for (kind, key, id, _) in claims {
        if taken.insert(id.clone()) {
            ids.entry(kind.to_string()).or_default().insert(key, id);
        }
    }
    if !ids.is_empty() && files.contains_key(INDEX) {
        let (index, changed) = records.get(files, INDEX)?;
        index.insert(IDS.into(), to_raw(&ids)?);
        *changed = true;
    }
    records.write(files)
}

/// A library item of the project with the hash it has in its file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    /// `general`, or the standard of the project that holds it.
    pub standard: String,
    pub kind: String,
    pub key: String,
    pub id: String,
    /// [`item_hash`] of its content.
    pub hash: String,
}

/// An entry of a library kind that is not listed: its key is empty (`empty_key`), another
/// entry of its kind has the same key (`repeated_key`), or another entry's key gives the same
/// file name (`same_file`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub standard: String,
    pub kind: String,
    pub key: String,
    pub reason: &'static str,
}

impl Item {
    /// The item as the messages and tools name it: `title_block:Client`, one of a standard other than General
    /// `acme:title_block:Client`.
    pub fn title(&self) -> String {
        let name = format!("{}:{}", self.kind, self.key);
        if self.standard == STANDARD { name } else { format!("{}:{name}", self.standard) }
    }
}

/// The library items of a project and the entries left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Items {
    pub items: Vec<Item>,
    pub skipped: Vec<Skipped>,
}

/// The content hash of an item: BLAKE3 (64 hex digits) of the `item` of its file in normal
/// form: no blanks, the keys of every object sorted by their UTF-8 bytes, strings escaped as
/// `serde_json` writes them (`\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, the other control
/// characters as lower-case `\u00xx`, every other character as UTF-8). Numbers: an integer of
/// 64 bits as its digits, exactly; a whole float within 2^53 as an integer (`60.0` as `60`, as
/// `storage::canonical` writes it), but -0.0 as `-0.0`; every other float in its shortest
/// round-trip form as serde_json 1.0.154 writes it (zmij): with a decimal point for a leading
/// digit from 10^-5 to 10^15 (`0.00001`, `0.1`), else with an exponent that has its sign and
/// no leading zeros (`1e-7`, `1e+21`, `1.5e+300`). The envelope (ID, kind, key, name) is not
/// hashed; where the item holds its name, a rename changes the hash.
pub fn item_hash(item: &Value) -> String {
    let mut normal = String::new();
    normal_form(item, &mut normal);
    crate::storage::stamps::hash(normal.as_bytes())
}

fn normal_form(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut fields: Vec<(&String, &Value)> = map.iter().collect();
            fields.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            out.push('{');
            for (i, (key, value)) in fields.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::from(key.as_str()).to_string());
                out.push(':');
                normal_form(value, out);
            }
            out.push('}');
        }
        Value::Array(list) => {
            out.push('[');
            for (i, value) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                normal_form(value, out);
            }
            out.push(']');
        }
        Value::Number(n) => match n.as_f64().filter(|_| n.is_f64()).and_then(crate::storage::canonical::whole) {
            Some(whole) => out.push_str(&whole.to_string()),
            None => out.push_str(&n.to_string()),
        },
        other => out.push_str(&other.to_string()),
    }
}

/// The item the library file `rel` of any standard holds (`content`), with its hash: none for an order file,
/// one that is no envelope or whose key is empty (such an entry is not listed by [`items_of`] either).
pub fn item_of_file(rel: &str, content: &[u8]) -> Option<Item> {
    let standard = standard_of(rel)?;
    // An order file is the only library file directly in the folder of the standard.
    if rel.matches('/').count() < 3 {
        return None;
    }
    let envelope: Envelope<Value> = serde_json::from_slice(content).ok()?;
    if envelope.key.is_empty() || !KINDS.iter().any(|k| k.name == envelope.kind) {
        return None;
    }
    Some(Item { standard: standard.into(), hash: item_hash(&envelope.item), kind: envelope.kind, key: envelope.key, id: envelope.id })
}

/// The library items of the project with their hashes, from the files a project folder
/// writes for it ([`extract`]), so that a hash equals that of the item in its file. A repeated
/// key or a shared file name keeps the whole kind in its record, and so does an empty key in
/// the kinds kept in one record (all but parts and symbols, which write an entry with an empty
/// key to a file of its own); the entries of such a record are hashed alike, as their own file
/// would hold them. The entries whose key is empty, repeated or gives the file name of another
/// entry are not listed but named in [`Items::skipped`].
pub fn items(prj: &Project) -> Result<Items, String> {
    items_of(&files(prj)?)
}

/// The files a project folder writes for the library kinds of the project: its library files
/// ([`extract`]) and the records that keep entries in them.
pub fn files(prj: &Project) -> Result<Files, String> {
    let mut files = crate::storage::split_only(prj, &record_fields())?;
    extract(&mut files)?;
    Ok(files)
}

/// The names of the library kinds.
pub fn kinds() -> Vec<&'static str> {
    KINDS.iter().map(|k| k.name).collect()
}

/// The fields of the project whose records hold the library kinds (beside the index, which
/// holds the layers and the plot style table).
pub(crate) fn record_fields() -> Vec<&'static str> {
    let mut fields: Vec<&'static str> = KINDS
        .iter()
        .filter_map(|k| match k.source {
            Source::List { folder, .. } => Some(folder),
            Source::Whole { file, .. } | Source::Map { file, .. } | Source::One { file, .. } => file.strip_prefix("data/").and_then(|f| f.strip_suffix(".json")),
        })
        .collect();
    fields.sort_unstable();
    fields.dedup();
    fields
}

/// The items of the library files among `files` and of the entries of the library kinds that
/// stay in their records, by kind (in the order of the kinds), then by path and record order.
pub fn items_of(files: &Files) -> Result<Items, String> {
    let invalid = |path: &str, e: serde_json::Error| tr_fmt!("Not a valid project file: {}", format!("{path}: {e}"));
    let mut records = Records::default();
    let ids = ids_of(records.get(files, INDEX)?.0.get(IDS).map(|raw| &**raw))?;
    let mut out = Items::default();
    for kind in &KINDS {
        let dir = item_dir(kind);
        for (path, content) in files.range(dir.clone()..).take_while(|(p, _)| p.starts_with(&dir)) {
            let envelope: Envelope<Value> = serde_json::from_slice(content).map_err(|e| invalid(path, e))?;
            // A list kind writes an entry whose key is empty to a file of its own.
            if envelope.key.is_empty() {
                out.skipped.push(Skipped { standard: STANDARD.into(), kind: kind.name.into(), key: envelope.key, reason: "empty_key" });
                continue;
            }
            out.items.push(Item { standard: STANDARD.into(), kind: kind.name.into(), hash: item_hash(&envelope.item), key: envelope.key, id: envelope.id });
        }
        let keyed = |list: Vec<Value>, key: &str| -> Vec<(String, Value)> { list.into_iter().map(|item| (item.get(key).and_then(Value::as_str).unwrap_or_default().to_string(), item)).collect() };
        // The entries the record holds, with their keys (none: empty).
        let held: Vec<(String, Value)> = match kind.source {
            Source::List { folder, key, .. } => {
                let whole = format!("data/{folder}.json");
                let mut list: Vec<Value> = match files.get(&whole) {
                    Some(content) => serde_json::from_slice(content).map_err(|e| invalid(&whole, e))?,
                    None => Vec::new(),
                };
                // A record [`extract`] left in its folder: one without a key.
                let prefix = format!("data/{folder}/");
                for (path, content) in files.range(prefix.clone()..).take_while(|(p, _)| p.starts_with(&prefix)) {
                    if path.ends_with(".json") && *path != format!("{prefix}order.json") {
                        list.push(serde_json::from_slice(content).map_err(|e| invalid(path, e))?);
                    }
                }
                keyed(list, key)
            }
            Source::Whole { file, field, key } => {
                let list = if field.is_empty() {
                    files.get(file).map(|content| serde_json::from_slice::<Value>(content)).transpose().map_err(|e| invalid(file, e))?
                } else {
                    // A nested field (`marking/schemes`) as `extract` reads it.
                    field_of(&records.get(files, file)?.0, field)?.map(|raw| serde_json::from_str::<Value>(raw.get())).transpose().map_err(|e| invalid(file, e))?
                };
                match list {
                    Some(Value::Array(list)) => keyed(list, key),
                    _ => Vec::new(),
                }
            }
            Source::Map { file, field } => match records.get(files, file)?.0.get(field).map(|raw| serde_json::from_str::<Value>(raw.get())).transpose().map_err(|e| invalid(file, e))? {
                Some(Value::Object(map)) => map.into_iter().collect(),
                _ => Vec::new(),
            },
            Source::One { .. } => Vec::new(),
        };
        list_held(STANDARD, kind, &held, &|key| ids.get(kind.name).and_then(|ids| ids.get(key)).cloned(), &mut out);
    }
    standards::items(files, &mut records, &mut out)?;
    Ok(out)
}

/// Lists the entries `held` (key and content) a record holds of `kind` of `standard`, their own IDs by `id_of`; one
/// whose key is empty, repeated or gives the file name of another is left out and named.
fn list_held(standard: &str, kind: &Kind, held: &[(String, Value)], id_of: &dyn Fn(&str) -> Option<String>, out: &mut Items) {
    let stem = |key: &str| match kind.source {
        Source::List { nested: true, .. } => part_file::stem(key),
        _ => stem_of(key),
    };
    // Each key and file name counted once, so that a long list stays linear.
    let stems: Vec<String> = held.iter().map(|(key, _)| stem(key)).collect();
    let mut keys: HashMap<&str, usize> = HashMap::new();
    let mut files_of: HashMap<&str, usize> = HashMap::new();
    for ((key, _), stem) in held.iter().zip(&stems) {
        *keys.entry(key.as_str()).or_default() += 1;
        *files_of.entry(stem.as_str()).or_default() += 1;
    }
    for ((key, item), stem) in held.iter().zip(&stems) {
        let reason = if key.is_empty() {
            Some("empty_key")
        } else if keys[key.as_str()] > 1 {
            Some("repeated_key")
        } else if files_of[stem.as_str()] > 1 {
            Some("same_file")
        } else {
            None
        };
        match reason {
            Some(reason) => out.skipped.push(Skipped { standard: standard.into(), kind: kind.name.into(), key: key.clone(), reason }),
            None => {
                let own = (kind.name == "check_scheme" && standard == STANDARD).then(|| item.get("id").and_then(Value::as_str)).flatten().filter(|id| !id.is_empty()).map(String::from);
                let id = own.or_else(|| id_of(key)).unwrap_or_else(|| Project::derived_standard_library_id(standard, kind.name, key));
                out.items.push(Item { standard: standard.into(), kind: kind.name.into(), key: key.clone(), id, hash: item_hash(item) });
            }
        }
    }
}

/// The project with its library files changed by `change` (the files by their path in the
/// folder, as a project folder writes them: [`extract`]), read back as an open reads them
/// ([`restore`]) into the kinds `kinds` (names of [`kinds`], those of another standard by [`kind_in`]) with their IDs; everything else of
/// `prj` stays as it is. A library sync takes items this way (`store::library_sync`).
pub fn with_files(prj: &Project, kinds: &BTreeSet<String>, change: impl FnOnce(&mut Files) -> Result<(), String>) -> Result<Project, String> {
    // The pages hold no library items: they are left out of the round trip.
    let bare = Project { pages: Default::default(), ..prj.clone() };
    let mut files = crate::storage::split(&bare)?;
    extract(&mut files)?;
    let mut library: Files = Files::new();
    for path in files.keys().filter(|p| standard_of(p).is_some()).cloned().collect::<Vec<_>>() {
        library.extend(files.remove_entry(&path));
    }
    change(&mut library)?;
    restore(&mut files, &library)?;
    let (read, _) = crate::storage::join(&files)?;
    let mut out = prj.clone();
    for kind in kinds {
        take_kind(&mut out, &read, kind);
    }
    // Symbols a file of an older version holds without the prefix of user symbols, as when a project is opened.
    out.repair_dxf_keys();
    Ok(out)
}

/// Puts the items of `kind` and their IDs of `from` into `out`.
pub(crate) fn take_kind(out: &mut Project, from: &Project, kind: &str) {
    if let Some((standard, kind)) = kind.split_once('/') {
        return out.standards.take(standard, kind, &from.standards);
    }
    match kind {
        "part" => out.parts = from.parts.clone(),
        "symbol" => out.symbols = from.symbols.clone(),
        "title_block" => out.forms.title_blocks = from.forms.title_blocks.clone(),
        "plot_frame" => out.forms.frames = from.forms.frames.clone(),
        "macro" => out.layout.macros = from.layout.macros.clone(),
        "report_scheme" => out.forms.schemes = from.forms.schemes.clone(),
        "property_scheme" => out.property_db.schemes = from.property_db.schemes.clone(),
        "function_definition" => out.property_db.functions = from.property_db.functions.clone(),
        "property" => out.property_db.properties = from.property_db.properties.clone(),
        "table" => out.property_db.replacements = from.property_db.replacements.clone(),
        "page_template" => out.page_templates = from.page_templates.clone(),
        "layer" => out.layers = from.layers.clone(),
        "report_form" => out.forms.reports = from.forms.reports.clone(),
        "rule_set" => out.electrical.rule_sets = from.electrical.rule_sets.clone(),
        "plot_style_table" => out.plot_table = from.plot_table.clone(),
        "dictionary" => {
            // A machine-made mark stays only with a translation the library left as it was.
            let before = std::mem::replace(&mut out.languages.dictionary, from.languages.dictionary.clone());
            let (dict, machine) = (&out.languages.dictionary, &mut out.languages.machine);
            machine.retain(|line, langs| {
                langs.retain(|l| before.get(line).and_then(|t| t.get(l)) == dict.get(line).and_then(|t| t.get(l)));
                !langs.is_empty()
            });
        }
        "labeling_scheme" => out.marking.schemes = from.marking.schemes.clone(),
        "page_type" => out.page_types = from.page_types.clone(),
        "report_definition" => out.forms.report_defs = from.forms.report_defs.clone(),
        "check_scheme" => out.check_settings.schemes = from.check_settings.schemes.clone(),
        "view_definition" => out.forms.view_defs = from.forms.view_defs.clone(),
        "revision_style" => out.revision_marking.styles = from.revision_marking.styles.clone(),
        "import_scheme" => out.integration.import_schemes = from.integration.import_schemes.clone(),
        "export_profile" => out.integration.export_profiles = from.integration.export_profiles.clone(),
        "revision_index_scheme" => out.revision_marking.index_schemes = from.revision_marking.index_schemes.clone(),
        "segment_definition" => out.preplanning.definitions = from.preplanning.definitions.clone(),
        "script" => out.scripts = from.scripts.clone(),
        "numbering_scheme" => out.numbering_schemes = from.numbering_schemes.clone(),
        "comparison_scheme" => out.comparison_schemes = from.comparison_schemes.clone(),
        "component_class" => out.component_classes = from.component_classes.clone(),
        "workflow_bundle" => out.scheme_bundles.bundles = from.scheme_bundles.bundles.clone(),
        "macro_update_scheme" => out.macro_update_schemes = from.macro_update_schemes.clone(),
        "member_numbering" => out.member_numberings = from.member_numberings.clone(),
        "designation_scheme" => out.designation_schemes = from.designation_schemes.clone(),
        "parts_import_scheme" => out.parts_import_schemes = from.parts_import_schemes.clone(),
        _ => {
            debug_assert!(false, "a library sync does not take the kind {kind}");
            return;
        }
    }
    match from.library_ids.get(kind) {
        Some(ids) => _ = out.library_ids.insert(kind.to_string(), ids.clone()),
        None => _ = out.library_ids.remove(kind),
    }
}

/// The files of the project as a folder of layout 8 (split layout 5) held them: the library
/// file of a part named as its record file of split layout 5, without its folder.
#[cfg(test)]
pub(crate) fn layout_8_files(prj: &Project) -> Files {
    let mut files = crate::storage::layout_5_files(prj);
    extract_kinds(&mut files, &KINDS[..FIRST_KINDS], |_| true, None, None).unwrap();
    let dir = item_dir(&KINDS[0]);
    let nested: Vec<String> = files.keys().filter(|p| p.strip_prefix(dir.as_str()).is_some_and(|rest| rest.contains('/'))).cloned().collect();
    for path in nested {
        let content = files.remove(&path).unwrap();
        files.insert(format!("{dir}{}.json", stem_of_path(&path)), content);
    }
    files
}

/// The shipped symbol file of `symbol` (roadmap 3.32, prepared by `symlib::shipped_symbol`): the file a project
/// folder writes for it, in the standard `standard` with the ID of a shipped symbol of it (that of a project file
/// for `iec` and `general`, unless the other of the two draws the key too). The path below the shipped library folder
/// (`iec/symbol/<stem>.json`) and the bytes.
pub fn shipped_symbol_file(symbol: &crate::model::symlib::UserSymbol, standard: &str) -> Result<(String, Vec<u8>), String> {
    if !(standard.starts_with(|c: char| c.is_ascii_lowercase()) && standard.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')) {
        return Err(tr_fmt!("{} is no name of a standard: lowercase letters, digits and _", standard));
    }
    let mut alone = Project::default();
    alone.symbols.push(symbol.clone());
    let files = files(&alone)?;
    let kind = KINDS.iter().find(|k| k.name == "symbol").expect("symbol kind");
    let dir = item_dir(kind);
    let (path, bytes) = files.iter().find(|(path, _)| path.starts_with(&dir)).ok_or_else(|| tr_fmt!("No symbol {} in the project", symbol.key))?;
    let mut envelope: Envelope = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if !crate::model::symlib::shipped_file_has_project_id(standard, &symbol.key) {
        envelope.id = Project::derived_standard_library_id(standard, kind.name, &symbol.key);
    }
    envelope.standard = standard.to_string();
    Ok((format!("{standard}/{}/{}", kind.name, &path[dir.len()..]), canonical(&envelope)?))
}

/// The files of the project as a folder of layout 9 held them: the forms of the report kinds, the
/// rule sets, the plot style table, the dictionary and the labeling schemes in their records,
/// without IDs.
#[cfg(test)]
pub(crate) fn layout_9_files(prj: &Project) -> Files {
    let mut files = crate::storage::split(prj).unwrap();
    extract_kinds(&mut files, &KINDS[..FIRST_KINDS], |_| true, None, None).unwrap();
    crate::storage::to_layout_8(&mut files, prj);
    files
}

/// The files of the project as a folder of layout 10 held them: the labeling schemes in the
/// marking settings of the index, without IDs.
#[cfg(test)]
pub(crate) fn layout_10_files(prj: &Project) -> Files {
    let mut files = crate::storage::split(prj).unwrap();
    extract_kinds(&mut files, &KINDS[..LAYOUT_10_KINDS], |_| true, None, None).unwrap();
    crate::storage::to_layout_8(&mut files, prj);
    files
}

/// The files of the project as a folder of layout 12 held them (one of layout 11 without its page
/// types): the report definitions in `data/forms.json`, without IDs, the index of library version 1.
#[cfg(test)]
pub(crate) fn layout_12_files(prj: &Project) -> Files {
    let mut files = crate::storage::split(prj).unwrap();
    extract_kinds(&mut files, &KINDS[..LAYOUT_12_KINDS], |_| true, Some(1), None).unwrap();
    crate::storage::to_layout_8(&mut files, prj);
    files
}

/// The files of the project as a folder of layout 19 held them: the import schemes and export
/// profiles in the integration of the index, without IDs.
#[cfg(test)]
pub(crate) fn layout_19_files(prj: &Project) -> Files {
    let mut files = crate::storage::split(prj).unwrap();
    extract_kinds(&mut files, &KINDS[..LAYOUT_19_KINDS], |_| true, Some(INDEX_LIBRARY), None).unwrap();
    crate::storage::to_layout_8(&mut files, prj);
    files
}

#[cfg(test)]
mod tests;
