//! The project as a set of files (path → content): the split format for version
//! control. A folder with these files, an archive of them and the single project
//! file hold the same project; [`split`] and [`join`] convert between them.
//!
//! ```text
//! project.oecp                  index: layout version, page order, small settings
//! pages/<page id>.json          one file per page: what checks, reports and connections read
//! pages/<page id>.graphics.json what is only drawn, if the page has any ([`graphics`])
//! data/<field>/<x>/<key>.json   one file per record (devices, symbols, …),
//!                               in 16 folders (`x`) so that none grows too large
//! data/parts/<prefix>/<rest>.json one file per part, named by its number ([`part_file`])
//! data/<kind>/<c>.<a>-<b>.json  records keyed by id, 16 per file by the counter of their
//!                               id (cables, harnesses, the tables by device: [`Rule::Group`]); a large record
//!                               has a file of its own, `data/<kind>/<c>.<n>.json`
//! data/<field>/order.json       order of the records of a list
//! data/<field>.json             project-wide data kept in one file
//! data/clients/<number>.json    one file per client number (`crate::working_copy`)
//! files/<sha256>.<ext>          embedded documents and images as plain files
//! ```
//!
//! Every JSON file is written by [`canonical`]: one property per line. The files of a
//! project depend only on its content: splitting an unchanged project gives the same
//! bytes. A list whose records have no
//! unique key is kept in one file, and embedded files that cannot be decoded stay in
//! the JSON, so every project can be stored.
//!
//! Saving a large project again and again must not cost what the whole project
//! costs: [`split_since`] writes only the pages and data that differ from the
//! project saved before.

pub mod canonical;
pub mod file_check;
pub mod folder;
pub mod graphics;
pub mod indexes;
pub mod library;
pub mod merge;
pub mod part_file;
pub mod schema;
pub mod sections;
pub mod snapshots;
pub mod stamps;

pub use canonical::canonical;

use crate::archive::{self, Conversion};
use crate::document::{base64_encode, Document};
use crate::fsys::{self, FileSystem};
use crate::model::document::{with_reader, with_writer};
use crate::model::structure_refs::{self, Rows};
use crate::model::{FileFormat, Page, Project};
use crate::objectid;
use graphics::Graphics;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::Shared;
use serde::ser::{Impossible, SerializeMap, SerializeStruct};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

/// Files of a project by their path (`/` separated, relative to the project folder).
pub type Files = BTreeMap<String, Vec<u8>>;

pub const INDEX_EXT: &str = "oecp";
/// Path of the index in [`Files`]; a project folder names it after the project.
pub const INDEX: &str = "project.oecp";
/// Version of the file layout.
/// 2: the client table in `data/clients/`, no id counter in the files of a working copy
/// (roadmap 3.28).
/// 3: the files written by [`canonical`], one property per line (plan 3.25); the
/// one-line files of layouts 1 and 2 are read as before.
/// 4: the graphics of a page in a file of its own ([`graphics`]); a page file of layout 3
/// holds the whole page and is read as before.
/// 5: cables and harnesses in group files by id ([`Rule::Group`]); their record files of
/// layout 4 and before are read as before.
/// 6: one file per part named by its number, `data/parts/<prefix>/<rest>.json`
/// ([`Rule::Part`], [`part_file`]); the part files of layout 5 and before are read as before.
/// 7: the property values of an object as one JSON object keyed by property id, in a record
/// per object in group files by its id (`data/property_rows/0.256-511.json`, [`ROWS`]); the
/// property rows of the index of layout 6 and before are read as before.
/// 8: the foreign keys of each system in a file of their own, `data/foreign_keys/<x>/<system>~<hash>.json`
/// ([`Rule::Map`]); those in the index of layout 7 and before are read as before.
/// 9: the maps keyed by device or route name it by the ids of the devices and cables (roadmap 2.2b
/// PR 5d): the rows of the tables by device under `~17` (their files named by it, [`BY_DEVICE`]),
/// the layings of the routes under `~17:A1|~23:B2` or `~9`, the fluid links under `~17`; the keys by
/// text of layout 8 and before are read as before. The kinds of the records of plugins in a file and
/// each record in one of its own (roadmap 2.47), added before the layout was released.
/// 10: the rows of the tables by device in group files by the id of their device ([`Rule::Group`],
/// [`BY_DEVICE`], plan 3.25 PR 5): `data/devices/0.16-31.json` keyed `client.counter`, a large row in a
/// file of its own; a row keyed by text (a device without an id) keeps a file of its own named by the
/// text. The files of a row each of layout 9 and before are read as before.
pub const LAYOUT: u32 = 10;
/// The layout that put the graphics of a page in a file of its own.
const GRAPHICS_LAYOUT: u32 = 4;
/// The layout that put records in group files by id.
const GROUP_LAYOUT: u32 = 5;
/// The layout that named the file of a part by its number.
const PART_LAYOUT: u32 = 6;
/// The layout that put the property values of an object in a record of its own.
const ROWS_LAYOUT: u32 = 7;
/// The field of the property rows ([`crate::model::prop_rows`]): in the split files a record per
/// object, `{"id": <object>, "values": {"<property>": <value>, "<property>[<index>]": <value>}}`,
/// in group files by the id of the object ([`Rule::Group`]), without an order file.
const ROWS: &str = "property_rows";
/// The rows that are no value of an object as [`ROWS`] writes it (a record of a newer version,
/// an object id `client.counter` does not hold): in the index as they were read.
const ROWS_REST: &str = "property_rows_rest";
/// The layout that put the foreign keys of each system in a file of their own.
const KEYS_LAYOUT: u32 = 8;
/// The layout that put the rows of the tables by device in group files.
const DEVICE_GROUP_LAYOUT: u32 = 10;
/// The field of the foreign keys (`Project::foreign_keys`).
const KEYS: &str = "foreign_keys";
/// Records of a kind per group file: an aligned range of the counter of their ids.
pub const GROUP: u64 = 16;
/// Records of the property values ([`ROWS`]) per group file: they are small, and a file read or
/// written costs more than its bytes.
const ROWS_GROUP: u64 = 256;
/// A record whose canonical file is larger than this leaves its group for a file of its own ...
pub const ALONE_ABOVE: usize = 64 * 1024;
/// ... and goes back below this: no file changes for a record that only grows and shrinks a
/// little at the limit.
pub const BACK_BELOW: usize = 48 * 1024;

pub(crate) const PAGES: &str = "pages";
/// The folder of the part files and the field that names them.
pub(crate) const PARTS: &str = "data/parts";
const PARTS_FOLDER: &str = "data/parts/";
const PART_KEY: &str = "number";
/// The id counter of the project (`Project::next_id`): in the files of client 0 only.
const NEXT_ID: &str = "next_id";
pub(crate) const NEXT_ID_FILE: &str = "data/next_id.json";
const ORDER: &str = "order";
/// Folder of the embedded files of the split format, named by their hash.
pub const EMBEDDED: &str = "files/";
/// Prefix of [`Document::data`] that names a file instead of holding its content
/// (base64 has no colon).
pub(crate) const FILE_REF: &str = "file:";

type Raw = Box<RawValue>;
type Fields = BTreeMap<String, Raw>;

/// How a field of the project is stored; fields without a rule stay in the index.
#[derive(Debug, PartialEq)]
enum Rule {
    /// A map: one file per entry.
    Map,
    /// A list: one file per record, named by this field of the record.
    List(&'static str),
    /// One file.
    Whole,
    /// A list: one file per record named by this number of the record, sorted by it.
    Numbered(&'static str),
    /// A list of records with an `id`: [`GROUP`] records per file, a JSON object keyed by
    /// the id (`client.counter`), the file named by the range of the counter
    /// (`data/cables/0.16-31.json`); a large record has a file of its own named by its id
    /// (`data/cables/0.52.json`). The order of the list is a file of its own.
    Group,
    /// The parts: one file per part, `data/parts/<prefix>/<rest>.json` by its `number`
    /// ([`part_file::stem`]), the order of the list a file of its own naming them by the stem.
    Part,
}

/// The fields of the tables by device ([`crate::model::ByDevice`]): their keys are the ids of the
/// devices (`~17`, layout 9), their rows in group files by that id (layout 10, [`split_by_device`]):
/// a map, not a list, so without an order file.
pub const BY_DEVICE: [&str; 4] = ["devices", "strips", "plugs", "plc_cards"];

/// The rules are part of the layout: a version that does not know a rule reads the
/// project without that field and removes its files with the next save. Whoever
/// changes them (a field gets files of its own, or loses them) raises [`LAYOUT`];
/// a test holds the rules of each layout.
const RULES: &[(&str, Rule)] = &[
    ("baselines", Rule::List("name")),
    ("cables", Rule::Group),
    ("clients", Rule::Numbered("number")),
    ("configuration", Rule::Whole),
    ("devices", Rule::Group),
    ("electrical", Rule::Whole),
    ("field", Rule::Whole),
    (KEYS, Rule::Map),
    ("forms", Rule::Whole),
    ("harnesses", Rule::Group),
    ("import_sources", Rule::Map),
    ("languages", Rule::Whole),
    ("layout", Rule::Whole),
    ("mounting_marks", Rule::Whole),
    // Changes with every new object: kept out of the index.
    ("next_id", Rule::Whole),
    ("page_templates", Rule::Whole),
    ("parts", Rule::Part),
    ("pct_loops", Rule::Whole),
    ("plc", Rule::Whole),
    ("plc_cards", Rule::Group),
    ("plugs", Rule::Group),
    ("preplanning", Rule::Whole),
    ("property_db", Rule::Whole),
    (ROWS, Rule::Group),
    ("record_kinds", Rule::Whole),
    ("records", Rule::Map),
    ("report_blocks", Rule::Whole),
    ("review", Rule::Whole),
    ("revisions", Rule::Whole),
    ("strips", Rule::Group),
    ("structures", Rule::Whole),
    ("symbols", Rule::List("key")),
    ("wiring_marks", Rule::Whole),
];

/// The fields with a rule that are the same in both projects. Their names are those
/// of [`RULES`] (a test compares them).
fn same_fields(a: &Project, b: &Project) -> Vec<&'static str> {
    macro_rules! same {
        ($($field:ident),*) => {{
            let mut same = Vec::new();
            $(if a.$field == b.$field {
                same.push(stringify!($field));
            })*
            same
        }};
    }
    same!(
        baselines, cables, clients, configuration, devices, electrical, field, foreign_keys, forms, harnesses, import_sources, languages, layout, mounting_marks, next_id, page_templates, parts, pct_loops, plc, plc_cards, plugs,
        preplanning, property_db, property_rows, record_kinds, records, report_blocks, review, revisions, strips, structures, symbols, wiring_marks
    )
}

/// The fields with a rule that differ between the projects (their files differ).
pub fn other_fields(a: &Project, b: &Project) -> Vec<&'static str> {
    let same = same_fields(a, b);
    RULES.iter().map(|(field, _)| *field).filter(|field| !same.contains(field)).collect()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Index {
    layout: u32,
    /// The version of the library files of a project folder ([`library::INDEX_LIBRARY`]); none in a
    /// split project and in a folder before layout 11.
    #[serde(skip_serializing_if = "is_zero")]
    library: u32,
    /// The keys of the items of a traced kind that a project folder holds as library files, by kind
    /// (`library::Kind::traced`): the merge driver tells by them a branch that moved items out of
    /// their record from one that removed them (`merge::lost_schemes`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    filed: Filed,
    /// Page files in the order of the pages.
    pages: Vec<String>,
    project: Fields,
}

/// The keys of the items of a kind held as library files, by kind.
pub(crate) type Filed = BTreeMap<String, BTreeSet<String>>;

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The version of the library files the index `content` names (none: 0).
pub(crate) fn index_library(content: &[u8]) -> Result<u32, String> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Named {
        library: u32,
    }
    serde_json::from_slice::<Named>(content).map(|named| named.library).map_err(|e| e.to_string())
}

/// The index `content` with the version `library` of the library files the folder had before (0: none):
/// it does not claim that every record was written without the items of the kinds filed since
/// (`library::restore`).
pub(crate) fn index_unmarked(content: &[u8], library: u32) -> Result<Vec<u8>, String> {
    let mut index: Index = serde_json::from_slice(content).map_err(|e| e.to_string())?;
    index.library = library;
    canonical(&index)
}

/// The fields of the project that the index `content` holds, read without writing it again.
pub(crate) fn index_fields(content: &[u8]) -> Result<BTreeMap<String, Raw>, String> {
    serde_json::from_slice::<Index>(content).map(|index| index.project).map_err(|e| e.to_string())
}

/// The page files the index `content` names, in its order.
pub(crate) fn index_pages(content: &[u8]) -> Result<Vec<String>, String> {
    let index: Index = serde_json::from_slice(content).map_err(|e| e.to_string())?;
    Ok(index.pages.iter().map(|stem| list_path(PAGES, stem, false)).collect())
}

/// The index `content` without the page files `gone`; none when it names none of them.
pub(crate) fn index_without(content: &[u8], gone: &BTreeSet<String>) -> Result<Option<Vec<u8>>, String> {
    let mut index: Index = serde_json::from_slice(content).map_err(|e| e.to_string())?;
    let named = index.pages.len();
    index.pages.retain(|stem| !gone.contains(&list_path(PAGES, stem, false)));
    if index.pages.len() == named {
        return Ok(None);
    }
    canonical(&index).map(Some)
}

/// The group file of the record that `name` holds alone ([`alone_path`]); none for another file.
pub(crate) fn group_of_alone(name: &str) -> Option<String> {
    let (folder, file) = name.rsplit_once('/')?;
    Some(group_path(folder, parse_id_key(file.strip_suffix(".json")?)?))
}

/// The files [`split_since`] left out: they are as the project before has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pages: BTreeSet<String>,
    fields: Vec<&'static str>,
    /// The device rows split alone ([`Scope::devices`]) with those of their group files: their ids and the
    /// files that may hold them; those of the other rows were left out.
    devices: Option<(BTreeSet<u64>, BTreeSet<String>)>,
    /// Embedded files: those of the pages and data left out are not known.
    embedded: bool,
}

impl Kept {
    /// The file was left out: it is unchanged, or an embedded file that may still
    /// be in use.
    pub fn covers(&self, name: &str) -> bool {
        (self.embedded && name.starts_with(EMBEDDED))
            || self.pages.contains(name)
            || name.strip_prefix("data/").is_some_and(|rest| self.fields.iter().any(|f| rest.strip_prefix(f).is_some_and(|end| end == ".json" || end.starts_with('/'))))
            || self.devices.as_ref().is_some_and(|(_, files)| name.starts_with("data/devices/") && !files.contains(name))
    }
}

/// Whether the files of a store are not those this version writes for `base`: their layout is older
/// (one line, defaults written out), their format is older (the identifiers are texts), or the rows
/// in `structures` (the file of the store, if any) are not the rows of `base` (loading joined a row
/// away, gave ids), or a row of a device name is not ([`joined_names`]). The first commit against such a base writes every file again
/// ([`split_since_as`] with `upgrade`). A store whose files cannot be read counts as stale.
pub fn pages_stale(index: Option<&[u8]>, structures: Option<&[u8]>, base: &Project) -> bool {
    older(index) || parks_options(index) || other_rows(structures, base) || joined_names(index, base)
}

/// Whether the index holds a row of a device name that `base`, read from it, joined into another one of
/// the same name ([`Project::resolve_names`]), or a row a merge kept for the files that name it: files may
/// name a device or cable by an id the next index has no row of.
fn joined_names(index: Option<&[u8]>, base: &Project) -> bool {
    use crate::model::names::{Kind, ObjectName, Texts};
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Head {
        project: HeadProject,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadProject {
        names: Vec<ObjectName>,
    }
    let Some(head) = index.and_then(|bytes| serde_json::from_slice::<Head>(bytes).ok()) else { return false };
    let mut other = head.project.names.iter().filter(|n| n.removed || (n.kind == Kind::Device && base.names.tag_of(n.id).is_none())).peekable();
    if other.peek().is_none() {
        return false;
    }
    let texts = Texts::of(&base.structures);
    other.any(|n| n.removed || base.names.contains_key(&n.tag(&texts)))
}

/// Whether the index holds content parked in the model options, as versions before roadmap 2.23
/// wrote it: reading put it on its pages, whose files are to be written with the index then.
fn parks_options(index: Option<&[u8]>) -> bool {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Head {
        project: HeadProject,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadProject {
        model_options: HeadOptions,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadOptions {
        options: Vec<HeadOption>,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadOption {
        parked: Vec<serde::de::IgnoredAny>,
    }
    let head = index.and_then(|bytes| serde_json::from_slice::<Head>(bytes).ok());
    head.is_some_and(|h| h.project.model_options.options.iter().any(|o| !o.parked.is_empty()))
}

/// Whether the rows in `structures` (the file of a store, if any) are not the rows of `base`.
fn other_rows(structures: Option<&[u8]>, base: &Project) -> bool {
    let stored = structures.and_then(|bytes| serde_json::from_slice::<crate::model::structure::Structures>(bytes).ok()).map(|s| s.segments);
    stored.unwrap_or_default() != base.complete().structures.segments
}

/// Whether the files of a store differ from those this version writes for `base` (the project
/// read from them) in their form only: an older layout of this format, with the rows of `base`.
/// Each file then holds what this version writes of it. Not after a conversion (an older format,
/// rows that loading joined or gave ids): its files name each other by what it changed, so one
/// of them left as it was does not fit the others written again.
pub(crate) fn form_only(index: Option<&[u8]>, structures: Option<&[u8]>, base: &Project) -> bool {
    head(index).is_some_and(|(layout, format)| layout < LAYOUT && format >= crate::model::FORMAT) && !parks_options(index) && !other_rows(structures, base) && !joined_names(index, base)
}

/// Whether the file `name`, as this version writes it of files of an older layout (`index`),
/// holds what the file of that layout does ([`form_only`]). Not the page files of a layout
/// before 4: such a page file holds the graphics of the page too. Not the index and the files
/// of the grouped kinds of a layout before 5: the builds of such an index read a graphics
/// file as a page and a group file as one record. Not the index and the part files of a layout
/// before 6: the builds of such an index look for a part by the stem of an older name. Not the
/// index and the files of the property values of a layout before 7: the builds of such an index
/// read the rows from it alone. Not the index of a layout before 8: the builds of such an index
/// read the foreign keys from it alone. Not the index and the files of the tables by device of a layout
/// before 10: the builds of such an index read a group file as the row of one device keyed `0.17`.
pub(crate) fn only_reformed(index: Option<&[u8]>, name: &str) -> bool {
    let layout = head(index).map_or(0, |(layout, _)| layout);
    let pages = layout >= GRAPHICS_LAYOUT || !name.starts_with("pages/");
    let grouped = layout >= GROUP_LAYOUT || !(name == INDEX || group_kind(name).is_some());
    let parts = layout >= PART_LAYOUT || !(name == INDEX || name.starts_with(PARTS_FOLDER));
    let rows = layout >= ROWS_LAYOUT || !(name == INDEX || group_kind(name) == Some(ROWS));
    let keys = layout >= KEYS_LAYOUT || name != INDEX;
    let by_device = layout >= DEVICE_GROUP_LAYOUT || !(name == INDEX || group_kind(name).is_some_and(|kind| BY_DEVICE.contains(&kind)));
    pages && grouped && parts && rows && keys && by_device
}

/// The kind of a file in the folder of a grouped kind (`data/cables/…`).
pub fn group_kind(name: &str) -> Option<&'static str> {
    let rest = name.strip_prefix("data/")?;
    RULES.iter().find(|(field, rule)| *rule == Rule::Group && rest.strip_prefix(field).is_some_and(|end| end.starts_with('/'))).map(|(field, _)| *field)
}

/// Whether the index is of an older layout or format than this version writes (or cannot be read).
pub(crate) fn older(index: Option<&[u8]>) -> bool {
    head(index).is_none_or(|(layout, format)| layout < LAYOUT || format < crate::model::FORMAT)
}

/// Whether the files of a project with this index are in the form this version writes them:
/// false for an older layout or format, an error for a newer one (or an index that cannot be read).
pub fn is_current(index: &[u8]) -> Result<bool, String> {
    let (layout, format) = head(Some(index)).ok_or_else(|| tr_fmt!("Not a valid project file: {}", INDEX))?;
    check_layout(layout)?;
    archive::refuse_newer(format)?;
    Ok(!older(Some(index)))
}

/// D-R5: an index on disk of a newer format (another program rewrote it) gets nothing
/// of this version written over or beside it.
pub fn refuse_newer_index(index: Option<&[u8]>) -> Result<(), String> {
    head(index).map_or(Ok(()), |(_, format)| archive::refuse_newer(format))
}

/// The file format an index names (none: it cannot be read).
pub fn index_format(index: &[u8]) -> Option<FileFormat> {
    head(Some(index)).map(|(_, format)| format)
}

/// The name of the project an index holds (none: it cannot be read).
pub(crate) fn index_name(index: &[u8]) -> Option<String> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Head {
        project: HeadProject,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadProject {
        info: HeadInfo,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadInfo {
        name: String,
    }
    serde_json::from_slice::<Head>(index).ok().map(|head| head.project.info.name)
}

/// The layout and the format an index names (none: it cannot be read). A `format` that
/// names no format counts as newer than every one.
fn head(index: Option<&[u8]>) -> Option<(u32, FileFormat)> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Head {
        layout: u32,
        project: HeadProject,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct HeadProject {
        format: Option<serde_json::Value>,
    }
    let head = index.and_then(|bytes| serde_json::from_slice::<Head>(bytes).ok())?;
    let format = head.project.format.map_or(FileFormat::default(), |f| crate::model::file_format::of_value(&f).unwrap_or(FileFormat::from(u32::MAX)));
    Some((head.layout, format))
}

/// The page file and the graphics file of the page that `path`, one of the two, belongs to; none for another file.
pub fn page_files(path: &str) -> Vec<String> {
    let page = graphics::page_file(path).or_else(|| {
        let stem = path.strip_prefix(PAGES)?.strip_prefix('/')?.strip_suffix(".json")?;
        (!stem.contains('/')).then(|| path.to_string())
    });
    page.map(|page| { let drawn = format!("{}{}", page.trim_end_matches(".json"), graphics::EXT); vec![page, drawn] }).unwrap_or_default()
}

/// The files of the project.
pub fn split(prj: &Project) -> Result<Files, String> {
    split_since(prj, None).map(|(files, _)| files)
}

/// Whether a file of the split format is in the store written to: a record between
/// [`BACK_BELOW`] and [`ALONE_ABOVE`] stays in the file of its own it has there.
pub type Present<'a> = &'a dyn Fn(&str) -> bool;

/// No file is there (a new store, an archive, a comparison): a record has a file of its
/// own only above [`ALONE_ABOVE`].
pub fn nothing_present(_: &str) -> bool {
    false
}

/// [`split`] for the store whose files `present` names.
pub fn split_in(prj: &Project, present: Present) -> Result<Files, String> {
    split_since_in(prj, None, false, present).map(|(files, _)| files)
}

/// The files of the fields `only` of the project and of the index, without the pages and the
/// other records: what [`split`] writes for them (`storage::library::items`).
pub fn split_only(prj: &Project, only: &[&str]) -> Result<Files, String> {
    crate::model::split_form(|| split_files(prj, None, &nothing_present, Some(only), None)).map(|(files, _)| files)
}

/// The project cannot be written as files (nothing is written then: an empty set
/// of files would take the place of the project).
fn unwritable(e: impl std::fmt::Display) -> String {
    tr_fmt!("The project cannot be written as files: {}", e)
}

/// The files of the project that differ from those of `last` (the project as it
/// was saved before), and which were left out. The pages and each field stored on
/// its own are compared, so the cost follows what changed. Without `last`: all files.
pub fn split_since(prj: &Project, last: Option<&Project>) -> Result<(Files, Kept), String> {
    split_since_as(prj, last, false)
}

/// [`split_since`]; with `upgrade` every file is written, also where `last` equals `prj`: the
/// files `last` was read from are of an older layout or format, or name the identifiers by rows
/// that loading joined away ([`pages_stale`]).
pub fn split_since_as(prj: &Project, last: Option<&Project>, upgrade: bool) -> Result<(Files, Kept), String> {
    split_since_in(prj, last, upgrade, &nothing_present)
}

/// [`split_since_as`] for the store whose files `present` names.
pub fn split_since_in(prj: &Project, last: Option<&Project>, upgrade: bool, present: Present) -> Result<(Files, Kept), String> {
    let last = last.filter(|_| !upgrade);
    crate::model::split_form(|| split_files(prj, last, present, None, None)).map(|(files, kept)| (files, Kept { embedded: upgrade || kept.embedded, ..kept }))
}

/// What a fold of the operation journal splits of a project ([`split_scope`], plan 3.26 PR 6); the rest is as
/// the store has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    pub pages: BTreeSet<u64>,
    /// The fields with a rule split whole.
    pub fields: Vec<&'static str>,
    /// The ids of the devices whose rows are split alone, `devices` not being among [`Scope::fields`] then;
    /// their group files are written with every row they hold ([`whole_groups`]).
    pub devices: Option<BTreeSet<u64>>,
}

/// The group file of the row of the device `id`, as the split of the whole table names it (a large row has
/// a file of its own).
pub fn device_path(id: u64) -> String {
    group_path("data/devices", id)
}

/// The files that may hold the row of the device `id`: its group file, its own, and that of layout 9.
fn device_files(id: u64) -> [String; 3] {
    [device_path(id), alone_path("data/devices", id), record_path("data/devices", &file_stem(&crate::model::device_ref::id_key(id, None)), true)]
}

/// `ids` and those of the other device rows of `prj` in their group files: a group file is written whole.
fn whole_groups(prj: &Project, ids: &BTreeSet<u64>) -> BTreeSet<u64> {
    let group = |id: u64| (objectid::client_of(id), objectid::counter_of(id) / GROUP);
    let groups: BTreeSet<_> = ids.iter().map(|id| group(*id)).collect();
    let beside = prj.devices.keys().filter_map(|tag| prj.names.get(tag.as_str()).copied()).filter(|id| groups.contains(&group(*id)));
    ids.iter().copied().chain(beside).collect()
}

/// Whether `prj` has a device row in the group files of `ids`.
pub(crate) fn has_rows_beside(prj: &Project, ids: &BTreeSet<u64>) -> bool {
    whole_groups(prj, ids).into_iter().any(|id| prj.names.tag_of(id).is_some_and(|tag| prj.devices.contains_key(tag)))
}

/// The files of what `scope` names of the project, as [`split`] writes them, and which were left out: with `last` the
/// changes of a project that differs from it only there (of the pages named, the sides that differ) and the index, so
/// that the cost follows what the operations since `last` touched; without it what a store held of them, to find the
/// files those changes remove, without the index, which every change writes and none removes. The rows of the
/// structures must be those of `last` (otherwise every page may name others).
pub fn split_scope(prj: &Project, last: Option<&Project>, scope: &Scope, present: Present) -> Result<(Files, Kept), String> {
    crate::model::split_form(|| split_files(prj, last, present, Some(&scope.fields), Some(scope)))
}

/// The files of the project as layout 2 wrote them: one line each, the values at their
/// default written out, the whole numbers of floats with `.0`.
#[cfg(test)]
pub(crate) fn layout_2_files(prj: &Project) -> Files {
    fn line<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
        format!("{}\n", serde_json::to_string(value).unwrap()).into_bytes()
    }
    let (mut spelled, _) = split_files(prj, None, &nothing_present, None, None).unwrap();
    ungroup(&mut spelled);
    let rows = Rows::of_project(&prj.complete());
    let mut old = Files::new();
    for (path, content) in &spelled {
        let content = if path.starts_with(EMBEDDED) {
            content.clone()
        } else if path.ends_with(graphics::EXT) {
            continue;
        } else if let Some(pg) = prj.pages.iter().find(|pg| *path == format!("{PAGES}/{}.json", pg.id)) {
            structure_refs::store_form(&rows, || structure_refs::pages_scope(|| line(pg)))
        } else {
            let mut node: serde_json::Value = serde_json::from_slice(content).unwrap();
            if path == INDEX {
                node["layout"] = 2.into();
            }
            line(&node)
        };
        old.insert(path.clone(), content);
    }
    text_keys(&mut old, prj);
    old
}

/// The rows of the tables by device as layout 9 and before wrote them: a file per row named by its key
/// (`data/devices/<x>/_17~<hash>.json`, [`BY_DEVICE`]).
#[cfg(test)]
pub(crate) fn spread_rows(files: &mut Files) {
    for field in BY_DEVICE {
        let folder = format!("data/{field}");
        let grouped: Vec<String> = records(files, &folder).filter(|path| !path[folder.len() + 1..].contains('/')).cloned().collect();
        for path in grouped {
            let Group(rows) = parse::<Group<Raw>>(files, &path).unwrap();
            files.remove(&path);
            for (key, row) in rows {
                let key = crate::model::device_ref::id_key(parse_id_key(&key).unwrap(), None);
                files.insert(record_path(&folder, &file_stem(&key), true), canonical(&BTreeMap::from([(key, row)])).unwrap());
            }
        }
    }
}

/// The files of the project as layout 9 wrote them: the rows of the tables by device a file each ([`spread_rows`]).
#[cfg(test)]
pub(crate) fn layout_9_files(prj: &Project) -> Files {
    let mut files = split(prj).unwrap();
    to_layout_9(&mut files);
    files
}

/// Makes `files`, written by this version, those of layout 9 ([`layout_9_files`]); the files of the
/// project folder too (`store::layout::as_layout_9`).
#[cfg(test)]
pub(crate) fn to_layout_9(files: &mut Files) {
    spread_rows(files);
    let mut index: canonical::Node = serde_json::from_slice(&files[INDEX]).unwrap();
    if let canonical::Node::Map(fields) = &mut index {
        fields.iter_mut().filter(|(key, _)| key == "layout").for_each(|(_, layout)| *layout = canonical::Node::Value(9.into()));
    }
    files.insert(INDEX.into(), canonical::written(&index));
}

/// The record files of the grouped kinds as layouts before 5 wrote them: one file per
/// record, in 16 folders by the last hex digit of the id, the order naming them by the id;
/// the part files as layouts before 6 named them ([`old_parts`]).
#[cfg(test)]
pub(crate) fn ungroup(files: &mut Files) {
    old_parts(files);
    spread_rows(files);
    for (field, _) in RULES.iter().filter(|(field, rule)| *rule == Rule::Group && !BY_DEVICE.contains(field)) {
        let folder = format!("data/{field}");
        let order_file = format!("{folder}/{ORDER}.json");
        let grouped: Vec<String> = records(files, &folder).filter(|path| !path[folder.len() + 1..].contains('/')).cloned().collect();
        for path in grouped {
            let Group(records) = parse::<Group<Raw>>(files, &path).unwrap();
            files.remove(&path);
            for (key, record) in records {
                files.insert(record_path(&folder, &parse_id_key(&key).unwrap().to_string(), true), canonical(&record).unwrap());
            }
        }
        if let Some(order) = files.get(&order_file) {
            let order: Vec<String> = serde_json::from_slice(order).unwrap();
            let order: Vec<String> = order.iter().map(|key| parse_id_key(key).unwrap().to_string()).collect();
            files.insert(order_file, canonical(&order).unwrap());
        }
    }
}

/// The part files as layouts before 6 named them: in 16 folders by the hash of the number
/// ([`old_part_path`]), the order naming them by that name.
#[cfg(test)]
pub(crate) fn old_parts(files: &mut Files) {
    let order_file = format!("{PARTS}/{ORDER}.json");
    let Some(order) = files.get(&order_file) else { return };
    let order: Vec<String> = serde_json::from_slice(order).unwrap();
    let mut old = Vec::new();
    for stem in order {
        let content = files.remove(&list_path(PARTS, &stem, true)).unwrap();
        let number = serde_json::from_slice::<serde_json::Value>(&content).unwrap()[PART_KEY].as_str().unwrap().to_string();
        files.insert(old_part_path(&number), content);
        old.push(file_stem(&number));
    }
    files.insert(order_file, canonical(&old).unwrap());
}

/// `prj` with parts whose numbers need escaping and two that differ only in case.
#[cfg(test)]
pub(crate) fn with_odd_parts(mut prj: Project) -> Project {
    for number in ["SIE.3RT2015-1BB41", "SIE.3rt2015-1bb41", "PXC.A/B:C", "CON", "NUL.AUX.1", "X.trailing.", "NODOT", "SIE..A1", "A.123", "MUE.\u{c4}B-1", "MUE.A\u{308}B-1", "X.\u{212a}", "SIE.3RT2015\u{ad}1BB41", "SIE.A\u{200b}B", "SIE.\u{a0}A\u{a0}"] {
        prj.parts.push(openecraft_parts::Part { number: number.into(), description: format!("Part {number}"), ..Default::default() });
    }
    prj
}

/// `prj` (the demo) with a laying of a route between two named devices, one of a tube to a free end and a fluid link.
#[cfg(test)]
pub(crate) fn with_keyed_maps(mut prj: Project) -> Project {
    prj.normalize();
    let mut tags = prj.devices.iter().map(|(t, _)| t.clone()).filter(|t| prj.names.get(t).is_some());
    let (a, b) = (tags.next().unwrap(), tags.next().unwrap());
    prj.layout.laying.insert(format!("{a}:1|{b}:2").into(), Default::default());
    prj.layout.laying.insert(format!("hose:{a}:P|free:1").into(), Default::default());
    prj.fluid.links.insert(a.as_str().into(), vec![b.as_str().into()]);
    prj.bind_devices();
    prj
}

/// The files of the project as layout 8 wrote them: the maps keyed by device or route by their texts,
/// the rows of the tables by device in files named by their tags ([`BY_DEVICE`]).
#[cfg(test)]
pub(crate) fn layout_8_files(prj: &Project) -> Files {
    let mut files = split(prj).unwrap();
    to_layout_8(&mut files, prj);
    files
}

/// Makes `files`, written by this version for `prj`, those of layout 8 ([`layout_8_files`]); the
/// files of the project folder too (`store::layout::as_layout_8`).
#[cfg(test)]
pub(crate) fn to_layout_8(files: &mut Files, prj: &Project) {
    text_keys(files, prj);
    let mut index: canonical::Node = serde_json::from_slice(&files[INDEX]).unwrap();
    if let canonical::Node::Map(fields) = &mut index {
        fields.iter_mut().filter(|(key, _)| key == "layout").for_each(|(_, layout)| *layout = canonical::Node::Value(8.into()));
    }
    files.insert(INDEX.into(), canonical::written(&index));
}

/// Keys the maps by device or route in `files`, written by this version for `prj`, by their texts as
/// the layouts before 9 did: the rows of the tables by device in files named by their tags, the
/// layings, frozen routes, control points and fluid links by their texts. Each file keeps its form
/// (one line as layouts 1 and 2 wrote it, or canonical).
#[cfg(test)]
pub(crate) fn text_keys(files: &mut Files, prj: &Project) {
    spread_rows(files);
    let names = prj.complete().names.clone();
    let text = |key: String| crate::model::device_ref::key_id(&key).and_then(|(id, _)| names.tag_of(id)).map_or(key.clone(), str::to_string);
    let written = |old: &[u8], value: &serde_json::Value| if old.iter().filter(|b| **b == b'\n').count() <= 1 { format!("{value}\n").into_bytes() } else { canonical(value).unwrap() };
    for field in BY_DEVICE {
        let folder = format!("data/{field}");
        let paths: Vec<String> = records(files, &folder).cloned().collect();
        for path in paths {
            let old = files.remove(&path).unwrap();
            let rows: BTreeMap<String, serde_json::Value> = serde_json::from_slice(&old).unwrap();
            for (key, row) in rows {
                let tag = text(key);
                assert!(!tag.starts_with(crate::model::device_ref::ID_MARK), "{tag} names no device of the project");
                files.insert(record_path(&folder, &file_stem(&tag), true), written(&old, &serde_json::json!({ tag: row })));
            }
        }
    }
    let exchange = serde_json::to_value(prj).unwrap();
    if let Some(old) = files.get("data/layout.json").cloned() {
        let mut node: serde_json::Value = serde_json::from_slice(&old).unwrap();
        for key in ["laying", "frozen", "controls", "route_rules"] {
            if node.get(key).is_some() {
                node[key] = exchange["layout"][key].clone();
            }
        }
        files.insert("data/layout.json".into(), written(&old, &node));
    }
    let old = files[INDEX].clone();
    let mut index: serde_json::Value = serde_json::from_slice(&old).unwrap();
    if index["project"]["fluid"].get("links").is_some() {
        index["project"]["fluid"]["links"] = exchange["fluid"]["links"].clone();
        files.insert(INDEX.into(), written(&old, &index));
    }
}

/// The files of the project as layout 5 wrote them: the part files by their older names.
#[cfg(test)]
pub(crate) fn layout_5_files(prj: &Project) -> Files {
    let mut files = split(prj).unwrap();
    old_parts(&mut files);
    let mut index: canonical::Node = serde_json::from_slice(&files[INDEX]).unwrap();
    if let canonical::Node::Map(fields) = &mut index {
        fields.iter_mut().filter(|(key, _)| key == "layout").for_each(|(_, layout)| *layout = canonical::Node::Value(5.into()));
    }
    files.insert(INDEX.into(), canonical::written(&index));
    text_keys(&mut files, prj);
    files
}

/// The files of the project as layout 4 wrote them: the records of the grouped kinds one per file.
#[cfg(test)]
pub(crate) fn layout_4_files(prj: &Project) -> Files {
    let mut files = split(prj).unwrap();
    ungroup(&mut files);
    let mut index: canonical::Node = serde_json::from_slice(&files[INDEX]).unwrap();
    if let canonical::Node::Map(fields) = &mut index {
        fields.iter_mut().filter(|(key, _)| key == "layout").for_each(|(_, layout)| *layout = canonical::Node::Value(4.into()));
    }
    files.insert(INDEX.into(), canonical::written(&index));
    text_keys(&mut files, prj);
    files
}

/// The files of the project as layout 3 wrote them: each page whole in one file.
#[cfg(test)]
pub(crate) fn layout_3_files(prj: &Project) -> Files {
    let mut files = split(prj).unwrap();
    ungroup(&mut files);
    files.retain(|path, _| !path.ends_with(graphics::EXT));
    let prj = prj.complete();
    let rows = Rows::of_project(&prj);
    crate::model::split_form(|| {
        structure_refs::store_form(&rows, || {
            with_writer(Box::new(|doc| take_out(doc, &mut Files::new())), || {
                for pg in &prj.pages {
                    files.insert(format!("{PAGES}/{}.json", pg.id), structure_refs::pages_scope(|| canonical(pg)).unwrap());
                }
            })
        })
    });
    let mut index: canonical::Node = serde_json::from_slice(&files[INDEX]).unwrap();
    if let canonical::Node::Map(fields) = &mut index {
        fields.iter_mut().filter(|(key, _)| key == "layout").for_each(|(_, layout)| *layout = canonical::Node::Value(3.into()));
    }
    files.insert(INDEX.into(), canonical::written(&index));
    text_keys(&mut files, &prj);
    files
}

/// With `only` the pages and the records of the fields not in `only` are left out, but for the pages and the
/// device rows `scope` names ([`split_scope`]); with `scope` and no `last` the index is left out.
fn split_files(prj: &Project, last: Option<&Project>, present: Present, only: Option<&[&str]>, scope: Option<&Scope>) -> Result<(Files, Kept), String> {
    let completed = prj.complete();
    let prj = &*completed;
    let device_rows = scope.and_then(|scope| scope.devices.as_ref());
    let fields = match only {
        Some(only) => RULES.iter().map(|(field, _)| *field).filter(|field| !only.contains(field) && !(device_rows.is_some() && *field == "devices")).collect(),
        None => last.map(|last| same_fields(prj, last)).unwrap_or_default(),
    };
    let devices = device_rows.map(|ids| whole_groups(prj, ids)).map(|ids| {
        let files = ids.iter().flat_map(|id| device_files(*id)).collect();
        (ids, files)
    });
    let mut kept = Kept { embedded: last.is_some(), fields, devices, ..Default::default() };
    if let Some(last) = last.filter(|last| last.library_ids != prj.library_ids) {
        let other = library::fields_with_other_ids(&last.library_ids, &prj.library_ids);
        kept.fields.retain(|field| !other.contains(field));
    }
    // The pages name their structure identifiers by the id of their row (`structure_refs`): the same
    // texts with other rows are another file, for the report blocks and pre-planning as for a page.
    let with_index = scope.is_none() || last.is_some();
    let rows = if with_index { Rows::of_project(prj) } else { Rows::of_holders(prj) };
    let last_rows = last.filter(|last| last.structures.segments != prj.structures.segments).map(|last| Rows::of(&last.structures));
    if last_rows.as_ref().is_some_and(|last| !rows.agree_blocks(last, prj)) {
        kept.fields.retain(|field| !matches!(*field, "report_blocks" | "preplanning"));
    }
    // The holders name their devices and cables by id, the tables by device are keyed by it: what shows a tag
    // whose id is another now is written again (the tables compare by tag, not by id).
    let moved = last.map(|last| prj.refs_moved_from(last)).unwrap_or_default();
    if !moved.is_empty() && scope.is_none() {
        kept.fields.retain(|field| !crate::model::Project::REF_FIELDS.contains(field) && !BY_DEVICE.contains(field));
    }
    let embedded = Rc::new(RefCell::new(Files::new()));
    let sink = embedded.clone();
    let mut files = Files::new();
    let mut index = Index { layout: LAYOUT, ..Default::default() };
    // Pages with unique ids are files of their own; otherwise they stay in the index.
    let unique = |pages: &crate::model::PageList| pages.iter().map(|pg| pg.id).collect::<BTreeSet<_>>().len() == pages.len();
    let own_pages = unique(&prj.pages);
    let before: BTreeMap<u64, &Page> = last.filter(|last| unique(&last.pages)).map(|last| last.pages.iter().map(|pg| (pg.id, pg)).collect()).unwrap_or_default();
    let unchanged = |pg: &Page, was: &Page| pg == was && !moved.on(pg) && last_rows.as_ref().is_none_or(|last| rows.agree(last, pg));
    let mut device_table: Option<Raw> = None;
    let mut project = structure_refs::store_form(&rows, || {
        with_writer(Box::new(move |doc| take_out(doc, &mut sink.borrow_mut())), || {
            if own_pages && (only.is_none() || scope.is_some()) {
                for pg in &prj.pages {
                    let (name, drawn) = (format!("{PAGES}/{}.json", pg.id), graphics::path(pg.id));
                    let was = before.get(&pg.id);
                    // A page the operations did not touch is as the store has it.
                    if scope.is_some_and(|scope| !scope.pages.contains(&pg.id)) || was.is_some_and(|was| unchanged(pg, was)) {
                        kept.pages.extend([name, drawn]);
                    } else {
                        // Each file of the page is written only if its side changed.
                        if was.is_some_and(|was| graphics::engineering_eq(pg, was) && !moved.on(pg) && last_rows.as_ref().is_none_or(|last| rows.agree(last, pg))) {
                            kept.pages.insert(name);
                        } else {
                            files.insert(name, structure_refs::pages_scope(|| graphics::engineering_file(pg))?);
                        }
                        // Graphics on disk stay as their file is, as do unchanged ones; a drawing on
                        // disk is read for the file and not kept loaded (`graphics::file_of`).
                        if pg.graphics_stay() || was.is_some_and(|was| graphics::same_drawing(pg, was).unwrap_or(false)) {
                            kept.pages.insert(drawn);
                        } else if pg.has_graphics() || was.is_some() {
                            // A page that had drawn content keeps its file ([`graphics::stay`]).
                            if let Some(gfx) = graphics::file_of(pg)? {
                                files.insert(drawn, gfx);
                            }
                        }
                    }
                    index.pages.push(pg.id.to_string());
                }
            }
            // The device rows named and the others of their group files, as the whole table has them.
            if let Some((ids, _)) = &kept.devices {
                let row = |id: &u64| Some((crate::model::device_ref::id_key(*id, None), prj.devices.get(prj.names.tag_of(*id)?)?));
                device_table = Some(raw(&ids.iter().filter_map(row).collect::<BTreeMap<_, _>>()));
            }
            let skip = |field: &str| ((own_pages || only.is_some()) && field == PAGES) || kept.fields.contains(&field) || (device_rows.is_some() && field == "devices") || (!with_index && !RULES.iter().any(|(rule, _)| *rule == field));
            prj.serialize(Capture { skip: &skip }).map_err(unwritable)
        })
    })?;
    project.insert("format".into(), raw(&prj.file_format()));
    // A working copy keeps the counter of its client outside the files
    // (`crate::working_copy`); that of client 0 (a project from before client numbers, an
    // archive, a subproject) stays in them.
    if prj.client != 0 {
        project.remove(NEXT_ID);
    }
    if let Some(rows) = project.remove(ROWS) {
        let (objects, rest) = rows_by_object(&rows).map_err(unwritable)?;
        if !objects.is_empty() {
            project.insert(ROWS.into(), raw(&objects));
        }
        if !rest.is_empty() {
            project.insert(ROWS_REST.into(), raw(&rest));
        }
    } else if kept.fields.contains(&ROWS) && prj.property_rows.any_raw_or(|(object, prop, _)| !keyed(object) || prop.is_none()) {
        // The files of the values stay; the index with the rest is written again.
        let (_, rest) = rows_by_object(&raw(&prj.property_rows)).map_err(unwritable)?;
        if !rest.is_empty() {
            project.insert(ROWS_REST.into(), raw(&rest));
        }
    }
    if let Some(table) = device_table {
        files.extend(split_by_device(&table, "data/devices", present).ok_or_else(|| unwritable("data/devices"))?);
    }
    for (field, rule) in RULES {
        let Some(raw) = project.remove(*field) else { continue };
        let folder = format!("data/{field}");
        let records = match rule {
            Rule::Map => split_map(&raw, &folder),
            Rule::List(_) | Rule::Part => match split_list(&raw, rule, &folder) {
                Some((mut records, order)) => {
                    if !order.is_empty() {
                        records.insert(format!("{folder}/{ORDER}.json"), canonical(&order)?);
                    }
                    Some(records)
                }
                None => None,
            },
            Rule::Numbered(key) => split_numbered(&raw, key, &folder),
            Rule::Group if BY_DEVICE.contains(field) => split_by_device(&raw, &folder, present),
            Rule::Group => match split_group(&raw, &folder, present) {
                Some((mut records, order)) => {
                    // The records of the values are in the order of their objects.
                    if !order.is_empty() && *field != ROWS {
                        records.insert(format!("{folder}/{ORDER}.json"), canonical(&order)?);
                    }
                    Some(records)
                }
                None => None,
            },
            Rule::Whole => None,
        };
        match records {
            Some(records) => files.extend(records),
            None => {
                files.insert(format!("{folder}.json"), canonical(&raw)?);
            }
        }
    }
    if with_index {
        index.project = project;
        files.insert(INDEX.into(), canonical(&index)?);
    }
    files.append(&mut embedded.borrow_mut());
    Ok((files, kept))
}

/// Takes the fields of the project as they are serialized, without serializing
/// those to skip (pages and data that did not change).
struct Capture<'a> {
    skip: &'a dyn Fn(&str) -> bool,
}

struct Captured<'a> {
    skip: &'a dyn Fn(&str) -> bool,
    fields: Fields,
    /// Key of the entry whose value is next (a map).
    key: String,
}

impl SerializeStruct for Captured<'_> {
    type Ok = Fields;
    type Error = serde_json::Error;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Self::Error> {
        if !(self.skip)(key) {
            self.fields.insert(key.into(), serde_json::value::to_raw_value(value)?);
        }
        Ok(())
    }

    fn end(self) -> Result<Fields, Self::Error> {
        Ok(self.fields)
    }
}

macro_rules! key_unsupported {
    ($($method:ident($($arg:ty),*))*) => {
        $(fn $method(self $(, _: $arg)*) -> Result<String, Self::Error> {
            not_a_project()
        })*
    };
}

/// A project with fields it does not know serializes as a map (`flatten`): the keys
/// of its entries are text.
impl SerializeMap for Captured<'_> {
    type Ok = Fields;
    type Error = serde_json::Error;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Self::Error> {
        self.key = key.serialize(KeyName)?;
        Ok(())
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        if !(self.skip)(&self.key) {
            self.fields.insert(std::mem::take(&mut self.key), serde_json::value::to_raw_value(value)?);
        }
        Ok(())
    }

    fn end(self) -> Result<Fields, Self::Error> {
        Ok(self.fields)
    }
}

/// Takes the text of a map key.
struct KeyName;

impl Serializer for KeyName {
    type Ok = String;
    type Error = serde_json::Error;
    type SerializeSeq = Impossible<String, Self::Error>;
    type SerializeTuple = Impossible<String, Self::Error>;
    type SerializeTupleStruct = Impossible<String, Self::Error>;
    type SerializeTupleVariant = Impossible<String, Self::Error>;
    type SerializeMap = Impossible<String, Self::Error>;
    type SerializeStruct = Impossible<String, Self::Error>;
    type SerializeStructVariant = Impossible<String, Self::Error>;

    fn serialize_str(self, v: &str) -> Result<String, Self::Error> {
        Ok(v.into())
    }
    fn collect_str<T: ?Sized + std::fmt::Display>(self, v: &T) -> Result<String, Self::Error> {
        Ok(v.to_string())
    }
    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> Result<String, Self::Error> {
        v.serialize(self)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, _: &'static str, v: &T) -> Result<String, Self::Error> {
        v.serialize(self)
    }
    key_unsupported! {
        serialize_bool(bool) serialize_i8(i8) serialize_i16(i16) serialize_i32(i32) serialize_i64(i64)
        serialize_u8(u8) serialize_u16(u16) serialize_u32(u32) serialize_u64(u64) serialize_f32(f32) serialize_f64(f64)
        serialize_char(char) serialize_bytes(&[u8]) serialize_none() serialize_unit()
        serialize_unit_struct(&'static str) serialize_unit_variant(&'static str, u32, &'static str)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _: &'static str, _: u32, _: &'static str, _: &T) -> Result<String, Self::Error> {
        not_a_project()
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeTupleStruct, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeTupleVariant, Self::Error> {
        not_a_project()
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        not_a_project()
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, Self::Error> {
        not_a_project()
    }
    fn serialize_struct_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeStructVariant, Self::Error> {
        not_a_project()
    }
}

/// Only a struct (the project) is taken.
fn not_a_project<T>() -> Result<T, serde_json::Error> {
    Err(serde::ser::Error::custom("not a project"))
}

macro_rules! no_value {
    ($($method:ident($($arg:ty),*))*) => {
        $(fn $method(self $(, _: $arg)*) -> Result<Fields, Self::Error> {
            not_a_project()
        })*
    };
}

impl<'a> Serializer for Capture<'a> {
    type Ok = Fields;
    type Error = serde_json::Error;
    type SerializeSeq = Impossible<Fields, Self::Error>;
    type SerializeTuple = Impossible<Fields, Self::Error>;
    type SerializeTupleStruct = Impossible<Fields, Self::Error>;
    type SerializeTupleVariant = Impossible<Fields, Self::Error>;
    type SerializeMap = Captured<'a>;
    type SerializeStruct = Captured<'a>;
    type SerializeStructVariant = Impossible<Fields, Self::Error>;

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Captured<'a>, Self::Error> {
        Ok(Captured { skip: self.skip, fields: Fields::new(), key: String::new() })
    }

    no_value! {
        serialize_bool(bool) serialize_i8(i8) serialize_i16(i16) serialize_i32(i32) serialize_i64(i64)
        serialize_u8(u8) serialize_u16(u16) serialize_u32(u32) serialize_u64(u64) serialize_f32(f32) serialize_f64(f64)
        serialize_char(char) serialize_str(&str) serialize_bytes(&[u8]) serialize_none() serialize_unit()
        serialize_unit_struct(&'static str) serialize_unit_variant(&'static str, u32, &'static str)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<Fields, Self::Error> {
        not_a_project()
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, _: &'static str, _: &T) -> Result<Fields, Self::Error> {
        not_a_project()
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _: &'static str, _: u32, _: &'static str, _: &T) -> Result<Fields, Self::Error> {
        not_a_project()
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeTupleStruct, Self::Error> {
        not_a_project()
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeTupleVariant, Self::Error> {
        not_a_project()
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Ok(Captured { skip: self.skip, fields: Fields::new(), key: String::new() })
    }
    fn serialize_struct_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeStructVariant, Self::Error> {
        not_a_project()
    }
}

/// The project of the files written by [`split`].
pub fn join(files: &Files) -> Result<(Project, Conversion), String> {
    let (text, embedded) = crate::phases::time("join", || join_text(files))?;
    let missing = Rc::new(RefCell::new(None::<String>));
    let (content, noted) = (embedded.clone(), missing.clone());
    let reader = move |stored: &str| {
        let path = stored.strip_prefix(FILE_REF)?;
        let data = content.borrow().get(path).cloned();
        if data.is_none() {
            noted.borrow_mut().get_or_insert_with(|| path.to_string());
        }
        data
    };
    let (prj, conv) = crate::phases::time("convert", || with_reader(Box::new(reader), || archive::convert(&text)))?;
    let missing = missing.borrow_mut().take();
    match missing {
        Some(path) => Err(missing_file(&path)),
        None => Ok((prj, conv)),
    }
}

/// The embedded files of a project, encoded, by their paths (`files/<hash>.<ext>`).
type Embedded = Rc<RefCell<BTreeMap<String, Shared<String>>>>;

/// The JSON text of the whole project of the split files `files` and the embedded files it
/// names, encoded, by their paths.
fn join_text(files: &Files) -> Result<(String, Embedded), String> {
    let index: Index = parse(files, INDEX)?;
    check_layout(index.layout)?;
    let mut project = index.project;
    if !project.contains_key(PAGES) {
        project.insert(PAGES.into(), raw(&join_pages(files, &index.pages)?));
    }
    join_data(files, &mut project)?;
    // Embedded files are read wherever the project holds one; a file used several
    // times is decoded once and shared.
    let embedded: Embedded = Rc::default();
    // The reader must own what it reads from: the files the project names are
    // encoded before, found by their names in the JSON files.
    for (_, content) in files.iter().filter(|(name, _)| !name.starts_with(EMBEDDED)) {
        let Ok(text) = std::str::from_utf8(content) else { continue };
        for name in embedded_refs(text) {
            let path = format!("{EMBEDDED}{name}");
            if let Some(bytes) = files.get(&path).filter(|_| !embedded.borrow().contains_key(&path)) {
                embedded.borrow_mut().insert(path, base64_encode(bytes).into());
            }
        }
    }
    let text = serde_json::to_string(&project).map_err(unwritable)?;
    Ok((text, embedded))
}

/// The fields of the project stored apart in `data/` put into `project`, the fields of the index.
fn join_data(files: &Files, project: &mut Fields) -> Result<(), String> {
    // The rows in the index of a layout before 7 (a merge with a side of such a layout keeps both).
    let indexed = project.remove(ROWS);
    for (field, rule) in RULES {
        let folder = format!("data/{field}");
        let whole = format!("{folder}.json");
        let value = if files.contains_key(&whole) {
            Some(parse::<Raw>(files, &whole)?)
        } else {
            match rule {
                Rule::Map => {
                    let mut entries = Fields::new();
                    for path in records(files, &folder) {
                        entries.extend(parse::<Fields>(files, path)?);
                    }
                    (!entries.is_empty()).then(|| raw(&entries))
                }
                Rule::List(_) | Rule::Part => {
                    let order_file = format!("{folder}/{ORDER}.json");
                    let order: Vec<String> = if files.contains_key(&order_file) { parse(files, &order_file)? } else { Vec::new() };
                    let list = if *rule == Rule::Part { join_parts(files, &order)? } else { join_list(files, &folder, &order, true)? };
                    (!list.is_empty()).then(|| raw(&list))
                }
                Rule::Numbered(key) => join_numbered(files, &folder, key)?,
                Rule::Group if BY_DEVICE.contains(field) => join_by_device(files, &folder)?,
                Rule::Group => join_group(files, &folder)?,
                Rule::Whole => None,
            }
        };
        if let Some(mut value) = value {
            // A merge with a side of layout 7 or before brings keys in the index too: both count, the files first.
            if *field == KEYS {
                if let Some(index) = project.get(KEYS) {
                    value = merged_keys(index, &value)?;
                }
            }
            project.insert((*field).into(), value);
        }
    }
    // The values of the objects are rows again; the rest is added as it is.
    let objects = project.remove(ROWS);
    let rest = project.remove(ROWS_REST);
    if objects.is_some() || rest.is_some() || indexed.is_some() {
        let mut rows = objects.map(|raw| rows_of_objects(&raw)).transpose().map_err(unwritable)?.unwrap_or_default();
        for raw in indexed.iter().chain(&rest) {
            rows.extend(serde_json::from_str::<Vec<&RawValue>>(raw.get()).map_err(unwritable)?.into_iter().map(RawValue::to_owned));
        }
        project.insert(ROWS.into(), raw(&rows));
    }
    Ok(())
}

/// The foreign keys of the index of layout 7 and before `index` and those of the files `files` in one
/// table, the key of the files where both name one.
fn merged_keys(index: &RawValue, files: &RawValue) -> Result<Raw, String> {
    type Table = BTreeMap<String, BTreeMap<String, Raw>>;
    let mut keys: Table = serde_json::from_str(index.get()).map_err(|e| tr_fmt!("Not a valid project file: {}", format!("{INDEX}: {e}")))?;
    let theirs: Table = serde_json::from_str(files.get()).map_err(|e| tr_fmt!("Not a valid project file: {}", format!("data/{KEYS}: {e}")))?;
    for (system, by_foreign) in theirs {
        keys.entry(system).or_default().extend(by_foreign);
    }
    Ok(raw(&keys))
}

/// The records of the property rows `rows` (as `PropRows` writes them) as a record per object
/// ([`ROWS`]) and the rows that are none ([`ROWS_REST`]). The values are taken over as their
/// text: a project has many rows.
fn rows_by_object(rows: &RawValue) -> Result<(Vec<Raw>, Vec<Raw>), serde_json::Error> {
    use crate::model::properties::PropId;
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Row<'a> {
        object: u64,
        prop: PropId,
        #[serde(default)]
        index: u16,
        #[serde(borrow)]
        value: &'a RawValue,
    }
    let list: Vec<&RawValue> = serde_json::from_str(rows.get())?;
    let mut objects: BTreeMap<u64, Vec<(PropId, u16, &RawValue)>> = BTreeMap::new();
    let mut rest = Vec::new();
    for record in list {
        match serde_json::from_str::<Row>(record.get()) {
            Ok(row) if keyed(row.object) && !row.prop.is_none() => objects.entry(row.object).or_default().push((row.prop, row.index, row.value)),
            _ => rest.push(record.to_owned()),
        }
    }
    let objects = objects
        .into_iter()
        .map(|(object, mut values)| {
            values.sort_by_key(|(prop, index, _)| (*prop, *index));
            let mut text = format!("{{\"id\":{object},\"values\":{{");
            for (at, (prop, index, value)) in values.into_iter().enumerate() {
                if at > 0 {
                    text.push(',');
                }
                text.push_str(&format!("\"{}\":", value_key(prop, index)));
                text.push_str(value.get());
            }
            text.push_str("}}");
            RawValue::from_string(text)
        })
        .collect::<Result<_, _>>()?;
    Ok((objects, rest))
}

/// The key of a value in the record of its object: the property id, with the index (from 1) in brackets.
fn value_key(prop: crate::model::properties::PropId, index: u16) -> String {
    if index == 0 { prop.to_string() } else { format!("{prop}[{index}]") }
}

/// The rows of the records per object of the split files ([`rows_by_object`]); a value whose key
/// is no property id is kept under that key, so nothing is lost.
fn rows_of_objects(objects: &RawValue) -> Result<Vec<Raw>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Object<'a> {
        #[serde(borrow)]
        id: &'a RawValue,
        #[serde(borrow)]
        values: BTreeMap<String, &'a RawValue>,
    }
    let list: Vec<&RawValue> = serde_json::from_str(objects.get())?;
    let mut rows = Vec::new();
    for record in list {
        let Ok(object) = serde_json::from_str::<Object>(record.get()) else {
            rows.push(record.to_owned());
            continue;
        };
        for (key, value) in object.values {
            let (prop, index) = match key.strip_suffix(']').and_then(|k| k.split_once('[')) {
                Some((prop, index)) => (prop, index.parse::<u16>().ok()),
                None => (key.as_str(), Some(0)),
            };
            let at = match index {
                Some(0) => String::new(),
                Some(index) => format!("\"index\":{index},"),
                None => format!("\"key\":{},", serde_json::to_string(&key)?),
            };
            let row = format!("{{{at}\"object\":{},\"prop\":{},\"value\":{}}}", object.id.get(), serde_json::to_string(prop)?, value.get());
            rows.push(RawValue::from_string(row)?);
        }
    }
    Ok(rows)
}

/// The index `content` when its files can be taken one by one (the open cache, plan 3.27,
/// section 3): of this layout and format, its pages in files of their own.
fn current_index(content: &[u8]) -> Option<Index> {
    let index: Index = serde_json::from_slice(content).ok()?;
    (is_current(content) == Ok(true) && !index.project.contains_key(PAGES)).then_some(index)
}

/// The page files of the files below `pages/` named `names` in the order of the pages, as
/// [`join`] takes them: those of the index `index` first. None when the index is not one
/// whose files can be taken one by one ([`current_index`]).
pub(crate) fn page_order<'a>(index: &[u8], names: impl IntoIterator<Item = &'a String>) -> Option<Vec<String>> {
    let index = current_index(index)?;
    Some(list_paths_of(names, PAGES, &index.pages, false))
}

/// The project of `files` without its pages, as one JSON text in the store form that
/// [`join`] would read with the pages: the index and `data/` (library items restored into
/// them, `library::restore`). None when the index is not one whose files can be taken one
/// by one ([`current_index`]). For the open cache, whose pages stay as they were.
pub(crate) fn join_rest(files: &Files) -> Result<Option<Vec<u8>>, String> {
    let Some(index) = files.get(INDEX).and_then(|content| current_index(content)) else { return Ok(None) };
    let mut project = index.project;
    join_data(files, &mut project)?;
    serde_json::to_vec(&project).map(Some).map_err(unwritable)
}

/// The layout version of an index must be one this version knows. An index that
/// names none was not written by [`split`].
fn check_layout(layout: u32) -> Result<(), String> {
    match layout {
        0 => Err(tr_fmt!("The index of the project names no file layout: it was not written by OpenECraft")),
        layout if layout > LAYOUT => Err(crate::error_kind::coded(crate::error_kind::ErrorKind::NeedsUpgrade, tr_fmt!("The project was written by a newer version (file layout {})", layout))),
        _ => Ok(()),
    }
}

/// `prj` with the content of the files `names` taken from `from`: the pages, the
/// data of the fields stored apart and, for the index, the order of the pages and
/// all other data. A working copy takes over what another program changed in the
/// folder this way, also in its undo steps (`crate::history::History::rebase`).
pub fn take_over(prj: &Project, from: &Project, names: &BTreeSet<String>) -> Project {
    let index = names.contains(INDEX);
    // The data without files of its own comes with the index.
    let mut out = if index { from.clone() } else { prj.clone() };
    let theirs = |field: &str| names.iter().any(|n| n.strip_prefix("data/").and_then(|rest| rest.strip_prefix(field)).is_some_and(|end| end == ".json" || end.starts_with('/')));
    macro_rules! fields {
        ($($field:ident),*) => {
            $(match (theirs(stringify!($field)), index) {
                (true, false) => out.$field = from.$field.clone(),
                (false, true) => out.$field = prj.$field.clone(),
                _ => {}
            })*
        };
    }
    fields!(
        baselines, cables, clients, configuration, devices, electrical, field, foreign_keys, forms, harnesses, import_sources, languages, layout, mounting_marks, page_templates, parts, pct_loops, plc, plc_cards, plugs,
        preplanning, property_db, record_kinds, records, report_blocks, review, revisions, strips, structures, symbols, wiring_marks
    );
    // The pages in the order of the side the index is from; each page from the side
    // its file is from. A page whose file they removed is gone.
    let named = |id: u64| (names.contains(&format!("{PAGES}/{id}.json")), names.contains(&graphics::path(id)));
    let foreign = |id: u64| named(id) != (false, false);
    fn of(side: &Project, id: u64) -> Option<&Page> {
        side.pages.iter().find(|pg| pg.id == id)
    }
    let mut pages: Vec<Page> = Vec::new();
    // The pages of our side name their identifiers by the rows of `prj`: a rename made elsewhere
    // is in the rows of `from` only, the pages follow it ([`structure_refs::carry`]).
    let mut ours: BTreeSet<u64> = BTreeSet::new();
    // A page whose engineering or graphics file they changed takes that side from them.
    let mut found = |id: u64| match (named(id), of(prj, id), of(from, id)) {
        ((true, true), _, theirs) | ((_, _), None, theirs) => theirs.cloned(),
        ((false, false), Some(own), _) | ((false, true), Some(own), None) => {
            ours.insert(id);
            Some(own.clone())
        }
        ((false, true), Some(own), Some(theirs)) => {
            ours.insert(id);
            Some(graphics::combined(own, theirs))
        }
        ((true, false), Some(own), theirs) => theirs.map(|theirs| graphics::combined(theirs, own)),
    };
    for pg in if index { &from.pages } else { &prj.pages } {
        pages.extend(found(pg.id));
    }
    for (side, theirs) in [(prj, false), (from, true)] {
        for pg in &side.pages {
            if foreign(pg.id) == theirs && !pages.iter().any(|p| p.id == pg.id) {
                pages.extend(found(pg.id));
            }
        }
    }
    if theirs("structures") {
        let own = prj.complete();
        structure_refs::carry(&own.structures, &from.structures, pages.iter_mut().filter(|pg| ours.contains(&pg.id)));
        if !index {
            structure_refs::carry_switched_off(&own.structures, &from.structures, &mut out.model_options);
        }
        // The report blocks and pre-planning segments of our side follow the rename too.
        if !theirs("report_blocks") {
            structure_refs::carry_blocks(&own.structures, &from.structures, &mut out.report_blocks);
        }
        if !theirs("preplanning") {
            structure_refs::carry_segments(&own.structures, &from.structures, &mut out.preplanning.segments);
        }
    }
    out.pages = pages.into();
    // The working copy goes on as the client it is, after the ids of its client it now holds.
    (out.client, out.next_id, out.id_floor) = (prj.client, prj.next_id, prj.id_floor.clone());
    // Client 0 (a subproject) keeps its counter in the files: one another program raised stays.
    if prj.client == 0 && theirs(NEXT_ID) {
        out.next_id = out.next_id.max(from.next_id);
    }
    out.fix_next_id();
    // The pages and the options can come from different sides.
    crate::options::settle(&mut out);
    // Its number stays registered when the files taken over lost the client file: the
    // next save writes it again.
    if let Some(own) = prj.clients.get(prj.client).filter(|_| prj.client != 0 && out.clients.get(prj.client).is_none()) {
        out.clients.add(own.clone());
    }
    out
}

pub(crate) fn missing_file(path: &str) -> String {
    tr_fmt!("The project file {} is missing", path)
}

fn parse<'a, T: Deserialize<'a>>(files: &'a Files, path: &str) -> Result<T, String> {
    let bytes = files.get(path).ok_or_else(|| missing_file(path))?;
    serde_json::from_slice(bytes).map_err(|e| {
        if conflict_markers(bytes) && merge::client_file(path) {
            merge::client_conflict(path)
        } else if conflict_markers(bytes) {
            tr_fmt!("{} holds an unresolved merge conflict of git: the file was merged as text. Take one version of the file (git checkout --ours or --theirs), then set up the merge driver for split projects (merge_project_file) before merging again", path)
        } else {
            tr_fmt!("Not a valid project file: {}", format!("{path}: {e}"))
        }
    })
}

/// Git wrote both versions of a conflict into the file.
fn conflict_markers(bytes: &[u8]) -> bool {
    conflict_line(bytes).is_some()
}

/// The line (from 1) of the first mark git leaves where a merge kept both sides of a conflict:
/// `<<<<<<<`, `|||||||` or `>>>>>>>` alone or before a space, or `=======` (the rule of the
/// check of a project folder, `store::integrity`, which keeps a copy of it until its next change
/// takes this one).
pub fn conflict_line(bytes: &[u8]) -> Option<usize> {
    let marker = |line: &[u8]| {
        let mut line = line;
        while let Some(rest) = line.strip_suffix(b"\r") {
            line = rest;
        }
        line == b"=======" || [b"<<<<<<<", b"|||||||", b">>>>>>>"].iter().any(|m| line.strip_prefix(*m).is_some_and(|rest| rest.is_empty() || rest.starts_with(b" ")))
    };
    bytes.split(|b| *b == b'\n').position(marker).map(|at| at + 1)
}

fn raw<T: Serialize>(value: &T) -> Raw {
    serde_json::value::to_raw_value(value).unwrap_or_default()
}

/// Record files of `folder` (sorted): directly in it or in one of its subfolders,
/// without its order file and the graphics files of pages (no part file ends so: its name
/// has the hash where the number has a lower-case letter).
fn records<'a>(files: &'a Files, folder: &str) -> impl Iterator<Item = &'a String> {
    let prefix = format!("{folder}/");
    let folder = folder.to_string();
    files.range(prefix.clone()..).map(|(path, _)| path).take_while(move |path| path.starts_with(&prefix)).filter(move |path| is_record(&folder, path))
}

/// Whether `path` is a record file of `folder` ([`records`]).
fn is_record(folder: &str, path: &str) -> bool {
    let Some(name) = path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')) else { return false };
    name.ends_with(".json") && !name.ends_with(graphics::EXT) && name.matches('/').count() <= 1 && name != format!("{ORDER}.json")
}

/// File name (without extension) of the record with this key. Keys are device tags and
/// names (and the part numbers of layouts before 6, [`old_part_path`]; since 6 a part file is
/// named by [`part_file::stem`]): characters that are not safe in file names are replaced,
/// the hash keeps the names of different keys apart (also on file systems that ignore case).
pub(crate) fn file_stem(key: &str) -> String {
    let name: String = key.chars().take(48).map(|c| if c.is_ascii_alphanumeric() || "-_+=.".contains(c) { c } else { '_' }).collect();
    format!("{name}~{}", &sha256(key.as_bytes())[..8])
}

/// Path of the record file `stem` of a list in `folder`: a part file's stem names its prefix
/// folder (`SIE/3RT2015-1BB41`, [`part_file::stem`]), others go by [`record_path`].
pub(crate) fn list_path(folder: &str, stem: &str, spread: bool) -> String {
    if stem.contains('/') {
        format!("{folder}/{stem}.json")
    } else {
        record_path(folder, stem, spread)
    }
}

/// The file of the part `number` as layouts before 6 named it
/// (`data/parts/<x>/<name>~<hash>.json`).
pub(crate) fn old_part_path(number: &str) -> String {
    record_path(PARTS, &file_stem(number), true)
}

/// Path of the record file `stem` of `folder`. A project has thousands of devices:
/// `spread` puts their files into 16 folders, by the first digit of the hash in the name
/// or the last hex digit of an id. Parts went so too before layout 6 ([`old_part_path`]);
/// since then they are in the folders of their prefixes ([`list_path`]).
pub(crate) fn record_path(folder: &str, stem: &str, spread: bool) -> String {
    if !spread {
        return format!("{folder}/{stem}.json");
    }
    let digit = match stem.rsplit_once('~') {
        Some((_, hash)) => hash.chars().next().unwrap_or('0'),
        None => char::from_digit((stem.parse::<u64>().unwrap_or(0) & 15) as u32, 16).unwrap_or('0'),
    };
    format!("{folder}/{digit}/{stem}.json")
}

/// The SHA-256 of `bytes` in lowercase hex, as [`embedded_path`] names a file by it.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// One file per entry of a map (the entry as a map of its own); none if `raw` is
/// not a map or two keys give the same file.
fn split_map(raw: &RawValue, folder: &str) -> Option<Files> {
    let entries: BTreeMap<String, &RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut files = Files::new();
    for (key, value) in entries {
        let path = record_path(folder, &file_stem(&key), true);
        if files.insert(path, canonical(&BTreeMap::from([(key, value)])).ok()?).is_some() {
            return None;
        }
    }
    Some(files)
}

/// One file per record of a list, named by the number `key` of the record; none if
/// `raw` is not a list of records with a unique number.
fn split_numbered(raw: &RawValue, key: &str, folder: &str) -> Option<Files> {
    let list: Vec<&RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut files = Files::new();
    for record in list {
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(record.get()).ok()?;
        let number: u64 = serde_json::from_str(fields.get(key)?.get()).ok()?;
        if files.insert(record_path(folder, &number.to_string(), false), canonical(&record).ok()?).is_some() {
            return None;
        }
    }
    Some(files)
}

/// The records of [`split_numbered`] sorted by their number `key`.
fn join_numbered(files: &Files, folder: &str, key: &str) -> Result<Option<Raw>, String> {
    let mut list: Vec<(u64, Raw)> = Vec::new();
    for path in records(files, folder).filter(|path| !path[folder.len() + 1..].contains('/')) {
        let record: Raw = parse(files, path)?;
        let number = serde_json::from_str::<BTreeMap<String, &RawValue>>(record.get()).ok().and_then(|f| serde_json::from_str::<u64>(f.get(key)?.get()).ok()).unwrap_or(u64::MAX);
        list.push((number, record));
    }
    list.sort_by_key(|(number, _)| *number);
    Ok((!list.is_empty()).then(|| raw(&list.into_iter().map(|(_, record)| record).collect::<Vec<_>>())))
}

/// One file per record of a list (a [`Rule::List`] or the parts) and the file names in the
/// order of the list; none if `raw` is not a list of records with a unique key.
fn split_list(raw: &RawValue, rule: &Rule, folder: &str) -> Option<(Files, Vec<String>)> {
    let key = match rule {
        Rule::List(key) => *key,
        _ => PART_KEY,
    };
    let list: Vec<&RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut files = Files::new();
    let mut order = Vec::new();
    for record in list {
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(record.get()).ok()?;
        let value = fields.get(key)?.get();
        let stem = match serde_json::from_str::<String>(value) {
            Ok(text) if *rule == Rule::Part => part_file::stem(&text),
            Ok(text) => file_stem(&text),
            Err(_) if *rule != Rule::Part && !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) => value.to_string(),
            Err(_) => return None,
        };
        if files.insert(list_path(folder, &stem, true), canonical(&record).ok()?).is_some() {
            return None;
        }
        order.push(stem);
    }
    Some((files, order))
}

/// The records of a list: those of `order`, then the other files of the folder
/// (records added by hand or by a merge that left the order alone).
fn join_list(files: &Files, folder: &str, order: &[String], spread: bool) -> Result<Vec<Raw>, String> {
    list_paths(files, folder, order, spread).iter().map(|path| parse(files, path)).collect()
}

/// The parts of [`join_list`]. A part whose number also has its file of this layout is not read
/// from its file of a layout before 6 ([`old_part_path`]): a merge of a branch of each layout, or
/// another program that changed the old file of a folder being upgraded, leaves both, and the
/// project holds the part once, as the file of this layout has it. The next save that writes the
/// parts removes the old file.
fn join_parts(files: &Files, order: &[String]) -> Result<Vec<Raw>, String> {
    let paths = list_paths(files, PARTS, order, true);
    let list: Vec<Raw> = paths.iter().map(|path| parse(files, path)).collect::<Result<_, _>>()?;
    // Only files of the older names can hold a part a second time.
    if !paths.iter().any(|path| old_part_file(path)) {
        return Ok(list);
    }
    let numbers: Vec<Option<String>> = list.iter().map(|record| part_number(record.get().as_bytes())).collect();
    let new: BTreeSet<&String> = paths.iter().zip(&numbers).filter_map(|(path, number)| number.as_ref().filter(|n| *path == list_path(PARTS, &part_file::stem(n), true))).collect();
    let old = |path: &String, number: &Option<String>| number.as_ref().is_some_and(|n| new.contains(n) && *path == old_part_path(n));
    let keep: Vec<bool> = paths.iter().zip(&numbers).map(|(path, number)| !old(path, number)).collect();
    Ok(list.into_iter().zip(keep).filter_map(|(record, keep)| keep.then_some(record)).collect())
}

/// The number of the part a record holds (none: it holds none).
fn part_number(content: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Numbered {
        number: String,
    }
    serde_json::from_slice::<Numbered>(content).ok().map(|n| n.number)
}

/// The paths of the records of [`join_list`].
fn list_paths(files: &Files, folder: &str, order: &[String], spread: bool) -> Vec<String> {
    list_paths_of(files.keys(), folder, order, spread)
}

/// [`list_paths`] of the files named `names`: the paths of `order`, then the other record
/// files of the folder among `names` ([`is_record`]) in the order of their names.
fn list_paths_of<'a>(names: impl IntoIterator<Item = &'a String>, folder: &str, order: &[String], spread: bool) -> Vec<String> {
    let ordered: Vec<String> = order.iter().map(|stem| list_path(folder, stem, spread)).collect();
    let listed: BTreeSet<&String> = ordered.iter().collect();
    let other: BTreeSet<&String> = names.into_iter().filter(|path| is_record(folder, path) && !listed.contains(path)).collect();
    ordered.iter().cloned().chain(other.into_iter().cloned()).collect()
}

/// The text of an id in the files: `client.counter` (`"3.17"`).
pub fn id_key(id: u64) -> String {
    format!("{}.{}", objectid::client_of(id), objectid::counter_of(id))
}

/// The id of a text of [`id_key`].
pub fn parse_id_key(key: &str) -> Option<u64> {
    let (client, counter) = key.split_once('.')?;
    let (client, counter) = (client.parse::<u16>().ok()?, counter.parse::<u64>().ok()?);
    (counter <= objectid::COUNTER_MAX && id_key(objectid::make(client, counter)) == key).then(|| objectid::make(client, counter))
}

/// The group file of the record `id` of the folder of a kind: the range of [`GROUP`]
/// counters of its client that holds it (`data/cables/0.16-31.json`), of [`ROWS_GROUP`] for
/// the values.
pub fn group_path(folder: &str, id: u64) -> String {
    let size = if folder.rsplit('/').next() == Some(ROWS) { ROWS_GROUP } else { GROUP };
    let first = objectid::counter_of(id) / size * size;
    format!("{folder}/{}.{first}-{}.json", objectid::client_of(id), first + size - 1)
}

/// The file of the record `id` when it is too large for its group (`data/cables/0.52.json`).
pub fn alone_path(folder: &str, id: u64) -> String {
    format!("{folder}/{}.json", id_key(id))
}

/// The `id` of a record (none: it has none).
fn record_id(record: &RawValue) -> Option<u64> {
    #[derive(Deserialize)]
    struct Id {
        id: u64,
    }
    serde_json::from_str::<Id>(record.get()).ok().map(|r| r.id)
}

/// The records of a group file keyed by id, in the order of their ids. Read, the order of
/// the file is kept (the merge driver writes the records as the file has them).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Group<T>(pub Vec<(String, T)>);

impl<T: Serialize> Serialize for Group<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut sorted: Vec<&(String, T)> = self.0.iter().collect();
        sorted.sort_by_key(|(key, _)| (parse_id_key(key).unwrap_or(u64::MAX), key.clone()));
        let mut map = s.serialize_map(Some(sorted.len()))?;
        for (key, value) in sorted {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Group<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for V<T> {
            type Value = Group<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("records keyed by id")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Group<T>, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Group(entries))
            }
        }
        d.deserialize_map(V(std::marker::PhantomData))
    }
}

/// The group files of a list of records with an `id` and the ids in the order of the list;
/// none if `raw` is not such a list or an id repeats. A record above [`ALONE_ABOVE`] has a
/// file of its own, and keeps it down to [`BACK_BELOW`] where `present` has it.
fn split_group(raw: &RawValue, folder: &str, present: Present) -> Option<(Files, Vec<String>)> {
    let list: Vec<&RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut groups: BTreeMap<String, Vec<(u64, Vec<u8>)>> = BTreeMap::new();
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    for record in list {
        // An id the text `client.counter` does not hold (bit 63 set) would share its key.
        let id = record_id(record).filter(|id| keyed(*id))?;
        if !seen.insert(id) {
            return None;
        }
        // Each record is written once: its bytes give its size and go into its file.
        let bytes = canonical(&record).ok()?;
        groups.entry(record_place(folder, id, bytes.len(), present)).or_default().push((id, bytes));
        order.push(id_key(id));
    }
    Some((group_files(groups), order))
}

/// The file of the record `id` of `size` bytes: its group file, or the file of its own above
/// [`ALONE_ABOVE`], and down to [`BACK_BELOW`] where `present` has it.
fn record_place(folder: &str, id: u64, size: usize, present: Present) -> String {
    let alone = alone_path(folder, id);
    if size > ALONE_ABOVE || (size >= BACK_BELOW && present(&alone)) {
        alone
    } else {
        group_path(folder, id)
    }
}

/// The group files of the records by their file.
fn group_files(groups: BTreeMap<String, Vec<(u64, Vec<u8>)>>) -> Files {
    groups
        .into_iter()
        .map(|(path, mut records)| {
            records.sort_by_key(|(id, _)| *id);
            (path, group_file(&records))
        })
        .collect()
}

/// The files of a table by device ([`BY_DEVICE`]; a map keyed `~17` in the store form): the row of a
/// device in the group file of its id, keyed `client.counter` as the records of [`split_group`], a
/// large one in a file of its own; the row of a key that names no id (a device without one, a text
/// another program wrote) in a file of its own named by the key, as [`Rule::Map`] writes it. None if
/// `raw` is not a map or two keys give the same file.
fn split_by_device(raw: &RawValue, folder: &str, present: Present) -> Option<Files> {
    use crate::model::device_ref;
    let entries: BTreeMap<String, &RawValue> = serde_json::from_str(raw.get()).ok()?;
    let mut groups: BTreeMap<String, Vec<(u64, Vec<u8>)>> = BTreeMap::new();
    let mut files = Files::new();
    for (key, value) in entries {
        // Only the key the store form writes for an id: `~017` would share the record of `~17`.
        match device_ref::key_id(&key).filter(|(id, pin)| pin.is_none() && keyed(*id) && device_ref::id_key(*id, None) == key) {
            Some((id, _)) => {
                let bytes = canonical(&value).ok()?;
                groups.entry(record_place(folder, id, bytes.len(), present)).or_default().push((id, bytes));
            }
            None => {
                if files.insert(record_path(folder, &file_stem(&key), true), canonical(&BTreeMap::from([(key, value)])).ok()?).is_some() {
                    return None;
                }
            }
        }
    }
    files.extend(group_files(groups));
    Some(files)
}

/// The rows of a table by device of [`split_by_device`], keyed as the store form has them (`~17`, a
/// text): those of the files of a row each (keyed by text, or a file of layout 9 and before), then
/// those of the group files, which win where both hold a row (a merge of a branch of each layout).
fn join_by_device(files: &Files, folder: &str) -> Result<Option<Raw>, String> {
    let (mut rows, mut grouped) = (Fields::new(), Fields::new());
    for path in records(files, folder) {
        if path[folder.len() + 1..].contains('/') {
            rows.extend(parse::<Fields>(files, path)?);
        } else {
            let Group(records) = parse::<Group<Raw>>(files, path)?;
            grouped.extend(records.into_iter().map(|(key, row)| (parse_id_key(&key).map_or(key, |id| crate::model::device_ref::id_key(id, None)), row)));
        }
    }
    rows.extend(grouped);
    Ok((!rows.is_empty()).then(|| raw(&rows)))
}

/// Whether the text of [`id_key`] names `id` alone.
fn keyed(id: u64) -> bool {
    objectid::make(objectid::client_of(id), objectid::counter_of(id)) == id
}

/// The group file of records written by [`canonical`] (sorted by id): what [`canonical`]
/// writes of the [`Group`], each record indented one level.
fn group_file(records: &[(u64, Vec<u8>)]) -> Vec<u8> {
    if records.is_empty() {
        return EMPTY_GROUP.as_bytes().to_vec();
    }
    let mut out = b"{\n".to_vec();
    for (at, (id, bytes)) in records.iter().enumerate() {
        out.extend_from_slice(format!("  \"{}\": ", id_key(*id)).as_bytes());
        let text = bytes.strip_suffix(b"\n").unwrap_or(bytes);
        for (n, line) in text.split(|b| *b == b'\n').enumerate() {
            if n > 0 {
                out.extend_from_slice(b"\n  ");
            }
            out.extend_from_slice(line);
        }
        out.extend_from_slice(if at + 1 < records.len() { b",\n" } else { b"\n" });
    }
    out.extend_from_slice(b"}\n");
    out
}

/// A group file whose last record went: kept while the store has it, so that a branch that adds
/// a record to its range and one that removes its last record both change the file (git hands a
/// file one side removed and the other changed to no merge driver).
const EMPTY_GROUP: &str = "{}\n";

/// Whether `name` is a group file of a range (`data/cables/0.16-31.json`), not the file of one
/// record or the order.
fn range_file(name: &str) -> bool {
    group_kind(name).is_some() && name.matches('/').count() == 2 && name.rsplit('/').next().is_some_and(|file| file.contains('-'))
}

/// Whether `name` is a record file of a grouped kind as a layout before 5 wrote it
/// (`data/cables/<x>/<id>.json`).
pub fn ungrouped_file(name: &str) -> bool {
    group_kind(name).is_some() && name.matches('/').count() == 3 && name.ends_with(".json")
}

/// The group files the store has (`held`) that `files` no longer writes while it writes their
/// kind (its order): each is kept as an empty group ([`EMPTY_GROUP`]).
pub fn emptied_groups<'a>(held: impl IntoIterator<Item = &'a String>, files: &Files) -> Files {
    held.into_iter()
        .filter(|name| range_file(name) && !files.contains_key(*name) && group_kind(name).is_some_and(|kind| kind_written(kind, files)))
        .map(|name| (name.clone(), EMPTY_GROUP.as_bytes().to_vec()))
        .collect()
}

/// The group files the store has (`held`) of a kind whose order a commit removes (`removed`)
/// and does not write (`written`), beside those `removed` names: the kind has no records left
/// in group files, so the group files kept empty ([`emptied_groups`]), which no split names,
/// go too. A table by device has no order: a commit that removes files of it and writes none emptied
/// it (a fold of some rows writes one while the table has any, `store::device_rows`). `held` is not
/// walked when no kind goes.
pub fn groups_of_emptied_kinds<'a>(held: impl IntoIterator<Item = &'a String>, removed: &BTreeSet<String>, written: &Files) -> BTreeSet<String> {
    let gone: BTreeSet<&str> = removed
        .iter()
        .filter_map(|name| group_kind(name).filter(|kind| BY_DEVICE.contains(kind) || *name == format!("data/{kind}/{ORDER}.json")))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|kind| !kind_written(kind, written))
        .collect();
    if gone.is_empty() {
        return BTreeSet::new();
    }
    held.into_iter()
        .filter(|name| range_file(name) && !removed.contains(*name) && !written.contains_key(*name) && group_kind(name).is_some_and(|kind| gone.contains(kind)))
        .cloned()
        .collect()
}

/// Whether `files` write the records of the grouped kind `kind` (or of the parts): its order, or any
/// file of a table by device, which has none ([`BY_DEVICE`]).
pub fn kind_written(kind: &str, files: &Files) -> bool {
    let folder = format!("data/{kind}/");
    files.contains_key(&format!("{folder}{ORDER}.json")) || (BY_DEVICE.contains(&kind) && files.range(folder.clone()..).next().is_some_and(|(name, _)| name.starts_with(&folder)))
}

/// The rows of a table by device: tag and id.
type TagIds<'a> = Vec<(&'a String, Option<u64>)>;

/// The files of the grouped kinds a store may hold for the records of `projects` that `files`
/// does not write while it writes their kind (it is not `kept`): the group file and the file of
/// its own of each id, and the record file of a layout before 5; the part files of a layout
/// before 6; and the files of the rows of the tables by device named by their tags, of a layout
/// before 9, or by their ids, of layout 9 ([`BY_DEVICE`]), and the group file and the file of its own
/// of the id of each. A commit removes those the store has: a copy a merge left in another file, a file
/// of an older layout a merge brought in.
pub fn grouped_leftovers(projects: &[&Project], files: &Files, kept: &Kept) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if !kept.covers(&format!("{PARTS}/{ORDER}.json")) {
        let old = projects.iter().flat_map(|prj| &prj.parts).map(|part| old_part_path(&part.number));
        out.extend(old.filter(|path| !files.contains_key(path)));
    }
    for prj in projects {
        // The rows of the tables by device in files named by their tags (layout 8 and before) or ids
        // (layout 9), and in the group files of their ids.
        let id_of = |id: Option<u64>| id.filter(|id| !crate::model::by_device::is_pending(*id) && keyed(*id));
        let tables: [(&str, TagIds); 4] = [
            ("devices", prj.devices.keys().map(|tag| (tag, id_of(prj.devices.id_of(tag.as_str())))).collect()),
            ("strips", prj.strips.keys().map(|tag| (tag, id_of(prj.strips.id_of(tag.as_str())))).collect()),
            ("plugs", prj.plugs.keys().map(|tag| (tag, id_of(prj.plugs.id_of(tag.as_str())))).collect()),
            ("plc_cards", prj.plc_cards.keys().map(|tag| (tag, id_of(prj.plc_cards.id_of(tag.as_str())))).collect()),
        ];
        for id in kept.devices.iter().flat_map(|(ids, _)| ids) {
            let by_tag = prj.names.tag_of(*id).map(|tag| record_path("data/devices", &file_stem(tag), true));
            out.extend(device_files(*id).into_iter().chain(by_tag).filter(|path| !files.contains_key(path)));
        }
        for (field, rows) in tables {
            let folder = format!("data/{field}");
            if kept.covers(&format!("{folder}/{ORDER}.json")) {
                continue;
            }
            for (tag, id) in rows {
                let mut paths = vec![record_path(&folder, &file_stem(tag), true)];
                if let Some(id) = id {
                    paths.extend([record_path(&folder, &file_stem(&crate::model::device_ref::id_key(id, None)), true), group_path(&folder, id), alone_path(&folder, id)]);
                }
                out.extend(paths.into_iter().filter(|path| !files.contains_key(path) && !kept.covers(path)));
            }
        }
        let ids = prj.cables.iter().map(|c| ("cables", c.id)).chain(prj.harnesses.iter().map(|h| ("harnesses", h.id)));
        for (kind, id) in ids {
            let folder = format!("data/{kind}");
            if kept.covers(&format!("{folder}/{ORDER}.json")) {
                continue;
            }
            let mut paths = vec![record_path(&folder, &id.to_string(), true)];
            if keyed(id) {
                paths.extend([group_path(&folder, id), alone_path(&folder, id)]);
            }
            out.extend(paths.into_iter().filter(|path| !files.contains_key(path)));
        }
    }
    out
}

/// What a record file of a layout before 5 (`name`, holding `content`) is to the files of this
/// layout `files` (none: `name` is no such file).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ungrouped {
    /// `files` hold the same record in a group file: the old file can go.
    Same,
    /// `files` hold the record with other values: removing the old file loses them.
    Other,
    /// `files` do not hold the record.
    Absent,
}

/// Whether `name` may be a part file of a layout before 6 (`data/parts/<x>/<name>~<hash>.json`,
/// [`old_part_path`]); [`ungrouped`] tells by the number it holds.
pub fn old_part_file(name: &str) -> bool {
    let Some((folder, file)) = name.strip_prefix(PARTS_FOLDER).and_then(|rest| rest.split_once('/')) else { return false };
    folder.len() == 1 && folder.bytes().all(|b| b.is_ascii_hexdigit()) && !file.contains('/') && file.strip_suffix(".json").is_some_and(|stem| stem.contains('~'))
}

/// The kind of a record file of an older layout ([`ungrouped`]): a grouped kind or `parts`.
pub fn older_kind(name: &str) -> Option<&'static str> {
    group_kind(name).or_else(|| name.starts_with(PARTS_FOLDER).then_some("parts"))
}

/// [`Ungrouped`] of the record file `name` with `content`: a record file of a grouped kind of a
/// layout before 5 against its group file, or a part file of a layout before 6 against the file
/// of its number.
pub fn ungrouped(name: &str, content: &[u8], files: &Files) -> Option<Ungrouped> {
    if old_part_file(name) {
        let number = part_number(content).filter(|number| old_part_path(number) == name)?;
        let record: Raw = serde_json::from_slice(content).ok()?;
        let ours = files.get(&list_path(PARTS, &part_file::stem(&number), true)).and_then(|file| serde_json::from_slice::<Raw>(file).ok());
        return Some(match ours {
            None => Ungrouped::Absent,
            Some(ours) if canonical(&ours).ok() == canonical(&record).ok() => Ungrouped::Same,
            Some(_) => Ungrouped::Other,
        });
    }
    if !ungrouped_file(name) {
        return None;
    }
    let kind = group_kind(name)?;
    if BY_DEVICE.contains(&kind) {
        return ungrouped_row(kind, content, files);
    }
    let record: Raw = serde_json::from_slice(content).ok()?;
    let id = record_id(&record).filter(|id| keyed(*id))?;
    let folder = format!("data/{kind}");
    let key = id_key(id);
    let held = [group_path(&folder, id), alone_path(&folder, id)].into_iter().filter_map(|path| files.get(&path)).filter_map(|file| serde_json::from_slice::<Group<Raw>>(file).ok()).find_map(|group| group.0.into_iter().find(|(k, _)| *k == key));
    Some(match held {
        None => Ungrouped::Absent,
        Some((_, ours)) if canonical(&ours).ok() == canonical(&record).ok() => Ungrouped::Same,
        Some(_) => Ungrouped::Other,
    })
}

/// [`ungrouped`] of the file of a row of a table by device of layout 9 (`{"~17": {…}}`) against the
/// group file of the id; none for a row keyed by text, whose file this layout writes too.
fn ungrouped_row(kind: &str, content: &[u8], files: &Files) -> Option<Ungrouped> {
    let mut rows = serde_json::from_slice::<Fields>(content).ok()?.into_iter();
    let ((key, row), None) = (rows.next()?, rows.next()) else { return None };
    let id = crate::model::device_ref::key_id(&key).filter(|(id, pin)| pin.is_none() && keyed(*id))?.0;
    let folder = format!("data/{kind}");
    let key = id_key(id);
    let held = [group_path(&folder, id), alone_path(&folder, id)].into_iter().filter_map(|path| files.get(&path)).filter_map(|file| serde_json::from_slice::<Group<Raw>>(file).ok()).find_map(|group| group.0.into_iter().find(|(k, _)| *k == key));
    Some(match held {
        None => Ungrouped::Absent,
        Some((_, ours)) if canonical(&ours).ok() == canonical(&row).ok() => Ungrouped::Same,
        Some(_) => Ungrouped::Other,
    })
}

/// The records of [`split_group`]: those of the order, then the others by id. Reads the
/// record files of a layout before 5 too (`data/cables/<x>/<id>.json`, the order naming
/// them by the number of the id). A record in two files (a merge that moved it and
/// changed it) is read twice: the verification of the project reports the id used twice.
fn join_group(files: &Files, folder: &str) -> Result<Option<Raw>, String> {
    let order_file = format!("{folder}/{ORDER}.json");
    let order: Vec<String> = if files.contains_key(&order_file) { parse(files, &order_file)? } else { Vec::new() };
    let mut by_id: BTreeMap<u64, Vec<Raw>> = BTreeMap::new();
    for path in records(files, folder) {
        if path[folder.len() + 1..].contains('/') {
            let record: Raw = parse(files, path)?;
            by_id.entry(record_id(&record).unwrap_or(u64::MAX)).or_default().push(record);
        } else {
            let Group(records) = parse::<Group<Raw>>(files, path)?;
            for (key, record) in records {
                let id = record_id(&record).or_else(|| parse_id_key(&key)).unwrap_or(u64::MAX);
                by_id.entry(id).or_default().push(record);
            }
        }
    }
    let mut list = Vec::new();
    for key in &order {
        let id = parse_id_key(key).or_else(|| key.parse().ok());
        list.extend(id.and_then(|id| by_id.remove(&id)).into_iter().flatten());
    }
    list.extend(by_id.into_values().flatten());
    Ok((!list.is_empty()).then(|| raw(&list)))
}

/// The drawing of the graphics file `content` of a page on disk (plan 3.27, section 6), its
/// embedded files taken from `embedded` (`files/<name>`); an error names what is missing or
/// cannot be read, or a field that is none of the graphics: the open of the project keeps it
/// with the page (`graphics::unknown_fields`), here it would be lost.
pub(crate) fn read_drawing(content: &[u8], embedded: &Files) -> Result<crate::model::page_graphics::Drawing, String> {
    if graphics::unknown_fields(content) {
        return Err(tr("It holds data of a newer version of OpenECraft: open the project again").to_string());
    }
    let encoded: BTreeMap<String, Shared<String>> = embedded.iter().map(|(path, bytes)| (path.clone(), base64_encode(bytes).into())).collect();
    let missing = Rc::new(RefCell::new(None::<String>));
    let noted = missing.clone();
    let reader = move |stored: &str| {
        let path = stored.strip_prefix(FILE_REF)?;
        let data = encoded.get(path).cloned();
        if data.is_none() {
            noted.borrow_mut().get_or_insert_with(|| path.to_string());
        }
        data
    };
    let read = with_reader(Box::new(reader), || serde_json::from_slice::<Graphics>(content)).map_err(|e| e.to_string())?;
    let missing = missing.borrow_mut().take();
    match missing {
        Some(path) => Err(missing_file(&path)),
        None => Ok(read.into_drawing()),
    }
}

/// The graphics file of drawn fields `g` as the split files write it (its embedded files
/// apart, named by their content): what the hash of a graphics file on disk is compared with.
pub fn graphics_file(g: crate::model::PageGraphics<'_>) -> Result<Vec<u8>, String> {
    let sink = Rc::new(RefCell::new(Files::new()));
    let taken = sink.clone();
    with_writer(Box::new(move |doc| take_out(doc, &mut taken.borrow_mut())), || structure_refs::pages_scope(|| canonical(&Graphics::from(g))))
}

/// The pages: each page file joined with its graphics file, if it has one.
fn join_pages(files: &Files, order: &[String]) -> Result<Vec<Raw>, String> {
    let mut pages = Vec::new();
    for path in list_paths(files, PAGES, order, false) {
        let drawn = format!("{}{}", path.strip_suffix(".json").unwrap_or(&path), graphics::EXT);
        if !files.contains_key(&drawn) {
            pages.push(parse(files, &path)?);
            continue;
        }
        let mut page: Fields = parse(files, &path)?;
        graphics::join_into(&mut page, parse(files, &drawn)?, &path, &drawn)?;
        pages.push(raw(&page));
    }
    Ok(pages)
}

/// Whether `name` (without `files/`) is the name [`embedded_path`] gives an embedded file:
/// a SHA-256 hash in lowercase hex, a dot and an extension of 1 to 8 lowercase letters and
/// digits. The open cache reads only these from `documents/`.
pub fn is_embedded_name(name: &str) -> bool {
    let Some((hash, ext)) = name.split_once('.') else { return false };
    hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && (1..=8).contains(&ext.len())
        && ext.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

/// Whether `name` (without `files/`) can name a file of `documents/` at all: one plain
/// component, no folder, `..`, drive or stream (`:`). Any version may have written such a
/// name; [`is_embedded_name`] is the one this version gives.
pub fn is_document_name(name: &str) -> bool {
    let mut parts = std::path::Path::new(name).components();
    !name.contains(['/', '\\', ':']) && matches!((parts.next(), parts.next()), (Some(std::path::Component::Normal(_)), None))
}

/// The embedded files (`files/<name>`, [`is_document_name`]) the JSON `content` names.
pub fn named_embedded(content: &[u8]) -> BTreeSet<String> {
    let Ok(text) = std::str::from_utf8(content) else { return BTreeSet::new() };
    embedded_refs(text).into_iter().filter(|name| is_document_name(name)).map(|name| format!("{EMBEDDED}{name}")).collect()
}

/// The names (without `files/`) of the embedded files the JSON `text` names, as written:
/// [`join`] takes any its files hold, a folder reads only [`is_document_name`] ones.
fn embedded_refs(text: &str) -> Vec<&str> {
    let named = format!("\"{FILE_REF}{EMBEDDED}");
    text.match_indices(&named).map(|(at, _)| text[at + named.len()..].split('"').next().unwrap_or_default()).collect()
}

/// The hash and the path (`files/<hash>.<ext>`) of an embedded file.
pub fn embedded_path(ext: &str, bytes: &[u8]) -> (String, String) {
    let ext: String = ext.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>().to_ascii_lowercase();
    let hash = sha256(bytes);
    let path = format!("{EMBEDDED}{hash}.{}", if ext.is_empty() { "bin" } else { &ext });
    (hash, path)
}

/// Reads the embedded file `path` of a folder. A folder from somebody else may hold a link to any
/// file of the user in its place, which archives and copies would take along: behind a link (the
/// file or its folder) only the content the name is the hash of counts, any other as missing.
pub(crate) fn read_embedded(fs: &dyn FileSystem, path: &Path) -> std::io::Result<Vec<u8>> {
    let content = fs.read(path)?;
    let named = || path.file_stem().is_some_and(|hash| hash.eq_ignore_ascii_case(sha256(&content)));
    if embedded_linked(fs, path) && !named() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    Ok(content)
}

/// Whether [`read_embedded`] finds the file `path`; it is read only behind a link.
pub(crate) fn has_embedded(fs: &dyn FileSystem, path: &Path) -> bool {
    fs.is_file(path) && (!embedded_linked(fs, path) || read_embedded(fs, path).is_ok())
}

fn embedded_linked(fs: &dyn FileSystem, path: &Path) -> bool {
    fs.link_target(path).is_some() || path.parent().is_some_and(|dir| fs.link_target(dir).is_some())
}

/// Refuses the link `path` in the project folder `dir` that leads out of it ([`fsys::leads_out`]).
/// A folder from somebody else may hold a link to any file of the user: what reads as project data
/// there would get into the project, and from there into archives, copies and exports.
pub(crate) fn refuse_link(fs: &dyn FileSystem, dir: &Path, path: &Path) -> Result<(), String> {
    if !fsys::leads_out(fs, dir, path) {
        return Ok(());
    }
    Err(link_refused(fs, path))
}

/// Why the link `path` out of the project folder is refused ([`refuse_link`]).
pub(crate) fn link_refused(fs: &dyn FileSystem, path: &Path) -> String {
    // With the separators of the platform.
    let shown = |path: &Path| fsys::display_path(&path.components().collect::<std::path::PathBuf>());
    let (link, target) = (shown(path), shown(&fsys::written_path(fs, path)));
    tr_fmt!("{} is a link that leads out of the project folder, to {}. It is not followed: what lies there would get into the archives, copies and exports of the project. Put the file or folder itself in the place of the link; to keep the project on another drive, move the whole project folder there and make a link to it.", link, target)
}

/// [`refuse_link`] for every link on the way from the project folder `dir` to its files or folders
/// `names` (paths in it), each looked at once.
pub(crate) fn refuse_links<'a>(fs: &dyn FileSystem, dir: &Path, names: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    let mut looked = BTreeSet::new();
    for name in names {
        for end in name.match_indices('/').map(|(at, _)| at).chain([name.len()]) {
            let path = dir.join(&name[..end]);
            if looked.insert(&name[..end]) && fs.link_target(&path).is_some() {
                refuse_link(fs, dir, &path)?;
            }
        }
    }
    Ok(())
}

/// Moves the content of an embedded file into `files`; returns what the JSON holds
/// in its place (none: the content, if it is empty or cannot be decoded).
fn take_out(doc: &Document, files: &mut Files) -> Option<String> {
    if doc.data.is_empty() {
        return None;
    }
    let bytes = doc.bytes().ok()?;
    let path = embedded_path(&doc.extension(), &bytes).1;
    files.insert(path.clone(), bytes);
    Some(format!("{FILE_REF}{path}"))
}

#[cfg(test)]
mod tests;
