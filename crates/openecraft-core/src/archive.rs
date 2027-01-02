//! Project archives and version conversion. An archive (`.oecz`) is a ZIP file with
//! the project, a manifest, the embedded documents and images as plain files and
//! optionally a PDF of all pages, so it can be read without OpenECraft. Since
//! version 2 the project is stored as the files of a split project ([`crate::storage`]);
//! version 1 held one project file (`project.oec`) and is still read. Opening a
//! project file of an older format converts it and reports what was converted.

use crate::zip::{read_zip, ZipWriter};
#[cfg(test)]
use crate::zip::{crc32, dos_date};
use openecraft_i18n::{tr, tr_fmt};
use crate::analysis::Analysis;
use crate::model::{FileFormat, Project, FORMAT, NEWEST_FORMAT};
use crate::storage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const ARCHIVE_EXT: &str = "oecz";
/// Version of the archives of a project folder (`ProjectFolder::archive`): its files as
/// they are on disk. The newest version this one reads. 3 was the first; 4 has the
/// library files of the twelve kinds (roadmap 3.4), which the versions before miss; 5 those
/// of the forms of the report kinds, the rule sets, the plot style table and the dictionary
/// (folder layout 10), which version 4 would read without them; 6 those of the labeling schemes
/// (folder layout 11), which version 5 would read without them; 7 those of the page types (folder
/// layout 12), which version 6 would read without them; 8 those of
/// the report definitions (folder layout 13), which version 7 would read without them; 9 those of
/// the check schemes (folder layout 14), which version 8 would read without them; 10 those of the
/// view definitions (folder layout 15), which version 9 would read without them; 11 the snapshots
/// of the revisions and baselines in `revisions/` (folder layout 16), whose records version 10 would
/// read without their pages and projects; 12 those of the revision styles (folder layout 17), which
/// version 11 would read without them; 13 the released revisions naming the snapshot of the
/// whole project at release (folder layout 18), whose pages version 12 would read without their
/// property rows; 14 the
/// revisions keeping the whole project, the baselines gone (folder layout 19, #1178), which
/// version 13 would read without their projects and checkpoints; 15 those of the import schemes and
/// export profiles (folder layout 20), which version 14 would read without them; 16 the numbering schemes of the
/// revision index (folder layout 22), which version 15 would read without them; 17 the segment definitions
/// (folder layout 24), which version 16 would read without them; 18 the stored scripts
/// (folder layout 25), which version 17 would read without them; 19 the numbering schemes of the library items
/// (folder layout 28), which version 18 would read without them; 20 the items of the standards other than General
/// (folder layout 29), which version 19 would read without them; 21 the comparison schemes and the symbols of those
/// standards (folder layout 30), which version 20 would read without them; 22 the macros with parameters
/// (folder layout 31), which version 21 would read without them; 23 the workflow bundles (folder layout 32), which
/// version 22 would read without them; 24 the update schemes of macros (folder layout 33), which version 23 would read
/// without them; 25 the numbering schemes of terminals and pins (folder layout 34), which version 24 would read without
/// them; 26 the numbering schemes of wires and devices (folder layout 35), which version 25 would read without them;
/// 27 the import schemes of parts (folder layout 36), which version 26 would read without them.
pub const ARCHIVE_VERSION: u32 = 27;
/// The first version of the archives of a project folder.
pub const FOLDER_ARCHIVE: u32 = 3;
/// Version of the archives of a project without a folder: the files of a split project.
const SPLIT_VERSION: u32 = 2;
/// The project of an archive of version 1.
const PROJECT_FILE: &str = "project.oec";
/// The PDF of all pages an archive may hold.
pub const PDF_FILE: &str = "project.pdf";
const MANIFEST_FILE: &str = "manifest.json";

/// Writes the PDF of a project, drawn with the host's analysis (its reports).
pub type PdfWriter = fn(&Project, &Analysis) -> String;

#[derive(Clone, Debug, Default)]
pub struct ArchiveOptions {
    pub comment: String,
    /// Archive date (`YYYY-MM-DD`).
    pub date: String,
    /// Adds a PDF of all pages, written by this function (`openecraft_pdf::pdf::document_with`;
    /// core draws no PDF itself).
    pub pdf: Option<PdfWriter>,
    /// Leaves out the checkpoints, the projects the releases keep and the wiring marks.
    pub compact: bool,
    /// Leaves out the `history/` of a project folder (who changed what and when).
    pub no_history: bool,
    /// What the project given holds of the whole one (a key of `project_copy::Scope`), for the manifest; empty: all.
    pub scope: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub generator: String,
    /// Version of the archive; archives of version 1 have none (0).
    pub version: u32,
    pub format: FileFormat,
    pub name: String,
    pub description: String,
    pub revision: String,
    pub archived: String,
    pub comment: String,
    pub pages: usize,
    pub files: Vec<String>,
    /// What the archive holds of the project (a key of `project_copy::Scope`); empty: all of it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scope: String,
    /// The daily backup of a project folder taken at an upgrade is kept until this date
    /// (`YYYY-MM-DD`, `store::integrity`); empty for every other archive.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub keep_until: String,
}

/// What opening a file converted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conversion {
    /// Format of the file.
    pub from: FileFormat,
    pub steps: Vec<String>,
    /// Numbers the file holds that no project can, for the user ([`Project::read_json_told`]).
    pub notes: Vec<String>,
}

impl Conversion {
    pub fn converted(&self) -> bool {
        self.from < FORMAT
    }

    /// Note for the user, if there is something to say.
    pub fn message(&self) -> Option<String> {
        let converted = self.converted().then(|| tr_fmt!("Converted from file format {} to {}: {}", self.from, FORMAT, self.steps.join("; ")));
        let lines: Vec<String> = converted.into_iter().chain(self.notes.iter().cloned()).collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// Keeps the original of a file that opening converted, as `<file>.format<N>.bak`
/// beside it ([`backup_path`]). Returns the backup, or none when nothing was converted
/// or the original is no file.
pub fn backup_original(path: &std::path::Path, bytes: &[u8], conv: &Conversion) -> Result<Option<std::path::PathBuf>, String> {
    backup_original_in(&crate::fsys::Native, path, bytes, conv)
}

/// [`backup_original`] on the file system `fs`.
pub(crate) fn backup_original_in(fs: &dyn crate::fsys::FileSystem, path: &std::path::Path, bytes: &[u8], conv: &Conversion) -> Result<Option<std::path::PathBuf>, String> {
    if !conv.converted() || !fs.is_file(path) {
        return Ok(None);
    }
    keep_bytes_in(fs, path, bytes, conv.from).map(Some)
}

/// Keeps `bytes`, the original of the file `path` of the format `from` as it was read,
/// beside it ([`backup_path`]), whether or not the file is still there. Returns the backup.
pub fn keep_bytes(path: &std::path::Path, bytes: &[u8], from: FileFormat) -> Result<std::path::PathBuf, String> {
    keep_bytes_in(&crate::fsys::Native, path, bytes, from)
}

fn keep_bytes_in(fs: &dyn crate::fsys::FileSystem, path: &std::path::Path, bytes: &[u8], from: FileFormat) -> Result<std::path::PathBuf, String> {
    let backup = backup_path_in(fs, path, from, bytes);
    if !fs.exists(&backup) {
        fs.save(&backup, bytes).map_err(|e| cannot_keep(&backup, &e))?;
    }
    Ok(backup)
}

/// Why `backup`, the copy of an original, cannot be made.
pub(crate) fn cannot_keep(backup: &std::path::Path, e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    if matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) {
        return tr_fmt!("There is no write access to the folder {}", crate::fsys::display_path(crate::fsys::parent_of(backup)));
    }
    tr_fmt!("Cannot write {}: {}", crate::fsys::display_path(backup), openecraft_i18n::io_error(e))
}

/// Writes the project file or archive `path` as a whole ([`crate::fsys::save_file`]).
pub fn write_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    crate::fsys::save_file(path, bytes).map_err(|e| tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e)))
}

/// The error `error` of the project file `path` that cannot be read, with the copies of unsaved content beside it.
pub fn with_copies(path: &std::path::Path, error: String) -> String {
    let copies: Vec<String> = crate::fsys::unsaved_copies(path).iter().map(|copy| copy.display().to_string()).collect();
    if copies.is_empty() {
        return error;
    }
    tr_fmt!("{}. A save was stopped; its content is kept in {}: rename the copy to open it", error, copies.join(", "))
}

/// Tells the copies beside the project file `path`: of unsaved content, which is newer than the file, and of what other
/// programs had written before it was overwritten.
pub fn copies_note(path: &std::path::Path) -> Vec<String> {
    let names = |copies: Vec<std::path::PathBuf>| copies.iter().map(|copy| copy.display().to_string()).collect::<Vec<_>>();
    let (copies, replaced) = (names(crate::fsys::unsaved_copies(path)), names(crate::fsys::replaced_copies(path)));
    let unsaved = (!copies.is_empty()).then(|| tr_fmt!("A save of {} was stopped. Beside it lies content that may not be in it: {}. Compare it, then delete the copy", path.display(), copies.join(", ")));
    let replaced = (!replaced.is_empty()).then(|| tr_fmt!("{} was once written over although another program had changed it. What that program had written is kept in {}. Compare it, then delete the copy", path.display(), replaced.join(", ")));
    unsaved.into_iter().chain(replaced).collect()
}

/// Where the original `bytes` of the file `path` of the format `from` are kept:
/// `<file>.format<N>.bak`, or `<file>.format<N>.<k>.bak` when that holds another file
/// (`<file>.format2026.12.18.bak` for a dated format).
pub fn backup_path(path: &std::path::Path, from: FileFormat, bytes: &[u8]) -> std::path::PathBuf {
    backup_path_in(&crate::fsys::Native, path, from, bytes)
}

fn backup_path_in(fs: &dyn crate::fsys::FileSystem, path: &std::path::Path, from: FileFormat, bytes: &[u8]) -> std::path::PathBuf {
    (0..)
        .map(|k| {
            let mut name = path.as_os_str().to_owned();
            name.push(if k == 0 { format!(".format{from}.bak") } else { format!(".format{from}.{k}.bak") });
            std::path::PathBuf::from(name)
        })
        // A backup of the same original is kept once.
        .find(|b| !fs.exists(b) || fs.read(b).is_ok_and(|kept| kept == bytes))
        .expect("a free name")
}

/// D-R5: a project of a newer format is never opened.
pub fn refuse_newer(format: FileFormat) -> Result<(), String> {
    refuse_newer_than(format, NEWEST_FORMAT)
}

/// [`refuse_newer`] for a build whose newest format is `newest`.
pub(crate) fn refuse_newer_than(format: FileFormat, newest: FileFormat) -> Result<(), String> {
    if format <= newest {
        return Ok(());
    }
    let version = env!("CARGO_PKG_VERSION");
    // A dated format names the release that first opens it.
    let message = if format.is_dated() {
        tr_fmt!("The project is in file format {}, written by a newer version of OpenECraft; this version ({}) opens file formats up to {}. Update OpenECraft to the release of {} or a later one to open it.", format, version, newest, format)
    } else {
        tr_fmt!("The project is in file format {}, written by a newer version of OpenECraft; this version ({}) opens file formats up to {}. Update OpenECraft to open it.", format, version, newest)
    };
    Err(crate::error_kind::coded(crate::error_kind::ErrorKind::NeedsUpgrade, message))
}

/// D-R5 for a project file that is written over: one another program rewrote in a
/// newer format is kept. Only the top-level `format` is read (an archive has none).
pub fn refuse_newer_file(bytes: &[u8]) -> Result<(), String> {
    refuse_newer(file_format(bytes))
}

/// The top-level `format` of a project file; 0 when it has none (an archive or a file of format 0).
/// A `format` that names no format counts as newer than every one, so that the file is refused.
pub fn file_format(bytes: &[u8]) -> FileFormat {
    #[derive(Deserialize)]
    struct Head {
        #[serde(default)]
        format: Option<Value>,
    }
    let format = serde_json::from_slice::<Head>(bytes).ok().and_then(|head| head.format);
    format.map_or(FileFormat::default(), |f| crate::model::file_format::of_value(&f).unwrap_or(FileFormat::from(u32::MAX)))
}

/// Reads a project file of this or an older format version.
pub fn convert(text: &str) -> Result<(Project, Conversion), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| tr_fmt!("Not a valid project file: {}", e))?;
    let from = match v.get("format") {
        Some(f) => crate::model::file_format::of_value(f).ok_or_else(|| tr_fmt!("Not a valid project file: {}", format!("format {f}")))?,
        None => FileFormat::default(),
    };
    refuse_newer(from)?;
    let mut steps = Vec::new();
    if from < 1 {
        let parts = v["devices"].as_object().map(|d| d.values().filter(|d| d["part"].as_str().is_some_and(|p| !p.is_empty())).count()).unwrap_or(0);
        if parts > 0 {
            steps.push(tr_fmt!("{} single part assignments converted to part lists", parts));
        }
        let props = v["pages"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|p| p["symbols"].as_array().into_iter().flatten())
            .flat_map(|s| s["props"].as_array().into_iter().flatten())
            .filter(|pp| pp.get("kind").is_some())
            .count();
        if props > 0 {
            steps.push(tr_fmt!("{} placed properties converted to property keys", props));
        }
        steps.push(tr("file format version added").into());
    }
    if from < 2 {
        // Report pages, blocks and forms named the built-in kinds by their variant
        // names; since format 2 they hold report names (also those of plugins).
        let kinds = v["pages"].as_array().into_iter().flatten().filter(|p| p["kind"].get("Report").is_some()).count()
            + v["report_blocks"].as_array().map(|b| b.len()).unwrap_or(0)
            + v["forms"]["schemes"].as_array().map(|s| s.len()).unwrap_or(0)
            + v["forms"]["reports"].as_object().map(|r| r.len()).unwrap_or(0);
        if kinds > 0 {
            steps.push(tr_fmt!("{} report references converted to report names", kinds));
        }
    }
    let (prj, notes) = Project::from_json_told(text)?;
    if from < 3 {
        // Format 3 gives every device a hidden id; the other
        // objects of older files have ids already.
        steps.push(tr_fmt!("hidden ids added to {} devices", prj.names.len()));
        let props = v["property_db"]["properties"].as_array().map_or(0, |a| a.iter().filter(|p| p.get("id").is_none()).count());
        if props > 0 {
            steps.push(tr_fmt!("hidden ids added to {} user properties", props));
        }
    }
    if from < 4 {
        // Format 4 keeps the values of custom properties as property rows (moved by `normalize`, with
        // the built-in ones of format 11); a file before it has none.
        let moved = prj.property_rows.count(|p| !p.is_builtin());
        if moved > 0 {
            steps.push(tr_fmt!("{} custom property values moved to property rows", moved));
        }
    }
    if from < 5 {
        // Format 5 gives every level of a structure identifier a hidden id and writes one row per level.
        let levels = prj.structures.segments.len();
        if levels > 0 {
            steps.push(tr_fmt!("hidden ids added to {} structure identifiers", levels));
        }
    }
    if from < 6 {
        // Format 6 writes the structure identifiers of pages and structure boxes as the ids of their rows.
        let held = crate::model::structure_refs::held(&prj);
        if held > 0 {
            steps.push(tr_fmt!("{} structure identifiers of pages and structure boxes saved as row ids", held));
        }
    }
    if from < 7 {
        // Format 7 writes those of report blocks and pre-planning segments as row ids too.
        let held = crate::model::structure_refs::held_by_blocks(&prj);
        if held > 0 {
            steps.push(tr_fmt!("{} structure identifiers of report blocks and pre-planning saved as row ids", held));
        }
    }
    if from < 8 {
        // Format 8 writes the names of devices, cables and harnesses as rows (own part and structure rows).
        let names = prj.names().len();
        if names > 0 {
            steps.push(tr_fmt!("{} device, cable and harness names saved as rows", names));
        }
    }
    if from < FORMAT {
        // 2026.12.28 holds numeric IDs in the topology of harnesses (roadmap 2.42), given while the file was read.
        let numbered = prj.harnesses.iter().flat_map(|h| h.record_ids()).count();
        if numbered > 0 {
            steps.push(tr_fmt!("{} nodes, segments, protections and fixings of harnesses given IDs", numbered));
        }
        // 2026.12.24 holds the points of routes laid by hand in the routing rules (roadmap 2.27).
        let laid = prj.layout.route_rules.iter().filter(|r| r.lays()).count();
        if laid > 0 && from < FileFormat::dated(2026, 12, 24) {
            steps.push(tr_fmt!("{} routes laid by hand saved as routing rules", laid));
        }
        // 2026.12.22 writes the device or cable a holder names by its id (roadmap 2.2b PR 5c).
        let mut bound = prj.complete().into_owned();
        bound.bind_devices();
        let held = bound.bound_ids().into_iter().filter(|id| *id != 0).count();
        if held > 0 && from < FileFormat::dated(2026, 12, 22) {
            steps.push(tr_fmt!("{} device and cable references saved as ids", held));
        }
    }
    Ok((prj, Conversion { from, steps, notes }))
}

pub fn is_archive(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

/// Reads a project file or an archive.
pub fn read_project(bytes: &[u8]) -> Result<(Project, Conversion), String> {
    if is_archive(bytes) {
        let (prj, _, conv) = restore(bytes)?;
        Ok((prj, conv))
    } else {
        convert(&String::from_utf8_lossy(bytes))
    }
}

/// The reports the PDF of an archive is drawn with (built-in and of plugins).
pub type Reports = Vec<Report>;

/// A report the PDF of an archive is drawn with.
pub type Report = crate::ext::Report;

/// The PDF of an archive, drawn by the host's writer with the reports of its registry.
pub(crate) fn pdf_with(pdf: PdfWriter, prj: &Project, reports: Reports) -> String {
    let mut an = Analysis::build(prj);
    an.set_reports(reports);
    pdf(prj, &an)
}

/// Writes the project into an archive; its PDF has the reports of a registry
/// (built-in and of plugins), as the host shows the report pages. An error for a project with
/// a drawing that cannot be read (`Project::checked_json`).
pub fn archive_with(prj: &Project, opts: &ArchiveOptions, reports: Vec<crate::ext::Report>) -> Result<Vec<u8>, String> {
    let mut prj = prj.clone();
    prj.sync_device_ids();
    prj.format = prj.file_format();
    if opts.compact {
        prj.leave_out_kept_states();
        prj.wiring_marks.clear();
    }
    let mut zip = ZipWriter::new(&opts.date);
    let mut files = Vec::new();
    let version = match storage::split(&prj) {
        Ok(split) => {
            files = add_split(&mut zip, &split);
            SPLIT_VERSION
        }
        // Never an archive without the project: as one project file (version 1).
        Err(_) => {
            zip.add(PROJECT_FILE, prj.checked_json()?.as_bytes());
            files.push(PROJECT_FILE.to_string());
            1
        }
    };
    if let Some(pdf) = opts.pdf {
        zip.add(PDF_FILE, pdf_with(pdf, &prj, reports).as_bytes());
        files.push(PDF_FILE.to_string());
    }
    let manifest = Manifest { scope: opts.scope.clone(), ..describe(&prj, version, &opts.date, &opts.comment, files) };
    zip.add(MANIFEST_FILE, serde_json::to_string_pretty(&manifest).unwrap_or_default().as_bytes());
    Ok(zip.finish())
}

/// Adds the files of a split project to an archive, the index first: it says what the other
/// files are. Returns their names in this order.
fn add_split(zip: &mut ZipWriter, split: &storage::Files) -> Vec<String> {
    let index = split.get_key_value(storage::INDEX).into_iter();
    let files = index.chain(split.iter().filter(|(name, _)| *name != storage::INDEX));
    files
        .map(|(name, content)| {
            zip.add(name, content);
            name.clone()
        })
        .collect()
}

/// The manifest of an archive of `prj` that holds `files`.
fn describe(prj: &Project, version: u32, date: &str, comment: &str, files: Vec<String>) -> Manifest {
    Manifest {
        generator: format!("OpenECraft {}", env!("CARGO_PKG_VERSION")),
        version,
        format: prj.file_format(),
        name: prj.info.name.clone(),
        description: prj.info.description.clone(),
        revision: prj.info.revision.clone(),
        archived: date.into(),
        comment: comment.into(),
        pages: prj.pages.len(),
        files,
        scope: String::new(),
        keep_until: String::new(),
    }
}

/// An archive of the files of a split project, in place of one that said `was` of itself: its date and
/// comment stay. An error for more than an archive can be read back with.
pub(crate) fn packed(split: &storage::Files, was: &Manifest) -> Result<(Vec<u8>, Manifest), String> {
    let most = usize::from(u16::MAX) - 1;
    if split.len() > most {
        return Err(tr_fmt!("The archive would hold {} files, more than {}", split.len(), most));
    }
    if split.values().map(Vec::len).sum::<usize>() > crate::zip::MAX_UNPACKED {
        return Err(tr_fmt!("The archive unpacks to more than {} MB", crate::zip::MAX_UNPACKED >> 20));
    }
    let (prj, _) = storage::join(split)?;
    let mut zip = ZipWriter::new(&was.archived);
    let files = add_split(&mut zip, split);
    let manifest = Manifest { scope: was.scope.clone(), ..describe(&prj, SPLIT_VERSION, &was.archived, &was.comment, files) };
    zip.add(MANIFEST_FILE, serde_json::to_string_pretty(&manifest).unwrap_or_default().as_bytes());
    Ok((zip.finish(), manifest))
}

/// How an archive holds its project.
pub(crate) enum Held {
    /// One project file (version 1): its text.
    File(String),
    /// The files of a split project.
    Split,
    /// The files of a project folder: all it holds, as the snapshots of its revisions are read from it.
    Folder(Vec<(String, Vec<u8>)>),
}

/// Reads the project of an archive.
pub fn restore(bytes: &[u8]) -> Result<(Project, Manifest, Conversion), String> {
    let (manifest, held, files) = unpacked(bytes)?;
    let (prj, conv) = project_of(&held, &files)?;
    Ok((prj, manifest, conv))
}

/// What an archive holds: its manifest, how it holds the project and the project's files as the split
/// format names them (none for one project file).
pub(crate) fn unpacked(bytes: &[u8]) -> Result<(Manifest, Held, storage::Files), String> {
    let mut entries = read_zip(bytes)?;
    let at = |entries: &[(String, Vec<u8>)], name: &str| entries.iter().position(|(n, _)| n == name);
    let manifest: Manifest = at(&entries, MANIFEST_FILE).and_then(|i| serde_json::from_slice(&entries[i].1).ok()).unwrap_or_default();
    if manifest.version > ARCHIVE_VERSION {
        return Err(crate::error_kind::coded(crate::error_kind::ErrorKind::NeedsUpgrade, tr_fmt!("The archive was written by a newer version (archive version {})", manifest.version)));
    }
    let folder = folder_files(&entries)?;
    if let Some(i) = at(&entries, PROJECT_FILE) {
        let text = String::from_utf8_lossy(&entries[i].1).into_owned();
        return Ok((manifest, Held::File(text), storage::Files::new()));
    }
    if let Some((_, files)) = folder {
        return Ok((manifest, Held::Folder(entries), files));
    }
    if at(&entries, storage::INDEX).is_none() {
        return Err(tr("The archive contains no project").to_string());
    }
    entries.retain(|(name, _)| name != MANIFEST_FILE && name != PDF_FILE);
    Ok((manifest, Held::Split, entries.into_iter().collect()))
}

/// The project of an archive [`unpacked`] gave.
pub(crate) fn project_of(held: &Held, files: &storage::Files) -> Result<(Project, Conversion), String> {
    match held {
        Held::File(text) => convert(text),
        Held::Split => storage::join(files),
        // The daily backup of a folder: its records name the snapshots it holds (`storage::snapshots`).
        Held::Folder(entries) => {
            let (mut prj, conv) = storage::join(files)?;
            let read = |name: &str| entries.iter().find(|(n, _)| n == name).map(|(_, content)| content.clone());
            storage::snapshots::fill(&mut prj, &read, &|files| storage::join(files).map(|(kept, _)| kept));
            Ok((prj, conv))
        }
    }
}

/// What an archive of a project folder holds of the project: `None` without a manifest
/// at its root, else the manifest's name and the files as the split format names them.
/// Refuses a name that leaves the folder when unpacked.
pub(crate) fn folder_files(entries: &[(String, Vec<u8>)]) -> Result<Option<(String, storage::Files)>, String> {
    for (name, _) in entries {
        if name.is_empty() || name.starts_with(['/', '\\']) || name.contains(['\\', ':']) || name.split('/').any(|c| c == "..") {
            return Err(tr_fmt!("The archive holds the file name {}, which leaves the folder", name));
        }
    }
    let Some((manifest, content)) = entries.iter().find(|(n, _)| !n.contains('/') && n.to_ascii_lowercase().ends_with(".oecproj")) else { return Ok(None) };
    let named = storage::library::Named::of_manifest(content);
    let mut files = storage::Files::new();
    let mut items = storage::Files::new();
    for (name, content) in entries {
        if named.is_file(name) {
            items.insert(name.clone(), content.clone());
            continue;
        }
        let split = if name == "project.json" {
            storage::INDEX.to_string()
        } else if let Some(file) = name.strip_prefix("documents/") {
            format!("{}{file}", storage::EMBEDDED)
        } else if name.starts_with("pages/") || name.starts_with("data/") {
            name.clone()
        } else {
            continue;
        };
        files.insert(split, content.clone());
    }
    crate::storage::library::restore(&mut files, &items)?;
    Ok(Some((manifest.clone(), files)))
}

/// Manifest of an archive (without reading the project).
pub fn manifest(bytes: &[u8]) -> Result<Manifest, String> {
    // Only the manifest is unpacked: an archive larger than the reader accepts still names its date.
    let m = crate::zip::read_entry(bytes, MANIFEST_FILE)?.ok_or_else(|| tr("The archive has no manifest").to_string())?;
    serde_json::from_slice(&m).map_err(|e| e.to_string())
}

/// Prefix of a packed project (see [`pack`]).
const PACKED: &str = "oec-deflate-base64:";
/// Prefix of a packed project that holds numbers no file can ([`Project::json_with_odd`]).
const PACKED_ODD: &str = "oec-odd-deflate-base64:";
/// Prefix of the reason why a project could not be packed ([`pack`]).
const NOT_PACKED: &str = "oec-error:";

/// The project file compressed (deflate) and as base64 text: about a tenth of the
/// JSON, for stores with a size limit such as the browser's local storage. A project with a
/// drawing that cannot be read is not packed without it: [`unpack`] gives the reason then. This copy is for the program
/// itself, so a number no file can hold does not keep the work of the user out of it: it comes back as infinite.
pub fn pack(prj: &Project) -> String {
    let json = match prj.checked_json() {
        Ok(json) => json,
        Err(e) => match prj.json_with_odd() {
            Some(json) => return format!("{PACKED_ODD}{}", crate::document::base64_encode(&miniz_oxide::deflate::compress_to_vec(json.as_bytes(), 6))),
            None => return format!("{NOT_PACKED}{e}"),
        },
    };
    format!("{PACKED}{}", crate::document::base64_encode(&miniz_oxide::deflate::compress_to_vec(json.as_bytes(), 6)))
}

/// Whether [`pack`] gave the reason instead of the project.
pub fn not_packed(text: &str) -> bool {
    text.starts_with(NOT_PACKED)
}

/// A project packed by [`pack`].
pub fn unpack(text: &str) -> Result<Project, String> {
    if let Some(reason) = text.strip_prefix(NOT_PACKED) {
        return Err(reason.to_string());
    }
    let odd = text.starts_with(PACKED_ODD);
    let data = text.strip_prefix(PACKED_ODD).or_else(|| text.strip_prefix(PACKED)).ok_or_else(|| tr("Not a packed project").to_string())?;
    let bytes = crate::document::base64_decode(data).ok_or_else(|| tr("Not a packed project").to_string())?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, crate::zip::MAX_UNPACKED).map_err(|_| tr("Not a packed project").to_string())?;
    // Before the project is read: a newer format it cannot read is refused, not a broken copy.
    refuse_newer_file(&json)?;
    let json = String::from_utf8_lossy(&json);
    if odd { Project::from_json_with_odd(&json) } else { Project::from_json(&json) }
}

#[cfg(test)]
mod tests;
