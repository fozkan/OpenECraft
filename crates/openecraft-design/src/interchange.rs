//! Imports into the open project (roadmap 3.22, `docs/architecture/storage.md`,
//! "Interchange"): an importer reads a file into [`Incoming`] records and never writes;
//! [`propose`] matches each record to an object of the project, first by the foreign key
//! of the system, then by its key (the device tag), else it is new, and lists what an
//! import would change ([`Proposal`]); [`apply`] makes the change, which the caller
//! records as one step. A record that matches more than one object, or whose tag or
//! foreign ID another record of the file names already, is listed as ambiguous, never
//! guessed. An [`ImportScheme`] of the project says which columns of the file hold the
//! tag, the ID and the fields ([`map`], [`propose_with`]) and what happens to a device of
//! the system the file no longer names: it stays, is listed, or is proposed for deletion.
//! Without one an object the file does not name stays.

use crate::charset::Charset;
use crate::model::integration::{ExportProfile, ImportScheme, Missing};
use openecraft_base::params::{Args, Param};
use serde_json::{Map, Value};
use crate::model::{DeviceData, Project};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub use openecraft_base::import_conversion::Conversion;

pub mod left_out;

/// The fields of a device record an import sets.
pub const DEVICE_FIELDS: [&str; 2] = ["description", "part"];

/// What an importer read: the records of one system.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Incoming {
    /// The system the foreign IDs belong to, e.g. `erp` or `eplan`.
    pub system: String,
    pub records: Vec<Record>,
    /// What the file holds and the import does not take, one sentence each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

/// One object of the file. Only devices are matched ([`propose`]): `key` is the device tag.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub kind: Kind,
    /// The ID of the object in the other system; empty when the file has none.
    #[serde(default)]
    pub foreign: String,
    pub key: String,
    /// Field values by name ([`DEVICE_FIELDS`]); other names are listed as ignored.
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    /// Every column of the record as the file names it, for an [`ImportScheme`]; empty:
    /// the scheme reads `key` as the column `tag`, `foreign` as `id` and the fields.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub source: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Device,
    /// A part of the project, by part number (ERP, PDM, PLM).
    Part,
    /// The position of a device in the panel layout, by device tag.
    Placement,
    /// A routed wire, by its two ends.
    Wire,
    /// A page, by its full name.
    Document,
    /// A symbol definition of the project, by name.
    Symbol,
    Project,
    /// A station of the PLC hardware, by name.
    PlcStation,
    /// A bus system of the PLC hardware, by name.
    PlcNetwork,
    /// A PLC card, by device tag.
    PlcModule,
    /// A line of the project texts with its translations, by the line; the fields are the language codes.
    Text,
}

/// What an import would do with one record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Add,
    Change,
    Unchanged,
    /// The record matches no object in one way: listed, not imported.
    Ambiguous,
    /// A device of the system the file no longer names, listed (scheme rule `mark`, or
    /// `delete` for a device used beside the device list).
    Missing,
    /// A device of the system the file no longer names, deleted when the row is chosen.
    Delete,
}

/// How a record found its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Matched {
    ForeignKey,
    Key,
}

/// A field whose value an import changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: String,
    pub old: String,
    pub new: String,
    /// The value changed in the project too since the last exchange.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conflict: bool,
}

/// One row of a proposal: a record of the file and what happens to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub kind: Kind,
    pub key: String,
    pub foreign: String,
    pub action: Action,
    /// The object the record matched (hidden id); `None` for a new or ambiguous one.
    pub object: Option<u64>,
    pub matched: Option<Matched>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<FieldChange>,
    /// Why the row is ambiguous, or what a symbol is, for the user.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// The record gives its foreign key to the object (new, or found by key).
    pub records_key: bool,
}

impl Row {
    /// Whether applying the row changes the project; a value that is a conflict stays.
    pub fn changes_anything(&self) -> bool {
        self.records_key
            || match self.action {
                Action::Add | Action::Delete => true,
                Action::Change => self.changes.is_empty() || self.changes.iter().any(|c| !c.conflict),
                Action::Unchanged | Action::Ambiguous | Action::Missing => false,
            }
    }
}

/// What an import would change, row by row; [`apply`] makes it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub system: String,
    pub rows: Vec<Row>,
    /// Field names of the file the import does not set.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub ignored: BTreeSet<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// What to know about the import beside its rows, in sentences (not what it leaves out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// The import scheme it was made with; empty: none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scheme: String,
    /// What the scheme found of its columns in the file, and the columns it does not read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<ColumnStatus>,
    /// The import is applied as a whole: its rows cannot be chosen one by one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// The keys of the rows ticked when the preview shows the file; empty: all but the deletions.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub ticked: BTreeSet<String>,
    /// The definitions the rows of symbols add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<crate::symlib::UserSymbol>,
}

/// A column of the file as an [`ImportScheme`] sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnStatus {
    pub column: String,
    /// What the column fills: a field, `tag` or `id`; empty for an ignored column.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub field: String,
    pub status: Status,
    /// Why the conversion of an [`Status::Invalid`] column cannot be applied.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Found,
    /// The scheme names the column, the file has none of that name.
    Missing,
    /// The file has the column, the scheme does not read it.
    Ignored,
    /// The conversion of the column cannot be read or fails on a value of the file
    /// ([`ColumnStatus::error`] says why): the column is not imported.
    Invalid,
}

impl Proposal {
    pub fn count(&self, action: Action) -> usize {
        self.rows.iter().filter(|r| r.action == action).count()
    }

    /// Whether applying it changes the project.
    pub fn changes_anything(&self) -> bool {
        self.rows.iter().any(Row::changes_anything)
    }

    /// The number of values changed on both sides since the last exchange.
    pub fn conflicts(&self) -> usize {
        self.rows.iter().flat_map(|r| &r.changes).filter(|c| c.conflict).count()
    }

    /// The values changed on both sides are taken from the file too.
    pub fn overwrite_conflicts(&mut self) {
        for c in self.rows.iter_mut().flat_map(|r| &mut r.changes) {
            c.conflict = false;
        }
    }

    /// The proposal with only the rows of the given device tags, the user's choice in a
    /// preview; ambiguous rows are left out, they change nothing anyway.
    pub fn only(&self, keys: &BTreeSet<String>) -> Proposal {
        let rows = self.rows.iter().filter(|r| !matches!(r.action, Action::Ambiguous | Action::Missing) && keys.contains(&r.key)).cloned().collect();
        Proposal { rows, ..self.clone() }
    }
}

/// Reads a device list (CSV, separated by `;` or `,`, the first line naming the columns):
/// `tag` (or `BMK`), `id` (the foreign ID, may be missing), the [`DEVICE_FIELDS`] and other
/// columns, which [`propose`] lists as ignored. Column names are matched without case.
/// Every column is kept as the file names it ([`Record::source`]), so that an
/// [`ImportScheme`] can read a file whose columns have other names.
pub fn device_csv(text: &str, system: &str) -> Result<Incoming, String> {
    let mut rows = openecraft_parts::parse_csv(text.trim_start_matches('\u{feff}')).into_iter();
    let names: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.trim().to_string()).collect();
    let header: Vec<String> = names.iter().map(|h| h.to_lowercase()).collect();
    let column = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let (tag, id) = (column(&["tag", "bmk"]), column(&["id"]));
    let records = rows
        .filter(|row| row.iter().any(|c| !c.trim().is_empty()))
        .map(|row| {
            let cell = |i: usize| row.get(i).map_or("", |c| c.trim()).to_string();
            let fields = header.iter().enumerate().filter(|(i, h)| Some(*i) != tag && Some(*i) != id && !h.is_empty()).map(|(i, h)| (h.clone(), cell(i))).collect();
            let source = names.iter().enumerate().filter(|(_, n)| !n.is_empty()).map(|(i, n)| (n.clone(), cell(i))).collect();
            Record { kind: Kind::Device, foreign: id.map(cell).unwrap_or_default(), key: tag.map(cell).unwrap_or_default(), fields, source }
        })
        .collect();
    Ok(Incoming { system: system.to_string(), records, left_out: Vec::new() })
}

/// The devices of the project as a device list (`tag;id;description;part`, the columns
/// [`device_csv`] reads): the ID is the key of `system`, or the GUID of the device for
/// OpenECraft's own system ([`OWN`], also when `system` is empty; none in a project without
/// an ID), so that the list can be edited elsewhere and imported again by it.
pub fn device_list_csv(prj: &Project, system: &str) -> String {
    let system = Some(system.trim()).filter(|s| !s.is_empty()).unwrap_or(OWN);
    let esc = |s: &str| if s.contains([';', '"', '\n', '\r', ',']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    // Every device, also one drawn without data of its own (no row in `devices`).
    let mut tags: Vec<&str> = prj.device_tags().into_iter().collect();
    tags.sort_by(|a, b| crate::model::natural_cmp(a, b));
    let mut out = String::from("tag;id;description;part\n");
    for tag in tags {
        let d = prj.devices.get(tag);
        let id = prj.device_id(tag).map(|id| if system == OWN { if prj.info.id.is_empty() { String::new() } else { prj.guid(id) } } else { prj.foreign_keys.foreign(system, id).unwrap_or_default().to_string() }).unwrap_or_default();
        out.push_str(&[esc(tag), esc(&id), esc(&device_field(d, "description")), esc(&device_field(d, "part"))].join(";"));
        out.push('\n');
    }
    out
}

/// Converts a value of the file by the conversion `expr`, an expression of the format language
/// over `value` (or the steps of older versions, see [`Conversion`]). An empty value stays empty.
pub fn convert(value: &str, expr: &str) -> Result<String, String> {
    Conversion::parse(expr)?.apply(value)
}

/// The columns of a scheme: the tag, the ID (none: the file has none) and each field.
fn columns_of(scheme: &ImportScheme) -> impl Iterator<Item = (&str, &crate::model::integration::ColumnMap)> {
    std::iter::once(("tag", &scheme.key)).chain((!scheme.id.is_empty()).then_some(("id", &scheme.id))).chain(scheme.fields.iter().map(|f| (f.field.as_str(), &f.from)))
}

/// Why a scheme cannot be saved: no name, no tag column, an unknown field, or a conversion that
/// cannot be read.
pub fn check_scheme(s: &ImportScheme) -> Result<(), String> {
    check_columns(s)?;
    for (_, c) in columns_of(s) {
        Conversion::parse(&c.convert).map_err(|e| openecraft_i18n::tr_fmt!("Conversion of the column {}: {}", c.column.trim(), e))?;
    }
    Ok(())
}

/// Why a scheme cannot be used: no name, no tag column, an unknown field.
fn check_columns(s: &ImportScheme) -> Result<(), String> {
    if s.name.trim().is_empty() {
        return Err(openecraft_i18n::tr("An import scheme needs a name").to_string());
    }
    if s.key.is_empty() {
        return Err(openecraft_i18n::tr("An import scheme needs the column of the device tag").to_string());
    }
    if let Some(f) = s.fields.iter().find(|f| !DEVICE_FIELDS.contains(&f.field.as_str())) {
        return Err(openecraft_i18n::tr_fmt!("Unknown field: {}", f.field));
    }
    Ok(())
}

/// Adds the import scheme to the project, or replaces the one of its name; fields without a
/// column are left out, conversion steps of older versions become expressions.
pub fn put_scheme(prj: &mut Project, mut scheme: ImportScheme) -> Result<(), String> {
    scheme.fields.retain(|f| !f.from.is_empty());
    for c in std::iter::once(&mut scheme.key).chain([&mut scheme.id]).chain(scheme.fields.iter_mut().map(|f| &mut f.from)) {
        if let Some(expr) = openecraft_base::import_conversion::upgrade(&c.convert) {
            c.convert = expr;
        }
    }
    check_scheme(&scheme)?;
    prj.refuse_shadowed("import_scheme", &scheme.name)?;
    let schemes = &mut prj.integration.import_schemes;
    match schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(old) => *old = scheme,
        None => schemes.push(scheme),
    }
    Ok(())
}

/// Removes the import scheme of the name from the project's own; whether there was one. Refused for one a standard
/// shadows.
pub fn remove_scheme(prj: &mut Project, name: &str) -> Result<bool, String> {
    prj.refuse_shadowed("import_scheme", name)?;
    if prj.scheme_bundles.import == prj.library_id("import_scheme", name) {
        prj.scheme_bundles.import.clear();
    }
    let before = prj.integration.import_schemes.len();
    prj.integration.import_schemes.retain(|s| s.name != name);
    prj.drop_general_pin("import_scheme", name);
    Ok(prj.integration.import_schemes.len() != before)
}

/// The import schemes of the project, as its standards have them.
pub fn schemes(prj: &Project) -> Vec<&ImportScheme> {
    prj.resolved_items("import_scheme", |s| s.import_scheme)
}

/// The import scheme of the name, as the standards of the project have it.
pub fn scheme<'a>(prj: &'a Project, name: &str) -> Result<&'a ImportScheme, String> {
    prj.library_import_scheme(name).ok_or_else(|| openecraft_i18n::tr_fmt!("No import scheme named {}", name))
}

/// The options of an export profile that say something when they are empty: the built-in revision style, the last released
/// revision and all pages.
const EMPTY_COUNTS: [&str; 3] = ["style", "since", "page"];

/// Adds the export profile to the project, or replaces the one of its name; options
/// without a value are dropped, except those of [`EMPTY_COUNTS`].
pub fn put_profile(prj: &mut Project, mut profile: ExportProfile) -> Result<(), String> {
    profile.name = profile.name.trim().to_string();
    profile.options.retain(|k, v| {
        if v.trim().is_empty() {
            v.clear();
        }
        !v.is_empty() || EMPTY_COUNTS.contains(&k.as_str())
    });
    if profile.name.is_empty() {
        return Err(openecraft_i18n::tr("An export profile needs a name").to_string());
    }
    if profile.exporter.trim().is_empty() {
        return Err(openecraft_i18n::tr("An export profile needs an export").to_string());
    }
    if profile.options.contains_key("password") {
        return Err(openecraft_i18n::tr("An export profile cannot keep a password: everyone who opens the project could read it").to_string());
    }
    if let Some(c) = &profile.charset {
        if !c.extra.contains(c.replacement) {
            return Err(openecraft_i18n::tr_fmt!("The replacement {} must be one of the accepted characters", c.replacement));
        }
    }
    prj.refuse_shadowed("export_profile", &profile.name)?;
    let profiles = &mut prj.integration.export_profiles;
    match profiles.iter_mut().find(|p| p.name == profile.name) {
        Some(old) => *old = profile,
        None => profiles.push(profile),
    }
    Ok(())
}

/// Removes the export profile of the name from the project's own; whether there was one. Refused for one a standard
/// shadows.
pub fn remove_profile(prj: &mut Project, name: &str) -> Result<bool, String> {
    prj.refuse_shadowed("export_profile", name)?;
    let before = prj.integration.export_profiles.len();
    prj.integration.export_profiles.retain(|p| p.name != name);
    prj.drop_general_pin("export_profile", name);
    Ok(prj.integration.export_profiles.len() != before)
}

/// The export profiles of the project, as its standards have them.
pub fn profiles(prj: &Project) -> Vec<&ExportProfile> {
    prj.resolved_items("export_profile", |s| s.export_profile)
}

/// The export profile of the name, as the standards of the project have it.
pub fn profile<'a>(prj: &'a Project, name: &str) -> Result<&'a ExportProfile, String> {
    prj.library_export_profile(name).ok_or_else(|| openecraft_i18n::tr_fmt!("No export profile named {}", name))
}

/// The arguments an exporter with the parameters `params` gets from a profile: its
/// options, read as the kinds of the parameters, and its characters as `charset`.
pub fn profile_args(profile: &ExportProfile, params: &[Param]) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for (k, v) in &profile.options {
        let p = params.iter().find(|p| p.name == k.as_str()).ok_or_else(|| openecraft_i18n::tr_fmt!("Unknown parameter: {}", k))?;
        // All pages: what the export does without the parameter.
        if k == "page" && v.is_empty() {
            continue;
        }
        let value = p.kind.parse(v).ok_or_else(|| openecraft_i18n::tr_fmt!("Parameter {} has the wrong type", k))?;
        out.insert(k.clone(), value);
    }
    if let Some(c) = &profile.charset {
        out.insert(CHARSET.into(), serde_json::to_value(c).map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// The argument of an exporter with the characters its target accepts (from a profile).
pub const CHARSET: &str = "charset";

/// The characters an exporter writes names in: those of the argument `charset` (a
/// profile), otherwise `default`.
pub fn charset_of(a: &Args, default: Charset) -> Charset {
    a.value(CHARSET).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or(default)
}

/// The columns of the file as it names them, sorted.
pub fn file_columns(incoming: &Incoming) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in &incoming.records {
        let names: Vec<&String> = if r.source.is_empty() { r.fields.keys().collect() } else { r.source.keys().collect() };
        for n in names {
            if !out.iter().any(|c| c.eq_ignore_ascii_case(n.trim())) {
                out.push(n.trim().to_string());
            }
        }
    }
    out
}

/// The records of `incoming` read by `scheme`: tag, ID and fields from the columns it names,
/// converted; and what it found of its columns in the file. A column is matched without case.
/// A field whose conversion cannot be read or fails on a value is left out and
/// [`Status::Invalid`]; such a conversion of the tag or the ID is an error.
pub fn map(incoming: &Incoming, scheme: &ImportScheme) -> Result<(Incoming, Vec<ColumnStatus>), String> {
    // The conversions of a large file run on all threads.
    map_on(incoming, scheme, if incoming.records.len() < 1000 { 1 } else { openecraft_base::parallel::threads() })
}

/// [`map`] on at most `threads` threads.
fn map_on(incoming: &Incoming, scheme: &ImportScheme, threads: usize) -> Result<(Incoming, Vec<ColumnStatus>), String> {
    check_columns(scheme)?;
    let source = |r: &Record| -> BTreeMap<String, String> {
        if !r.source.is_empty() {
            return r.source.iter().map(|(k, v)| (k.trim().to_lowercase(), v.clone())).collect();
        }
        let mut s: BTreeMap<String, String> = r.fields.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect();
        s.insert("tag".into(), r.key.clone());
        s.insert("id".into(), r.foreign.clone());
        s
    };
    let file = file_columns(incoming);
    let wanted: Vec<(&str, &crate::model::integration::ColumnMap)> = columns_of(scheme).collect();
    let has = |c: &str| incoming.records.iter().any(|r| source(r).contains_key(&c.trim().to_lowercase()));
    // Each conversion read once, its column in lower case.
    let read: Vec<(String, Result<Conversion, String>)> = wanted.iter().map(|(_, c)| (c.column.trim().to_lowercase(), Conversion::parse(&c.convert))).collect();
    let mut columns: Vec<ColumnStatus> = wanted
        .iter()
        .zip(&read)
        .map(|((field, c), (_, conversion))| {
            let (status, error) = match conversion {
                _ if !has(&c.column) => (Status::Missing, String::new()),
                Err(e) => (Status::Invalid, e.clone()),
                Ok(_) => (Status::Found, String::new()),
            };
            ColumnStatus { column: c.column.trim().to_string(), field: field.to_string(), status, error }
        })
        .collect();
    if !incoming.records.is_empty() && !has(&scheme.key.column) {
        return Err(openecraft_i18n::tr_fmt!("The file has no column {}", scheme.key.column.trim()));
    }
    // The tag and the ID: a conversion that cannot be read stops the import.
    let keys = if scheme.id.is_empty() { 1 } else { 2 };
    let named = |i: usize, e: &str| openecraft_i18n::tr_fmt!("Conversion of the column {}: {}", wanted[i].1.column.trim(), e);
    if let Some((i, e)) = read[..keys].iter().enumerate().find_map(|(i, (_, c))| c.as_ref().err().map(|e| (i, e))) {
        return Err(named(i, e));
    }
    columns.extend(file.iter().filter(|c| !wanted.iter().any(|(_, w)| w.column.trim().eq_ignore_ascii_case(c))).map(|c| ColumnStatus { column: c.clone(), field: String::new(), status: Status::Ignored, error: String::new() }));
    let value = |s: &BTreeMap<String, String>, i: usize| -> Result<String, String> {
        let (column, conversion) = &read[i];
        let Ok(conversion) = conversion else { return Ok(String::new()) };
        conversion.apply(s.get(column).map_or("", String::as_str))
    };
    let found: Vec<bool> = columns.iter().map(|c| c.status == Status::Found).collect();
    // A record and the fields whose conversion failed on it.
    let one = |r: &Record| -> (Result<Record, String>, Vec<(usize, String)>) {
        let s = source(r);
        let (mut fields, mut failed) = (BTreeMap::new(), Vec::new());
        for (i, f) in scheme.fields.iter().enumerate().map(|(i, f)| (i + keys, f)) {
            if !found[i] || !s.contains_key(&read[i].0) {
                continue;
            }
            match value(&s, i) {
                Ok(v) => {
                    fields.insert(f.field.clone(), v);
                }
                Err(e) => failed.push((i, e)),
            }
        }
        let record = (|| {
            let foreign = if keys == 1 { String::new() } else { value(&s, 1).map_err(|e| named(1, &e))? };
            Ok(Record { kind: r.kind, foreign, key: value(&s, 0).map_err(|e| named(0, &e))?, fields, source: BTreeMap::new() })
        })();
        (record, failed)
    };
    let mut records = Vec::with_capacity(incoming.records.len());
    for (record, failed) in openecraft_base::parallel::par_map_n(&incoming.records, threads, one) {
        for (i, e) in failed {
            if columns[i].status == Status::Found {
                (columns[i].status, columns[i].error) = (Status::Invalid, e);
            }
        }
        records.push(record?);
    }
    // A field that failed on a value is left out of the records before it too.
    let failed: BTreeSet<&str> = scheme.fields.iter().enumerate().filter(|(i, _)| columns[i + keys].status == Status::Invalid).map(|(_, f)| f.field.as_str()).collect();
    if !failed.is_empty() {
        for r in &mut records {
            r.fields.retain(|k, _| !failed.contains(k.as_str()));
        }
    }
    let system = if scheme.system.trim().is_empty() { incoming.system.clone() } else { scheme.system.trim().to_string() };
    Ok((Incoming { system, records, left_out: incoming.left_out.clone() }, columns))
}

/// The value of a field of a device row.
fn device_field(d: Option<&DeviceData>, field: &str) -> String {
    let Some(d) = d else { return String::new() };
    match field {
        "description" => d.description.clone(),
        "part" => d.first_part().map(|p| p.number.clone()).unwrap_or_else(|| d.part.clone()),
        _ => String::new(),
    }
}

/// What importing `incoming` into `prj` would do.
pub fn propose(prj: &Project, incoming: &Incoming) -> Result<Proposal, String> {
    propose_with(prj, incoming, None)
}

/// What importing `incoming` into `prj` read by `scheme` ([`map`]) would do, with the rows of
/// the devices of the system the file no longer names that its rule asks for.
pub fn propose_with(prj: &Project, incoming: &Incoming, scheme: Option<&ImportScheme>) -> Result<Proposal, String> {
    let Some(scheme) = scheme else {
        if !incoming.records.is_empty() && incoming.records.iter().all(|r| r.key.trim().is_empty()) {
            return Err(openecraft_i18n::tr_fmt!("The file has no column {}", "tag"));
        }
        return propose_records(prj, incoming);
    };
    let (mapped, columns) = map(incoming, scheme)?;
    let mut out = propose_records(prj, &mapped)?;
    out.scheme = scheme.name.clone();
    out.columns = columns;
    if scheme.missing != Missing::Leave {
        missing_rows(prj, &mapped, scheme.missing, &mut out);
    }
    Ok(out)
}

/// The rows of the devices with a key of the system that no record of the file names.
fn missing_rows(prj: &Project, incoming: &Incoming, rule: Missing, out: &mut Proposal) {
    let named: BTreeSet<u64> = out.rows.iter().filter_map(|r| r.object).collect();
    let foreigns: BTreeSet<&str> = incoming.records.iter().map(|r| r.foreign.trim()).collect();
    let tags: BTreeSet<&str> = incoming.records.iter().map(|r| r.key.trim()).collect();
    let tag_of: std::collections::HashMap<u64, &str> = prj.names.iter().map(|(t, id)| (*id, t.as_str())).collect();
    let used = used_beside_device_list(prj);
    // OpenECraft's own IDs are stored nowhere: every device of a project with an ID has one.
    let keys: Vec<(String, u64)> = if out.system != OWN {
        prj.foreign_keys.of_system(&out.system).map(|k| (k.foreign.to_string(), k.object)).collect()
    } else if prj.info.id.is_empty() {
        Vec::new()
    } else {
        prj.names.values().map(|id| (prj.guid(*id), *id)).collect()
    };
    for (foreign, object) in &keys {
        let (foreign, object) = (foreign.as_str(), *object);
        let Some(tag) = tag_of.get(&object).copied() else { continue };
        if named.contains(&object) || foreigns.contains(foreign) || tags.contains(tag) || !prj.devices.contains_key(tag) {
            continue;
        }
        let (action, reason) = match rule {
            Missing::Delete if used.contains(tag) => (Action::Missing, openecraft_i18n::tr("Not in the file; it is used on pages or in the layout, so it is not deleted").to_string()),
            Missing::Delete => (Action::Delete, openecraft_i18n::tr("Not in the file").to_string()),
            _ => (Action::Missing, openecraft_i18n::tr("Not in the file").to_string()),
        };
        out.rows.push(Row { kind: Kind::Device, key: tag.to_string(), foreign: foreign.to_string(), action, object: Some(object), matched: Some(Matched::ForeignKey), changes: Vec::new(), reason, records_key: false });
    }
}

/// The device tags used beside the device list: on pages, in the layout (also as owner), as
/// terminal strips, plugs, PLC cards, in harnesses, at field accessories and in inactive options
/// (the holders `Project::bind_devices` binds). Deleting the row of such a device deletes nothing.
fn used_beside_device_list(prj: &Project) -> BTreeSet<&str> {
    let off = prj.switched_off().flat_map(|item| item.symbols()).map(|s| s.tag.as_str());
    let harnesses = prj.harnesses.iter().flat_map(|h| {
        let ends = h.connections.iter().flatten().map(|e| crate::model::device_ref::point_tag(e.as_str()));
        ends.chain(h.nodes.iter().flat_map(|n| n.connectors.iter().map(|c| c.as_str()))).chain(h.ends.iter().map(|e| e.device.as_str()))
    });
    let layout = prj.layout.enclosures.iter().flat_map(|e| e.items.iter().flat_map(|i| [i.tag.as_str(), i.owner_device.as_str()]).chain([e.device_tag.as_str(), e.owner_device.as_str()]));
    prj.pages
        .iter()
        .flat_map(|pg| pg.symbols.iter())
        .map(|s| s.tag.as_str())
        .chain(prj.strips.keys().chain(prj.plugs.keys()).chain(prj.plc_cards.keys()).map(String::as_str))
        .chain(layout)
        .chain(harnesses)
        .chain(prj.field.accessories.iter().map(|a| a.at.as_str()))
        .chain(off)
        .collect()
}

/// The system of OpenECraft's own IDs: the GUIDs of the objects of a project
/// ([`Project::guid`]); an import by them finds the object itself and records no key.
pub const OWN: &str = "openecraft";

fn propose_records(prj: &Project, incoming: &Incoming) -> Result<Proposal, String> {
    let system = incoming.system.trim();
    if system.is_empty() {
        return Err(openecraft_i18n::tr_fmt!("Missing parameter: {}", "system"));
    }
    let keys = &prj.foreign_keys;
    let mut out = Proposal { system: system.to_string(), left_out: incoming.left_out.clone(), ..Default::default() };
    let mut tags: BTreeSet<&str> = BTreeSet::new();
    let mut foreigns: BTreeSet<&str> = BTreeSet::new();
    let tag_of: std::collections::HashMap<u64, &str> = prj.names.iter().map(|(t, id)| (*id, t.as_str())).collect();
    for r in &incoming.records {
        let (key, foreign) = (r.key.trim(), r.foreign.trim());
        if r.kind == Kind::Device {
            out.ignored.extend(r.fields.keys().filter(|f| !DEVICE_FIELDS.contains(&f.as_str())).cloned());
        }
        let mut row = Row { kind: r.kind, key: key.to_string(), foreign: foreign.to_string(), action: Action::Ambiguous, object: None, matched: None, changes: Vec::new(), reason: String::new(), records_key: false };
        // OpenECraft's own IDs (an export of this project edited elsewhere) name the object itself.
        let by_foreign = match foreign {
            "" => None,
            f if system == OWN => openecraft_model::objectid::object_of_guid(&prj.info.id, f),
            f => keys.object(system, f),
        };
        let by_key = if key.is_empty() { None } else { prj.device_id(key) };
        let ambiguous = |row: &mut Row, reason: String| {
            row.reason = reason;
            row.object = None;
            row.action = Action::Ambiguous;
        };
        if r.kind != Kind::Device {
            ambiguous(&mut row, openecraft_i18n::tr("The record is no device: this import only takes devices").to_string());
        } else if key.is_empty() {
            ambiguous(&mut row, openecraft_i18n::tr("The record names no device tag").to_string());
        } else if !tags.insert(key) {
            ambiguous(&mut row, openecraft_i18n::tr_fmt!("The file names the device {} more than once", key));
        } else if !foreign.is_empty() && !foreigns.insert(foreign) {
            // One ID on two tags: the second would take the key of the first.
            ambiguous(&mut row, openecraft_i18n::tr_fmt!("The file names the ID {} more than once", foreign));
        } else {
            match (by_foreign, by_key) {
                // The foreign key names a device that now has another tag: a rename is not guessed.
                (Some(a), b) if b != Some(a) && tag_of.contains_key(&a) => {
                    ambiguous(&mut row, openecraft_i18n::tr_fmt!("The ID {} belongs to the device {} in the project", foreign, tag_of[&a]));
                }
                (Some(a), _) if tag_of.contains_key(&a) => {
                    row.object = Some(a);
                    row.matched = Some(Matched::ForeignKey);
                }
                // A key of a deleted object: the object was deleted here.
                (Some(_), _) => ambiguous(&mut row, openecraft_i18n::tr_fmt!("The device with the ID {} was deleted in the project", foreign)),
                (None, _) if system == OWN && !foreign.is_empty() => ambiguous(&mut row, openecraft_i18n::tr_fmt!("{} is no ID of this project", foreign)),
                (None, Some(b)) => match keys.foreign(system, b) {
                    Some(other) if !foreign.is_empty() => ambiguous(&mut row, openecraft_i18n::tr_fmt!("The device {} has the ID {} of this system already", key, other)),
                    _ => {
                        row.object = Some(b);
                        row.matched = Some(Matched::Key);
                        row.records_key = !foreign.is_empty();
                    }
                },
                (None, None) => {
                    row.action = Action::Add;
                    row.records_key = !foreign.is_empty();
                }
            }
        }
        if row.object.is_some() {
            row.action = Action::Unchanged;
        }
        if row.action != Action::Ambiguous {
            let now = row.object.map(|_| key).and_then(|t| prj.devices.get(t));
            for f in DEVICE_FIELDS {
                if let Some(new) = r.fields.get(f).map(|v| v.trim()) {
                    let old = device_field(now, f);
                    // An empty value keeps the filled one.
                    if !new.is_empty() && new != old {
                        row.changes.push(FieldChange { field: f.to_string(), old, new: new.to_string(), conflict: false });
                    }
                }
            }
            if row.object.is_some() {
                row.action = if row.changes.is_empty() { Action::Unchanged } else { Action::Change };
            }
        }
        out.rows.push(row);
    }
    Ok(out)
}

/// Makes the change of `proposal` (from [`propose`] on this project): new devices, changed
/// fields, the foreign keys of the rows that record one and the deleted devices (their
/// foreign key stays, so that a later import says the device was deleted here). Ambiguous
/// and missing rows change nothing.
pub fn apply(prj: &mut Project, proposal: &Proposal) {
    for row in proposal.rows.iter().filter(|r| r.action == Action::Delete) {
        prj.devices.remove(&row.key);
    }
    // An unchanged row adds no empty data to a device drawn without any.
    for row in proposal.rows.iter().filter(|r| matches!(r.action, Action::Add | Action::Change)) {
        let d = prj.devices.entry(row.key.clone()).or_default();
        for c in &row.changes {
            match c.field.as_str() {
                "description" => d.description = c.new.clone(),
                "part" => d.set_first_part(&c.new),
                _ => {}
            }
        }
    }
    prj.sync_device_ids();
    for row in proposal.rows.iter().filter(|r| r.records_key && proposal.system != OWN && matches!(r.action, Action::Add | Action::Change | Action::Unchanged)) {
        if let Some(id) = prj.device_id(&row.key) {
            prj.foreign_keys.put(&proposal.system, &row.foreign, Some(id));
        }
    }
}

#[cfg(test)]
mod tests;
