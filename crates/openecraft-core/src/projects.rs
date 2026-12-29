//! Project database: an index of project files (properties, size, check result) to
//! find projects by text or property value, and batch operations that change
//! project properties in many project files at once, in memory ([`Entry::read`],
//! [`Batch::apply_to_file`]) or on disk ([`Entry::load`], [`Batch::apply_on_disk`]).

use openecraft_i18n::{tr, tr_fmt};
use crate::archive;
use crate::engine::{self, ClientId, Op, Origin, Txn};
use crate::error_kind::{coded, ErrorKind};
use crate::model::Project;
use crate::properties::{self, Object};
use crate::fsys;
use crate::store::history::Writer;
use crate::store::layout::working_key;
use crate::store::{fold, journal_history, local, replay};
use crate::store::{is_split_index, ArchiveStore, FolderStore, Loaded, ProjectFolderStore, ProjectStore};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How a batch draws the PDF of an archive it writes: the writer and the reports of the project.
pub type PdfWith<'a> = (archive::PdfWriter, &'a dyn Fn(&Project) -> archive::Reports);

/// File extensions of project files, archives and the index files of split projects.
pub const EXTENSIONS: [&str; 4] = ["oec", archive::ARCHIVE_EXT, crate::storage::INDEX_EXT, crate::store::layout::EXT];

/// Fields of the project information that batch operations and queries know by name.
pub const FIELDS: [&str; 6] = ["name", "description", "company", "creator", "date", "revision"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub description: String,
    pub company: String,
    pub creator: String,
    pub date: String,
    pub revision: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
    pub pages: usize,
    pub devices: usize,
    #[serde(with = "crate::model::file_format::shown")]
    pub format: crate::model::FileFormat,
    pub archive: bool,
    /// Subproject: the name of the main project.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub parent: String,
    /// Subprojects that are out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subprojects_out: Vec<String>,
    /// Verified: errors and warnings of the verification and the checks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<(usize, usize)>,
    /// Why the file could not be read.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

impl Entry {
    /// Index entry of a project file (`verify`: also runs the verification with the analysis it builds).
    pub fn read(path: &str, bytes: &[u8], verify: Option<crate::verify::Analyse>) -> Entry {
        match archive::read_project(bytes) {
            Ok((prj, conv)) => {
                let mut e = Entry::of(path, &prj, verify);
                e.format = conv.from;
                e.archive = archive::is_archive(bytes);
                e
            }
            Err(error) => Entry { path: path.into(), error, ..Default::default() },
        }
    }

    /// Index entry of a file found on disk: a project file or archive, or the index
    /// of a split project (read with its folder).
    pub fn load(path: &str, verify: Option<crate::verify::Analyse>) -> Entry {
        let file = std::path::Path::new(path);
        let failed = |error: String| Entry { path: path.into(), error, ..Default::default() };
        if is_split_index(file) {
            return match FolderStore::open(file).and_then(|s| s.peek()) {
                Ok(Loaded { project: prj, conversion: conv, .. }) => Entry { format: conv.from, ..Entry::of(path, &prj, verify) },
                Err(error) => failed(error),
            };
        }
        if crate::store::layout::is_manifest(file) {
            // An index reads the folder only: it writes no open cache (`ProjectFolder::peek`).
            return match ProjectFolderStore::open(file).and_then(|f| f.peek()) {
                Ok(Loaded { project: prj, conversion: conv, .. }) => Entry { format: conv.from, ..Entry::of(path, &prj, verify) },
                Err(error) => failed(error),
            };
        }
        match std::fs::read(file) {
            Ok(bytes) => Entry::read(path, &bytes, verify),
            Err(e) => failed(tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e))),
        }
    }

    pub fn of(path: &str, prj: &Project, verify: Option<crate::verify::Analyse>) -> Entry {
        let i = &prj.info;
        let verified = verify.map(|analyse| {
            let v = crate::verify::verify_with(prj, &analyse(prj));
            let sev = crate::issue::Severity::Error;
            (v.count(sev) + v.check_errors, v.count(crate::issue::Severity::Warning) + v.check_warnings)
        });
        Entry {
            path: path.into(),
            name: i.name.clone(),
            description: i.description.clone(),
            company: i.company.clone(),
            creator: i.creator.clone(),
            date: i.date.clone(),
            revision: i.revision.clone(),
            properties: i.properties.clone(),
            pages: prj.pages.len(),
            devices: crate::index::Index::build(prj).devices.len(),
            format: prj.file_format(),
            archive: false,
            parent: prj.subprojects.parent.as_ref().map(|p| p.project.clone()).unwrap_or_default(),
            subprojects_out: prj.subprojects.children.iter().filter(|c| c.out).map(|c| c.name.clone()).collect(),
            verified,
            error: String::new(),
        }
    }

    /// Value of a field or a project property.
    pub fn field(&self, key: &str) -> String {
        match key {
            "name" => self.name.clone(),
            "description" => self.description.clone(),
            "company" => self.company.clone(),
            "creator" => self.creator.clone(),
            "date" => self.date.clone(),
            "revision" => self.revision.clone(),
            "path" => self.path.clone(),
            _ => self.properties.get(key).cloned().unwrap_or_default(),
        }
    }

    /// Matches a query: terms separated by `;`, each `key=value` (equal, case does not
    /// matter), `key~text` (contains) or plain text found in any field or property.
    pub fn matches(&self, query: &str) -> bool {
        query.split(';').map(str::trim).filter(|t| !t.is_empty()).all(|term| {
            let lower = |s: &str| s.to_lowercase();
            if let Some((k, v)) = term.split_once('~') {
                lower(&self.field(k.trim())).contains(&lower(v.trim()))
            } else if let Some((k, v)) = term.split_once('=') {
                lower(&self.field(k.trim())) == lower(v.trim())
            } else {
                let t = lower(term);
                FIELDS.iter().chain(["path"].iter()).any(|f| lower(&self.field(f)).contains(&t)) || self.properties.values().any(|v| lower(v).contains(&t))
            }
        })
    }
}

/// The project database (stored by the apps or as a JSON file).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Database {
    /// Folders searched for project files.
    pub folders: Vec<String>,
    pub entries: Vec<Entry>,
}

impl Database {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<Database, String> {
        serde_json::from_str(text).map_err(|e| tr_fmt!("Not a project database: {}", e))
    }

    /// Adds or replaces the entry of its file.
    pub fn upsert(&mut self, e: Entry) {
        match self.entries.iter_mut().find(|x| x.path == e.path) {
            Some(x) => *x = e,
            None => self.entries.push(e),
        }
        self.entries.sort_by(|a, b| crate::model::natural_cmp(&a.name, &b.name).then(a.path.cmp(&b.path)));
    }

    /// Replaces the entries of the files of a folder (files that are gone are dropped).
    pub fn update_folder(&mut self, folder: &str, found: Vec<Entry>) {
        self.entries.retain(|e| !e.path.starts_with(folder));
        for e in found {
            self.upsert(e);
        }
        if !self.folders.iter().any(|f| f == folder) {
            self.folders.push(folder.into());
        }
    }

    pub fn remove_folder(&mut self, folder: &str) {
        self.folders.retain(|f| f != folder);
        self.entries.retain(|e| !e.path.starts_with(folder));
    }

    pub fn search(&self, query: &str) -> Vec<&Entry> {
        self.entries.iter().filter(|e| e.matches(query)).collect()
    }

    /// Names of the project properties used by the entries.
    pub fn property_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.entries.iter().flat_map(|e| e.properties.keys().cloned()).collect();
        keys.sort();
        keys.dedup();
        keys
    }
}

/// A file is a project file or archive by its extension; the daily backup of a project
/// folder is none of its own.
pub fn is_project_file(path: &str) -> bool {
    let lower = path.to_lowercase();
    EXTENSIONS.iter().any(|ext| lower.ends_with(&format!(".{ext}"))) && !is_folder_backup(std::path::Path::new(path))
}

/// The file at `path` (resolved: no links, no `..`) is a project, or belongs to the own files of a project folder or split
/// project, there already or not. Other files a user keeps in such a folder are none of them.
pub fn holds_project(path: &std::path::Path) -> bool {
    use std::path::Path;
    let text = path.to_string_lossy();
    let json = || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) && std::fs::read(path).is_ok_and(|bytes| is_project_json(&bytes));
    if path.is_file() && (is_project_file(&text) || is_folder_backup(path) || json()) {
        return true;
    }
    let is_entry = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(crate::store::layout::EXT) || e.eq_ignore_ascii_case(crate::storage::INDEX_EXT));
    let entry = |dir: &Path| std::fs::read_dir(dir).is_ok_and(|list| list.flatten().any(|e| is_entry(&e.path()) && e.path().is_file()));
    path.ancestors().skip(1).filter(|dir| !dir.as_os_str().is_empty()).any(|dir| {
        let first = path.strip_prefix(dir).ok().and_then(|rel| rel.components().next()).map(|c| c.as_os_str().to_string_lossy().to_lowercase());
        first.is_some_and(|f| crate::store::layout::OWN.contains(&f.as_str())) && entry(dir)
    })
}

/// The keys every project file has at its top.
fn is_project_json(bytes: &[u8]) -> bool {
    serde_json::from_slice::<BTreeMap<String, serde::de::IgnoredAny>>(bytes).is_ok_and(|top| ["format", "info", "pages"].iter().all(|k| top.contains_key(*k)))
}

/// `backup.oecz` beside the manifest of a project folder (`store::integrity::BACKUP`).
fn is_folder_backup(path: &std::path::Path) -> bool {
    path.file_name().is_some_and(|n| n == crate::store::integrity::BACKUP)
        && path.parent().and_then(|dir| std::fs::read_dir(dir).ok()).is_some_and(|entries| entries.flatten().any(|e| crate::store::layout::is_manifest(&e.path())))
}

// ------------------------------------------------------------------ names

pub use crate::store::layout::{file_stem, FORBIDDEN};
use crate::store::layout::is_reserved;

/// The forbidden characters of a project name ([`FORBIDDEN`] and control characters),
/// each once, in the order they first appear.
pub fn forbidden_chars(name: &str) -> Vec<char> {
    let mut found = Vec::new();
    for c in name.chars().filter(|c| c.is_control() || FORBIDDEN.contains(*c)) {
        if !found.contains(&c) {
            found.push(c);
        }
    }
    found
}

/// The file `<stem>.<ext>` named after the project `name` ([`file_stem`]): the name of
/// every file or folder made from a project name, also beside the project (exports, the
/// vault, subprojects).
pub fn file_name(name: &str, ext: &str) -> String {
    format!("{}.{ext}", file_stem(name))
}

/// The extension of a project file, archive, split project or folder ([`EXTENSIONS`],
/// any case) `name` ends in.
fn project_ext(name: &str) -> Option<&'static str> {
    EXTENSIONS.into_iter().find(|ext| ends_with_ext(name, ext))
}

/// Whether `name` is longer than `.<ext>` and ends in it, in any case.
fn ends_with_ext(name: &str, ext: &str) -> bool {
    let at = name.len().wrapping_sub(ext.len() + 1);
    name.len() > ext.len() + 1 && name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(&format!(".{ext}"))
}

/// `path` with `.<ext>` added unless it ends in `.<ext>` or another project extension
/// (any case): the save dialogs of Linux leave out the one of the filter, and a dot in a
/// name (`Line 4.2`) is no extension.
pub fn with_ext(path: &str, ext: &str) -> String {
    if project_ext(path).is_some() || ends_with_ext(path, ext) {
        path.to_string()
    } else {
        format!("{path}.{ext}")
    }
}

/// `name` without the project extension it ends in, if any (`Line C.oec` is the name
/// `Line C`).
pub fn without_ext(name: &str) -> &str {
    match project_ext(name) {
        Some(ext) => &name[..name.len() - ext.len() - 1],
        None => name,
    }
}

/// Whether `name` may name the file or folder of a project: not empty,
/// none of the [`forbidden_chars`] (the error lists them), not starting with a dot (a
/// hidden file), not ending in a dot or a space and no name the file systems keep for
/// devices.
pub fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(tr("The project name is empty").into());
    }
    let found = forbidden_chars(name);
    if !found.is_empty() {
        let list: Vec<String> = found.iter().map(|c| if c.is_control() { c.escape_unicode().to_string() } else { c.to_string() }).collect();
        return Err(tr_fmt!("The project name must not contain these characters: {}", list.join(" ")));
    }
    if name.trim_start().starts_with('.') {
        return Err(tr("The project name must not start with a dot").into());
    }
    if name.ends_with(['.', ' ']) {
        return Err(tr("The project name must not end in a dot or a space").into());
    }
    let stem = name.split('.').next().unwrap_or_default().trim();
    if is_reserved(stem) {
        return Err(tr_fmt!("{} is a name the file system keeps for a device", stem));
    }
    Ok(())
}

/// Whether a new project can be written at `path` without writing over anything: no file
/// there and, for a project folder or split project, no folder holding files.
pub fn check_free(path: &std::path::Path) -> Result<(), String> {
    let own_folder = is_split_index(path) || crate::store::layout::is_manifest(path);
    let used = |dir: &std::path::Path| std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some());
    if path.exists() || (own_folder && path.parent().is_some_and(used)) {
        return Err(tr_fmt!("{} exists already: nothing was written over", path.display()));
    }
    Ok(())
}

// ------------------------------------------------------------------ files

/// Reads the project of a file on disk: a project file or archive, a project folder (its
/// manifest) or the index of a split project. Returns the project, how it was converted
/// and whether it was an archive. A project folder read so is the one the caller saves
/// next: its files count as read, its open cache is not written
/// (`ProjectFolderStore::load_to_save`; [`peek_path`] reads one without that).
pub fn read_path(path: &std::path::Path) -> Result<(Project, archive::Conversion, bool), String> {
    read(path, true)
}

/// Like [`read_path`] for a tool that only reads: a project folder a session of the
/// process may have open keeps the files that session read (`ProjectFolderStore::peek`),
/// so its next save still tells the changes of other programs from its own.
pub fn peek_path(path: &std::path::Path) -> Result<(Project, archive::Conversion, bool), String> {
    read(path, false)
}

fn read(path: &std::path::Path, remember: bool) -> Result<(Project, archive::Conversion, bool), String> {
    if is_split_index(path) {
        let Loaded { project, conversion, .. } = FolderStore::open(path)?.peek()?;
        return Ok((project, conversion, false));
    }
    if crate::store::layout::is_manifest(path) {
        let store = ProjectFolderStore::open(path)?;
        let Loaded { project, conversion, .. } = if remember { store.load_to_save()? } else { store.peek()? };
        return Ok((project, conversion, false));
    }
    read_file(path, &std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)))?)
}

/// The project of the project file or archive `path` with the content `bytes`.
pub fn read_file(path: &std::path::Path, bytes: &[u8]) -> Result<(Project, archive::Conversion, bool), String> {
    if archive::is_archive(bytes) {
        let Loaded { project, conversion, .. } = ArchiveStore::of_bytes(&fsys::native(), path, bytes).and_then(|store| store.load()).map_err(|e| archive::with_copies(path, e))?;
        return Ok((project, conversion, true));
    }
    let (project, conversion) = archive::read_project(bytes).map_err(|e| archive::with_copies(path, e))?;
    Ok((project, conversion, false))
}

/// Writes `prj` as a new project at `path`, stored as its extension says: a project
/// folder (manifest), a split project (index), an archive (written with `opts`, its PDF
/// drawn with `reports`) or a project file.
pub fn write_new(path: &std::path::Path, prj: &Project, opts: &archive::ArchiveOptions, reports: &[archive::Report]) -> Result<(), String> {
    if is_split_index(path) {
        return FolderStore::create(path, prj).map(|_| ());
    }
    if crate::store::layout::is_manifest(path) {
        return ProjectFolderStore::create(path, prj).map(|_| ());
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    if ext.eq_ignore_ascii_case(archive::ARCHIVE_EXT) {
        return ArchiveStore::write(path, prj, opts, if opts.pdf.is_some() { reports.to_vec() } else { Vec::new() }).map(|_| ());
    }
    archive::write_file(path, prj.checked_json()?.as_bytes())
}

/// The project a file or folder dropped onto the window opens: a project file
/// ([`is_project_file`]) or one `accept` takes (the file of another program an importer
/// reads) as it is; a folder by the project folder or split project in it. None for
/// anything else.
pub fn dropped_project(path: &std::path::Path, accept: impl Fn(&str) -> bool) -> Option<std::path::PathBuf> {
    if path.is_dir() {
        // Hidden files (also the `._` companions macOS writes on other volumes) are no project.
        let hidden = |p: &std::path::Path| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
        let mut inside: Vec<std::path::PathBuf> = std::fs::read_dir(path).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file() && !hidden(p)).collect();
        inside.sort();
        let manifest = inside.iter().find(|p| crate::store::layout::is_manifest(p));
        return manifest.or_else(|| inside.iter().find(|p| is_split_index(p))).cloned();
    }
    let name = path.to_string_lossy();
    (is_project_file(&name) || accept(&name)).then(|| path.to_path_buf())
}

// ------------------------------------------------------------------ batch

/// Changes of project properties for many projects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batch {
    /// Field or property → value (an empty value removes a property).
    pub set: BTreeMap<String, String>,
    pub remove: Vec<String>,
    /// Field / property (`*`: all), text and replacement.
    pub replace: Vec<(String, String, String)>,
    /// Property renames (old → new name).
    pub rename: Vec<(String, String)>,
    /// The name of the program that makes the changes: what stays with a person is refused ([`crate::signoff`]). None: a person.
    pub program: Option<String>,
}

/// Who makes a batch, for the history of a project folder.
#[derive(Clone, Debug, PartialEq)]
pub struct By {
    pub origin: Origin,
    pub author: String,
}

/// What a batch did to a project on disk ([`Batch::apply_on_disk`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    pub changes: Vec<Change>,
    /// The new index entry of a project that was written.
    pub entry: Option<Entry>,
    /// What to tell the user of a project that was written all the same.
    pub notes: Vec<String>,
}

/// The step of a batch in the history of a project.
pub const BATCH_COMMAND: &str = "batch_project_properties";

/// A changed value.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    pub key: String,
    pub old: String,
    pub new: String,
}

impl Batch {
    pub fn is_empty(&self) -> bool {
        self.set.is_empty() && self.remove.is_empty() && self.replace.is_empty() && self.rename.is_empty()
    }

    /// Applies the changes to a project. Returns the changed values.
    pub fn apply(&self, prj: &mut Project) -> Result<Vec<Change>, String> {
        let Some(program) = &self.program else { return self.applied(prj) };
        let before = prj.clone();
        let changes = self.applied(prj)?;
        crate::signoff::settle_file(&before, prj, program, "")?;
        Ok(changes)
    }

    fn applied(&self, prj: &mut Project) -> Result<Vec<Change>, String> {
        let mut changes = Vec::new();
        for (from, to) in &self.rename {
            if FIELDS.contains(&from.as_str()) || FIELDS.contains(&to.as_str()) {
                return Err(tr_fmt!("{} cannot be renamed", if FIELDS.contains(&from.as_str()) { from } else { to }));
            }
            // Only a value of its own moves, not one it inherits (a value for the whole project, a setting).
            let own = match properties::valid_key(prj, from) {
                Some(_) => properties::stored(prj, &Object::Project, from).map(|v| v.into_owned()),
                None => prj.info.properties.get(from).cloned(),
            };
            if let Some(v) = own.filter(|v| !v.is_empty()) {
                set(prj, from, "", &mut changes)?;
                set(prj, to, &v, &mut changes)?;
            }
        }
        for (k, v) in &self.set {
            set(prj, k, v, &mut changes)?;
        }
        for k in &self.remove {
            if FIELDS.contains(&k.as_str()) {
                return Err(tr_fmt!("{} cannot be removed", k));
            }
            set(prj, k, "", &mut changes)?;
        }
        for (k, find, with) in &self.replace {
            if find.is_empty() {
                return Err(tr("Replace needs the text to find").into());
            }
            let keys: Vec<String> = if k == "*" {
                FIELDS.iter().map(|f| f.to_string()).chain(prj.info.properties.keys().cloned()).chain(properties::row_texts(prj, 0).into_iter().map(|(k, _)| k)).collect()
            } else {
                vec![k.clone()]
            };
            for key in keys {
                let old = get(prj, &key);
                if old.contains(find.as_str()) {
                    set(prj, &key, &old.replace(find.as_str(), with), &mut changes)?;
                }
            }
        }
        Ok(changes)
    }

    /// Applies the batch to a project on disk (a project file, an archive, a project folder by its
    /// manifest or a split project by its index) and writes it back if something changed (`write`).
    /// `by`: who the history of a project folder names.
    pub fn apply_on_disk(&self, path: &str, date: &str, write: bool, pdf: Option<PdfWith>, by: &By) -> Result<Applied, String> {
        let file = std::path::Path::new(path);
        if crate::store::layout::is_manifest(file) {
            return self.apply_to_folder(file, write, by);
        }
        if is_split_index(file) {
            let Loaded { project: mut prj, conversion, .. } = FolderStore::open(file)?.load()?;
            let changes = self.apply(&mut prj)?;
            if changes.is_empty() || !write {
                return Ok(Applied { changes, ..Applied::default() });
            }
            refuse_older(&conversion, &prj)?;
            FolderStore::create(file, &prj)?;
            return Ok(Applied { changes, entry: Some(Entry::of(path, &prj, None)), notes: Vec::new() });
        }
        let bytes = std::fs::read(file).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
        if !write {
            // A dry run writes nothing: a file of an older format is no obstacle.
            let (mut prj, _) = archive::read_project(&bytes)?;
            return Ok(Applied { changes: self.apply(&mut prj)?, ..Applied::default() });
        }
        match self.apply_to_file(&bytes, date, pdf)? {
            (changes, Some(new)) => {
                crate::fsys::save_file(file, &new).map_err(|e| tr_fmt!("Cannot write {}: {}", path, openecraft_i18n::io_error(&e)))?;
                Ok(Applied { changes, entry: Some(Entry::read(path, &new, None)), notes: Vec::new() })
            }
            (changes, _) => Ok(Applied { changes, ..Applied::default() }),
        }
    }

    /// Applies the batch to the project folder of `manifest`, which no program has open, as one step of
    /// its history. All of it is written or, when another program changed a file meanwhile, nothing.
    fn apply_to_folder(&self, manifest: &std::path::Path, write: bool, by: &By) -> Result<Applied, String> {
        let fs = fsys::native();
        let store = ProjectFolderStore::open(manifest)?;
        let dir = manifest.parent().unwrap_or(std::path::Path::new(""));
        // The files of an open folder are its host's to write, and lag behind its journal.
        if local::is_hosted(&*fs, dir) || local::is_leased(&*fs, dir) {
            return Err(coded(ErrorKind::Locked, tr_fmt!("{} is open in another program: close it there first", manifest.display())));
        }
        let unreadable = |e: std::io::Error| tr_fmt!("The operation journal cannot be read: {}", openecraft_i18n::io_error(&e));
        let mut pending = replay::pending(&*fs, dir).map_err(unreadable)?;
        // What a file of the journal holds that cannot be read is not known: it may wait too.
        if let Some(e) = pending.take_unread() {
            return Err(unreadable(e));
        }
        if let Some(why) = pending.waiting() {
            return Err(coded(ErrorKind::Locked, tr_fmt!("{}: {}. Open the project once and save it", manifest.display(), why)));
        }
        if !write {
            let mut prj = store.peek()?.project;
            return Ok(Applied { changes: self.apply(&mut prj)?, ..Applied::default() });
        }
        let Loaded { project: mut prj, conversion, .. } = store.load_to_save()?;
        // The registration of the working copy is no step of the history.
        let key = working_key(manifest);
        if let Some(key) = &key {
            prj.work_here(key);
        }
        let before = prj.clone();
        let changes = self.apply(&mut prj)?;
        if changes.is_empty() {
            return Ok(Applied { changes, ..Applied::default() });
        }
        refuse_older(&conversion, &prj)?;
        if let Some(key) = &key {
            crate::working_copy::keep_here(&prj, key)?;
        }
        let mut writer = if by.origin == Origin::Editor { Writer::editor() } else { Writer::cli() };
        writer.set_origin(by.origin);
        writer.author.clone_from(&by.author);
        writer.command = BATCH_COMMAND.into();
        store.whole().as_read().save_with(&prj, Some(&mut writer))?;
        writer.close();
        let mut notes: Vec<String> = writer.take_notes().iter().map(|n| n.message()).collect();
        let ops = engine::diff(&before, &prj).into_iter().map(Op::Typed).collect();
        let now = crate::uuid::now_ms();
        let txn = Txn::new(ClientId::default(), by.origin, BATCH_COMMAND, now, ops);
        let session = journal_history::run_session(journal_history::git_branch(&*fs, dir).as_deref());
        // The history and the folded number are written by one program at a time too; without the turn it is tried all the same.
        let _turn = fold::turn(&*fs, dir);
        if let Err(e) = journal_history::record_run(&*fs, dir, prj.client, &session, &by.author, &[txn], now) {
            notes.push(tr_fmt!("The history of the project folder cannot be written: {}", openecraft_i18n::io_error(&e)));
        }
        Ok(Applied { changes, entry: Some(Entry::of(&manifest.to_string_lossy(), &prj, None)), notes })
    }

    /// Applies the changes to a project file. Returns the changes and the new file
    /// content (none if nothing changed). Archives are written as archives again, with the PDF
    /// `pdf` writes if they had one.
    pub fn apply_to_file(&self, bytes: &[u8], date: &str, pdf: Option<PdfWith>) -> Result<(Vec<Change>, Option<Vec<u8>>), String> {
        let (mut prj, conversion) = archive::read_project(bytes)?;
        let changes = self.apply(&mut prj)?;
        if changes.is_empty() {
            return Ok((changes, None));
        }
        refuse_older(&conversion, &prj)?;
        let out = if archive::is_archive(bytes) {
            let m = archive::manifest(bytes).unwrap_or_default();
            let pdf = pdf.filter(|_| m.files.iter().any(|f| f == "project.pdf"));
            let (pdf, reports) = pdf.unzip();
            archive::archive_with(&prj, &archive::ArchiveOptions { comment: m.comment, date: date.into(), pdf, ..Default::default() }, reports.map(|of| of(&prj)).unwrap_or_default())?
        } else {
            prj.checked_json()?.into_bytes()
        };
        Ok((changes, Some(out)))
    }
}

/// D-R5: a batch never rewrites a project of an older file format in a newer one behind the user's back.
fn refuse_older(conv: &archive::Conversion, prj: &Project) -> Result<(), String> {
    if conv.converted() || crate::store::raises(conv.from, prj) {
        return Err(tr_fmt!("The project is in the older file format {}: upgrade it first", conv.from));
    }
    Ok(())
}

/// Value of a field or a project property.
pub fn get(prj: &Project, key: &str) -> String {
    let i = &prj.info;
    match key {
        "name" => i.name.clone(),
        "description" => i.description.clone(),
        "company" => i.company.clone(),
        "creator" => i.creator.clone(),
        "date" => i.date.clone(),
        "revision" => i.revision.clone(),
        _ if properties::valid_key(prj, key).is_some() => properties::get(prj, &Object::Project, key),
        _ => i.properties.get(key).cloned().unwrap_or_default(),
    }
}

/// Sets a field or a project property: defined properties are checked, other names
/// are free project properties.
fn set(prj: &mut Project, key: &str, value: &str, changes: &mut Vec<Change>) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err(tr("The property needs a name").into());
    }
    let old = get(prj, key);
    if properties::valid_key(prj, key).is_some() {
        properties::set(prj, &Object::Project, key, value)?;
    } else {
        let i = &mut prj.info;
        match key {
            "name" => i.name = value.into(),
            "description" => i.description = value.into(),
            "company" => i.company = value.into(),
            "creator" => i.creator = value.into(),
            "date" => i.date = value.into(),
            "revision" => i.revision = value.into(),
            _ if value.is_empty() => {
                i.properties.remove(key);
            }
            _ => {
                i.properties.insert(key.into(), value.into());
            }
        }
    }
    let new = get(prj, key);
    if new != old {
        changes.push(Change { key: key.into(), old, new });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
