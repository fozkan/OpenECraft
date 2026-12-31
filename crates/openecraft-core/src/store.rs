//! The project behind one interface: [`ProjectStore`] loads a project, takes
//! [`Changeset`]s of files and hands out single pages and embedded files. The units
//! are those of the split format (`storage`): pages, records, embedded files.
//! [`MemoryStore`] keeps them in memory (the browser and the website); [`FolderStore`]
//! is a split project folder (`storage::folder`), [`ProjectFolderStore`] a project folder,
//! [`ArchiveStore`] an archive (`.oecz`). Every store runs the same [`conformance`] suite.

use crate::archive::Conversion;
use crate::changes::{ChangeSet, Input};
use crate::error_kind::{coded, ErrorKind};
use crate::fsys::{self, Fs};
use crate::model::{FileFormat, Page, Project, FORMAT, NEWEST_FORMAT};
use crate::storage::{self, folder, Files};
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

mod archive_store;
pub mod cache;
pub mod conformance;
pub mod fold;
pub mod history;
pub mod journal_history;
pub mod integrity;
pub mod journal;
pub mod layout;
pub mod lease;
pub mod library_send;
pub mod library_sync;
pub mod local;
pub mod library_watch;
pub mod parts_folder;
pub mod parts_index;
pub mod parts_zip;
pub mod redo;
pub mod repair;
pub mod replay;
pub mod results;
pub mod share;
pub mod undecided;

pub use crate::storage::folder::{Saved, Tracked};
pub use archive_store::ArchiveStore;
pub use layout::{ProjectFolder, ProjectFolderStore};

/// A split project whose files a front end holds itself, without a disk: the folder the user picked
/// in the browser. Its project is read with [`MemoryStore::of_files`].
pub mod picked {
    pub use crate::storage::folder::{changed_by_both, changes, pick, read_picked, reformed, save_stopped, JOURNAL};
}

/// The path names the index file of a split project (`.oecp`).
pub fn is_split_index(path: &Path) -> bool {
    folder::is_index(path)
}

/// Where a split project saved as `chosen` goes: there, if the folder is empty or holds this
/// project already, otherwise into a new folder named like the project.
pub fn split_place(chosen: &Path) -> PathBuf {
    folder::place(chosen)
}

/// The files of the split project of `index` as its reader lists them, read without finishing
/// a save that was stopped: for tools that check the files themselves.
pub fn split_files(index: &Path) -> Result<Files, String> {
    folder::files_of(index)
}

/// The file of git that says that a merge waits in the work tree the project file `path` lies in; none without one. Read
/// without git, which is asked nothing before the user allowed what a repository names.
pub fn merge_under_way(path: &Path) -> Option<PathBuf> {
    let fs = fsys::native();
    let path = std::path::absolute(path).ok()?;
    let (top, git) = path.ancestors().skip(1).map(|dir| (dir, dir.join(".git"))).find(|(_, git)| fs.exists(git))?;
    // A linked work tree and a submodule have a file that names their folder of git.
    let folder = match fs.read(&git) {
        Ok(content) => top.join(String::from_utf8(content).ok()?.strip_prefix("gitdir:")?.trim()),
        Err(_) => git,
    };
    Some(folder.join("MERGE_HEAD")).filter(|head| fs.exists(head))
}

/// The journal of a save of the split project of `index` that was stopped (its name in the
/// folder), which the next open finishes; none when there is none.
pub fn split_stopped_save(index: &Path) -> Option<&'static str> {
    folder::stopped_save(index).then_some(folder::JOURNAL)
}

/// Keeps the original of a project of an older format before it is written over: a
/// project folder or split project as a copy of its folder (`<folder>.format<N>.bak`), a
/// project file or archive as `<file>.format<N>.bak` ([`backup_path`]). `read`: the bytes
/// of the file as they were read and converted; without them the file is read now. Returns
/// the copy, or none when nothing was converted or there is no file.
pub fn backup_original(path: &Path, conv: &Conversion, read: Option<&[u8]>) -> Result<Option<PathBuf>, String> {
    use fsys::FileSystem as _;
    if !conv.converted() {
        return Ok(None);
    }
    if is_folder(path) {
        return layout::backup_original(path, conv);
    }
    if let Some(bytes) = read {
        return crate::archive::keep_bytes(path, bytes, conv.from).map(Some);
    }
    match fsys::Native.read(path) {
        Ok(bytes) => crate::archive::backup_original(path, &bytes, conv),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))),
    }
}

/// Where [`backup_original`] keeps the original of `path` of the format `from` (`read`:
/// the bytes of a file as they were read). Refused for a folder at the root of a drive.
pub fn backup_path(path: &Path, from: FileFormat, read: &[u8]) -> Result<PathBuf, String> {
    if is_folder(path) { layout::backup_path(path, from) } else { Ok(crate::archive::backup_path(path, from, read)) }
}

/// Whether writing `prj` over a file of the format `from` raises it to a dated format, which
/// the versions that wrote it cannot open. A file older than [`FORMAT`] was asked about when it
/// was opened ([`Conversion::converted`]) and does not count.
pub fn raises(from: FileFormat, prj: &Project) -> bool {
    raises_to(from, prj.file_format(), NEWEST_FORMAT)
}

/// [`raises`] for a project written in `written` by a build whose newest format is `newest`.
fn raises_to(from: FileFormat, written: FileFormat, newest: FileFormat) -> bool {
    (FORMAT..written).contains(&from) && written.is_dated() && written <= newest
}

/// The format the project at `path` has on the disk when writing `prj` there raises it
/// ([`raises`]); none when it does not, or there is no project yet.
pub fn raised_from(fs: &dyn fsys::FileSystem, path: &Path, prj: &Project) -> Option<FileFormat> {
    // The disk is read only for a project that needs a dated format.
    if !prj.file_format().is_dated() {
        return None;
    }
    let from = format_at(fs, path)?;
    raises(from, prj).then_some(from)
}

/// The format the file or folder at `path` names; a file that names none has format 0, whatever it is.
fn format_at(fs: &dyn fsys::FileSystem, path: &Path) -> Option<FileFormat> {
    if layout::is_manifest(path) {
        return layout::format_on_disk(fs, path);
    }
    let bytes = fs.read(path).ok()?;
    if is_split_index(path) { storage::index_format(&bytes) } else { Some(crate::archive::file_format(&bytes)) }
}

/// The format of the project at `path` when it is older than [`FORMAT`]: a save of another project there keeps it
/// first ([`keep_original`]). None where no project is.
pub fn older_at(path: &Path) -> Option<FileFormat> {
    use fsys::FileSystem as _;
    let from = format_at(&fsys::Native, path).filter(|from| *from < FORMAT)?;
    if is_folder(path) {
        return Some(from);
    }
    let (_, conv) = crate::archive::read_project(&fsys::Native.read(path).ok()?).ok()?;
    conv.converted().then_some(conv.from)
}

/// Keeps the project at `path`, of the format `from`, as it is on the disk before it is written
/// over in a newer format, beside it as [`backup_original`] does. Returns the copy.
pub fn keep_original(path: &Path, from: FileFormat) -> Result<PathBuf, String> {
    use fsys::FileSystem as _;
    if is_folder(path) {
        return layout::keep_original(path, from);
    }
    let bytes = fsys::Native.read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)))?;
    crate::archive::keep_bytes(path, &bytes, from)
}

/// A project folder or split project: kept as a copy of its folder.
fn is_folder(path: &Path) -> bool {
    layout::is_manifest(path) || is_split_index(path)
}

/// Counts the commits of a store; a store opened from storage starts at 0.
pub type Revision = u64;

/// A project as a store hands it out.
pub struct Loaded {
    pub project: Project,
    pub conversion: Conversion,
    /// Files changed since this app last wrote the store (a git merge or pull, another
    /// program), by path; empty when nothing is known (`integrity`). Run the project data
    /// check (`check_project_data`) when there are any.
    pub changed: Vec<String>,
}

/// What a store holds besides the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub revision: Revision,
    /// Version of the file layout (`storage::LAYOUT`).
    pub layout: u32,
    pub files: usize,
}

/// The rows to change in one commit. Paths are those of the split format.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changeset {
    /// `pages/<id>.json` and `pages/<id>.graphics.json` (`storage::graphics`).
    pub pages: Files,
    /// The index and the `data/` files.
    pub records: Files,
    /// Paths that no longer exist.
    pub removed: BTreeSet<String>,
    /// `files/<sha256>.<ext>`: embedded files.
    pub files: Files,
    /// The files of the grouped kinds (`data/cables/…`) as the store held them before (the split
    /// of `old`): a folder merges a copy another program changed with them record by record.
    pub bases: Files,
    /// The files of the snapshots of revisions and baselines a project folder writes beside the
    /// records that name them (`storage::snapshots`, `revisions/…`): named by their content, never
    /// changed or removed by a commit.
    pub snapshots: Files,
}

impl Changeset {
    /// The changes that turn the stored `old` into `new`; without `old` all of `new`.
    /// Only what differs is serialized (`storage::split_since`). Embedded files that
    /// `new` no longer uses stay in the store: they are named by their content.
    pub fn between(old: Option<&Project>, new: &Project) -> Result<Changeset, String> {
        Changeset::between_as(old, new, false)
    }

    /// [`Changeset::between`]; with `upgrade`, `old` was read from files of an older layout or
    /// format, or with other rows (`storage::pages_stale`): every file is written. For a store
    /// without files of its own yet; a store that has files commits [`ProjectStore::changes`].
    pub fn between_as(old: Option<&Project>, new: &Project, upgrade: bool) -> Result<Changeset, String> {
        Changeset::between_in(old, new, upgrade, &storage::nothing_present)
    }

    /// [`Changeset::between_as`] for a store whose files `present` names: a large record keeps
    /// the file of its own it has there (`storage::split_in`). [`ProjectStore::changes`].
    pub fn between_in(old: Option<&Project>, new: &Project, upgrade: bool, present: storage::Present) -> Result<Changeset, String> {
        let (changed, kept) = storage::split_since_in(new, old, upgrade, present)?;
        // shortcut: removed found by splitting all of old, O(project); `Changeset::touched_in` splits only what changed
        let before = old.map(|old| storage::split_held(old, present)).transpose()?.unwrap_or_default();
        Ok(Changeset::assemble(old, new, changed, &kept, before, present))
    }

    /// [`Changeset::between_in`] after operations that changed the inputs `set` since the store
    /// held `old` (a fold of the operation journal, plan 3.26 PR 2 and PR 6): only the pages, fields
    /// and device rows that changed are split, of `new` to write them and of `old` to find the files
    /// that go. After operations on what pages hold alone, only the pages they touched are compared.
    /// The device table is split whole when the rows changed are not known for certain
    /// ([`device_rows`]); the whole project is compared when `set` does not name the pages
    /// ([`touched_pages`]) or a project lacks ids of its devices.
    pub fn touched_in(old: &Project, new: &Project, set: &ChangeSet, present: storage::Present) -> Result<Changeset, String> {
        let has_ids = |prj: &Project| prj.device_ids_current() && prj.device_tables_agree();
        let Some(pages) = touched_pages(old, new, set).filter(|_| has_ids(old) && has_ids(new)) else {
            return Changeset::between_in(Some(old), new, false, present);
        };
        let mut scope = storage::Scope { pages, ..Default::default() };
        // What shows a tag whose id is another now is written again, though its text stays.
        let moved = new.refs_moved_from(old);
        // A step with any other operation ends by settling the texts bound to the devices and cables
        // (`Project::settle_device_refs`), on pages and in fields that no operation names.
        if !moved.is_empty() || set.iter().any(|input| !matches!(input, Input::Page(_))) {
            let was: HashMap<u64, &Page> = old.pages.iter().map(|pg| (pg.id, pg)).collect();
            scope.pages.extend(new.pages.iter().filter(|pg| moved.on(pg) || was.get(&pg.id).is_none_or(|was| *was != *pg)).map(|pg| pg.id));
            scope.fields = storage::other_fields(new, old);
            if !moved.is_empty() {
                // The tables by device are keyed by the ids: the file of the id a tag had goes.
                scope.fields.extend(Project::REF_FIELDS.into_iter().filter(|field| *field != "pages").chain(storage::BY_DEVICE));
            }
            if scope.fields.contains(&"devices") {
                scope.devices = device_rows(old, new, set, present);
                scope.fields.retain(|field| *field != "devices" || scope.devices.is_none());
            }
        }
        let (changed, kept) = storage::split_scope(new, Some(old), &scope, present)?;
        let (before, _) = storage::split_scope(old, None, &scope, present)?;
        Ok(Changeset::assemble(Some(old), new, changed, &kept, before, present))
    }

    /// The changeset of the files `changed` of `new` (the others `kept`) over those `before` of
    /// `old` that the split of `old` gave for them.
    fn assemble(old: Option<&Project>, new: &Project, mut changed: Files, kept: &storage::Kept, before: Files, present: storage::Present) -> Changeset {
        // The counter of ids is a file of client 0 only, and files read again give client 0: a working copy of another
        // number has none, which is no removal.
        let mut gone: BTreeSet<String> = before.keys().filter(|name| !changed.contains_key(*name) && !kept.covers(name) && *name != storage::NEXT_ID_FILE).cloned().collect();
        // Files of the grouped kinds the store has that the split of `old` does not name: a copy of a
        // record a merge left in another file, a record file of an older layout.
        let projects: Vec<&Project> = old.into_iter().chain([new]).collect();
        gone.extend(storage::grouped_leftovers(&projects, &changed, kept).into_iter().filter(|name| present(name)));
        // A group file whose last record went stays, empty (`storage::emptied_groups`).
        let emptied = storage::emptied_groups(gone.iter(), &changed);
        gone.retain(|name| !emptied.contains_key(name));
        changed.extend(emptied);
        let bases: Files = before.into_iter().filter(|(name, _)| storage::group_kind(name).is_some() && changed.contains_key(name)).collect();
        // A page removed takes its graphics file along, also an empty one the split of `old` does not name.
        let ids: BTreeSet<u64> = new.pages.iter().map(|pg| pg.id).collect();
        gone.extend(old.iter().flat_map(|old| &old.pages).filter(|pg| !ids.contains(&pg.id)).map(|pg| storage::graphics::path(pg.id)));
        // The graphics file of a page that stays stays too (`storage::graphics::stay`).
        let page_stays = |page: &String| changed.contains_key(page) || kept.covers(page);
        let (stay, removed): (Vec<String>, Vec<String>) = gone.into_iter().partition(|name| storage::graphics::page_file(name).is_some_and(|page| page_stays(&page)));
        changed.extend(stay.into_iter().map(|name| (name, storage::graphics::empty_file())));
        let removed: BTreeSet<String> = removed.into_iter().collect();
        let mut set = Changeset { removed, bases, ..Default::default() };
        for (path, content) in changed {
            set.file_set(&path).insert(path, content);
        }
        set
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.records.is_empty() && self.removed.is_empty() && self.files.is_empty() && self.snapshots.is_empty()
    }

    fn file_set(&mut self, path: &str) -> &mut Files {
        if path.starts_with("pages/") {
            &mut self.pages
        } else if path.starts_with("files/") {
            &mut self.files
        } else {
            &mut self.records
        }
    }
}

/// The pages operations that changed `set` may have changed between `old` and `new`: those
/// `set` names, and those added or removed. None when the pages are to be compared whole:
/// `set` does not know what changed, the rows of the structures changed (every page names its
/// identifiers by them), or page ids repeat (the pages are kept in the index then).
pub fn touched_pages(old: &Project, new: &Project, set: &ChangeSet) -> Option<BTreeSet<u64>> {
    if set.contains(Input::All) || set.contains(Input::Area("structures")) || old.structures.segments != new.structures.segments {
        return None;
    }
    let ids = |prj: &Project| -> Option<BTreeSet<u64>> {
        let ids: BTreeSet<u64> = prj.pages.iter().map(|pg| pg.id).collect();
        (ids.len() == prj.pages.len()).then_some(ids)
    };
    let (was, now) = (ids(old)?, ids(new)?);
    let mut pages: BTreeSet<u64> = set.iter().filter_map(|input| if let Input::Page(id) = input { Some(id) } else { None }).collect();
    pages.extend(was.symmetric_difference(&now));
    Some(pages)
}

/// The ids of the device rows that `set` names ([`ChangeSet::records`]); none when the table is to be split
/// whole: `set` does not name the rows, a row beside them differs or has another id, or the store holds the
/// table as one file.
fn device_rows(old: &Project, new: &Project, set: &ChangeSet, present: storage::Present) -> Option<BTreeSet<u64>> {
    let ids = set.records("devices")?;
    // A row missed would never be written: those not named are compared.
    fn beside<'a>(prj: &'a Project, ids: &'a BTreeSet<u64>) -> impl Iterator<Item = (Option<u64>, &'a crate::model::DeviceData)> {
        prj.devices.iter().map(|(tag, row)| (prj.devices.id_of(tag.as_str()), row)).filter(|(id, _)| id.is_none_or(|id| !ids.contains(&id)))
    }
    if !beside(old, &ids).eq(beside(new, &ids)) || present("data/devices.json") {
        return None;
    }
    // The last row of a group file went: a row that stays is written beside it, since a commit that removes
    // files of the table and writes none has emptied it (`storage::kind_written`).
    let mut ids = ids;
    if !storage::has_rows_beside(new, &ids) {
        ids.extend(new.devices.keys().next().and_then(|tag| new.names.get(tag.as_str()).copied()));
    }
    Some(ids)
}

pub trait ProjectStore {
    /// The stored project.
    fn load(&self) -> Result<Loaded, String>;
    /// Applies the changes as one step: all or nothing.
    fn commit(&mut self, changes: &Changeset) -> Result<Revision, String>;
    /// The page with this id, if the store has it.
    fn read_page(&self, id: u64) -> Result<Option<Page>, String>;
    /// Stores an embedded file; returns its hash (SHA-256, hex).
    fn put_file(&mut self, ext: &str, bytes: &[u8]) -> Result<String, String> {
        let (hash, path) = storage::embedded_path(ext, bytes);
        if self.get_file(&hash)?.is_none() {
            let mut set = Changeset::default();
            set.files.insert(path, bytes.to_vec());
            self.commit(&set)?;
        }
        Ok(hash)
    }
    fn get_file(&self, hash: &str) -> Result<Option<Vec<u8>>, String>;
    /// The content of a stored file by its path in the split format.
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, String>;
    fn meta(&self) -> Meta;
    /// What the last [`ProjectStore::commit`] or [`ProjectStore::save`] did: the files written or removed
    /// and the files another program had changed, which were kept (a store that cannot see
    /// that counts none). Zero after a failed call that wrote nothing.
    fn saved(&self) -> Saved;

    /// Makes the store hold `prj`: one commit of what differs from the stored project.
    fn save(&mut self, prj: &Project) -> Result<Revision, String> {
        let Loaded { project: old, conversion, .. } = self.load()?;
        let stale = conversion.converted() || self.pages_stale(&old)?;
        let changes = self.changes(Some(&old), prj, stale)?;
        self.commit(&changes)
    }

    /// [`Changeset::between_as`] for this store: a large record keeps the file of its own it has
    /// in the store (`storage::split_in`).
    fn changes(&self, old: Option<&Project>, new: &Project, upgrade: bool) -> Result<Changeset, String> {
        Changeset::between_in(old, new, upgrade, &|path| self.read_file(path).is_ok_and(|file| file.is_some()))
    }

    /// [`Changeset::touched_in`] for this store: the changes of operations that changed the
    /// inputs `set` since the store held `old`.
    fn touched(&self, old: &Project, new: &Project, set: &ChangeSet) -> Result<Changeset, String> {
        Changeset::touched_in(old, new, set, &|path| self.read_file(path).is_ok_and(|file| file.is_some()))
    }

    /// Whether the files of the store are of an older layout or format, or name other rows than `base`
    /// has (`storage::pages_stale`): the next commit writes every file. Ask once after the project was
    /// read and pass the answer to [`ProjectStore::changes`].
    fn pages_stale(&self, base: &Project) -> Result<bool, String> {
        let (index, structures) = (self.read_file(storage::INDEX)?, self.read_file("data/structures.json")?);
        Ok(storage::pages_stale(index.as_deref(), structures.as_deref(), base))
    }

    /// [`ProjectStore::commit`] with the counts. Files another program changed are counted
    /// in `foreign`, not an error: the rest of the changes is stored, the caller reads the
    /// project again.
    fn commit_counted(&mut self, changes: &Changeset) -> Result<Saved, String> {
        let result = self.commit(changes);
        counted(result, self.saved())
    }

    /// [`ProjectStore::save`] with the counts, as [`ProjectStore::commit_counted`].
    fn save_counted(&mut self, prj: &Project) -> Result<Saved, String> {
        let result = self.save(prj);
        counted(result, self.saved())
    }
}

/// The end of a commit that did `saved`: one that kept files of another program is refused as
/// [`ProjectStore::commit_counted`] says, any other is a new revision.
fn finished(saved: Saved, revision: &mut Revision) -> Result<Revision, String> {
    if saved.foreign > 0 {
        return Err(kept_as_they_are(saved.foreign));
    }
    *revision += 1;
    Ok(*revision)
}

/// An error for a save that is recorded but not finished.
fn pending(seen: Option<&Tracked>) -> Result<(), String> {
    seen.and_then(Tracked::pending).map_or(Ok(()), |error| Err(folder::recorded(error)))
}

/// The error for `n` files of another program a save or commit kept.
fn kept_as_they_are(n: usize) -> String {
    coded(ErrorKind::ChangedElsewhere, tr_fmt!("{} files were changed by another program and kept as they are", n))
}

fn counted(result: Result<Revision, String>, saved: Saved) -> Result<Saved, String> {
    match result {
        Ok(_) => Ok(saved),
        Err(_) if saved.foreign > 0 => Ok(saved),
        Err(e) => Err(e),
    }
}

/// The files of a store and the commits made.
#[derive(Default)]
struct Core {
    files: Files,
    revision: Revision,
    last: Saved,
}

impl Core {
    fn from_project(prj: &Project) -> Result<Core, String> {
        Ok(Core { files: storage::split(prj)?, ..Default::default() })
    }

    fn apply(&mut self, changes: &Changeset) -> Revision {
        // The empty group files of a kind that has no records left go with its order.
        let emptied = storage::groups_of_emptied_kinds(self.files.keys(), &changes.removed, &changes.records);
        for name in changes.removed.iter().chain(&emptied) {
            self.files.remove(name);
        }
        for set in [&changes.pages, &changes.records, &changes.files] {
            self.files.extend(set.iter().map(|(path, content)| (path.clone(), content.clone())));
        }
        self.revision += 1;
        self.last = Saved { changed: changes.removed.len() + emptied.len() + changes.pages.len() + changes.records.len() + changes.files.len(), foreign: 0 };
        self.revision
    }

    fn load(&self) -> Result<Loaded, String> {
        storage::join(&self.files).map(|(project, conversion)| Loaded { project, conversion, changed: Vec::new() })
    }

    fn read_page(&self, id: u64) -> Result<Option<Page>, String> {
        Ok(self.load()?.project.pages.into_iter().find(|pg| pg.id == id))
    }

    /// The hash of an embedded file and the changes that add it (none: the store has it).
    fn file_changes(&self, ext: &str, bytes: &[u8]) -> (String, Option<Changeset>) {
        let (hash, path) = storage::embedded_path(ext, bytes);
        if self.get_file(&hash).is_some() {
            return (hash, None);
        }
        let mut set = Changeset::default();
        set.files.insert(path, bytes.to_vec());
        (hash, Some(set))
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }

    fn get_file(&self, hash: &str) -> Option<Vec<u8>> {
        let prefix = format!("files/{hash}.");
        self.files.range(prefix.clone()..).next().filter(|(path, _)| path.starts_with(&prefix)).map(|(_, content)| content.clone())
    }

    fn meta(&self) -> Meta {
        Meta { revision: self.revision, layout: storage::LAYOUT, files: self.files.len() }
    }
}

/// A store that lives in memory.
#[derive(Default)]
pub struct MemoryStore(Core);

impl MemoryStore {
    pub fn new(prj: &Project) -> Result<MemoryStore, String> {
        Core::from_project(prj).map(MemoryStore)
    }

    /// The store of the files of a split project read elsewhere (a folder picked in the browser).
    pub fn of_files(files: Files) -> MemoryStore {
        MemoryStore(Core { files, ..Default::default() })
    }

    /// The files of the store.
    pub fn into_files(self) -> Files {
        self.0.files
    }
}

/// A split project folder (`.oecp`). Reads go to the files of the folder. The store remembers
/// them as it read or last wrote them ([`Tracked`]): a commit or save keeps what another program
/// changed since and counts it ([`Saved::foreign`]).
pub struct FolderStore {
    fs: Fs,
    index: PathBuf,
    /// The files as [`ProjectStore::load`] read them or the last save left them.
    seen: Mutex<Option<Tracked>>,
    /// What opening the folder noted ([`Tracked::notes`]).
    notes: Vec<String>,
    revision: Revision,
    last: Saved,
}

impl FolderStore {
    /// Opens the project of an index file.
    pub fn open(index: &Path) -> Result<FolderStore, String> {
        FolderStore::open_in(&fsys::native(), index)
    }

    /// [`FolderStore::open`] on the file system `fs`.
    pub fn open_in(fs: &Fs, index: &Path) -> Result<FolderStore, String> {
        let notes = folder::ready(&**fs, index)?;
        Ok(FolderStore { notes, ..FolderStore::with(fs, index, None) })
    }

    fn with(fs: &Fs, index: &Path, seen: Option<Tracked>) -> FolderStore {
        FolderStore { fs: fs.clone(), index: index.to_path_buf(), seen: Mutex::new(seen), notes: Vec::new(), revision: 0, last: Saved::default() }
    }

    /// Writes the project into the folder of the index file and opens it.
    pub fn create(index: &Path, prj: &Project) -> Result<FolderStore, String> {
        FolderStore::create_in(&fsys::native(), index, prj)
    }

    /// [`FolderStore::create`] on the file system `fs`.
    pub fn create_in(fs: &Fs, index: &Path, prj: &Project) -> Result<FolderStore, String> {
        let (_, seen) = folder::write_whole(&**fs, index, &storage::split(prj)?)?;
        Ok(FolderStore::with(fs, index, Some(seen)))
    }

    /// Saves `prj` as the project of `index` for a session that keeps what it saw of the files
    /// (`seen`, [`FolderStore::into_seen`]) between its saves: files another program changed since
    /// are kept and counted, a file changed by both is an error and nothing is written. What was
    /// seen of another project, or nothing, makes the folder hold `prj`.
    /// A save that is recorded but not finished ([`Tracked::pending`]) is an error that says so.
    pub fn save_to(index: &Path, prj: &Project, seen: &mut Option<Tracked>) -> Result<Saved, String> {
        let saved = FolderStore::save_recorded(index, prj, seen)?;
        pending(seen.as_ref())?;
        Ok(saved)
    }

    /// [`FolderStore::save_to`] that counts a save as done once it is recorded: `seen` then tells why it is not
    /// finished ([`Tracked::pending`]).
    pub fn save_recorded(index: &Path, prj: &Project, seen: &mut Option<Tracked>) -> Result<Saved, String> {
        folder::save_tracked_in(&fsys::Native, index, prj, seen)
    }

    /// [`FolderStore::save_recorded`] for the project of a server, which counts before its files: those changed by both are
    /// replaced and named in `seen` ([`Tracked::replaced`]), after `keep` got them as they are. An error is never such a
    /// file: nothing was written.
    pub fn save_replacing(index: &Path, prj: &Project, seen: &mut Option<Tracked>, keep: folder::Keep) -> Result<Saved, String> {
        folder::save_replacing_in(&fsys::Native, index, prj, seen, keep)
    }

    /// Finishes a save that is recorded only ([`Tracked::pending`]) without another one; after an error it still is.
    pub fn finish_recorded(index: &Path, seen: &mut Option<Tracked>) -> Result<(), String> {
        folder::finish_in(&fsys::Native, index, seen)
    }

    /// The project as [`ProjectStore::load`] reads it, without remembering its files for a save:
    /// for tools that only read.
    pub fn peek(&self) -> Result<Loaded, String> {
        let (project, conversion) = storage::join(&folder::read_in(&*self.fs, &self.index)?)?;
        Ok(Loaded { project, conversion, changed: Vec::new() })
    }

    /// The project with what was seen of its files, for a session that keeps both and saves
    /// with [`FolderStore::save_to`].
    pub fn read(index: &Path) -> Result<(Loaded, Tracked), String> {
        let store = FolderStore::open(index)?;
        let loaded = store.load()?;
        Ok((loaded, store.into_seen().unwrap_or_default()))
    }

    /// What the store knows of the files, for a session that saves later
    /// ([`FolderStore::save_to`]); none before a load or save.
    pub fn into_seen(self) -> Option<Tracked> {
        self.seen.into_inner().unwrap_or_else(|e| e.into_inner())
    }

    fn is_file(&self, name: &str) -> bool {
        self.fs.is_file(&folder::path_of(&self.index, name))
    }
}

impl ProjectStore for MemoryStore {
    fn load(&self) -> Result<Loaded, String> {
        self.0.load()
    }
    fn commit(&mut self, changes: &Changeset) -> Result<Revision, String> {
        Ok(self.0.apply(changes))
    }
    fn read_page(&self, id: u64) -> Result<Option<Page>, String> {
        self.0.read_page(id)
    }
    fn put_file(&mut self, ext: &str, bytes: &[u8]) -> Result<String, String> {
        let (hash, set) = self.0.file_changes(ext, bytes);
        if let Some(set) = set {
            self.0.apply(&set);
        }
        Ok(hash)
    }
    fn get_file(&self, hash: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get_file(hash))
    }
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.read_file(path))
    }
    fn meta(&self) -> Meta {
        self.0.meta()
    }
    fn saved(&self) -> Saved {
        self.0.last
    }
}

impl ProjectStore for FolderStore {
    fn load(&self) -> Result<Loaded, String> {
        let (project, conversion, mut seen) = folder::open_tracked_in(&*self.fs, &self.index)?;
        seen.note_first(self.notes.clone());
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(seen);
        Ok(Loaded { project, conversion, changed: Vec::new() })
    }
    fn commit(&mut self, changes: &Changeset) -> Result<Revision, String> {
        self.last = Saved::default();
        let mut removed = changes.removed.clone();
        // The empty group files of a kind that has no records left go with its order.
        removed.extend(storage::groups_of_emptied_kinds(&folder::names(&*self.fs, &self.index)?, &changes.removed, &changes.records));
        let seen = self.seen.get_mut().unwrap_or_else(|e| e.into_inner());
        let writes = [&changes.pages, &changes.records, &changes.files];
        self.last = folder::commit_tracked_in(&*self.fs, &self.index, &writes, &removed, seen).map_err(|e| tr_fmt!("The commit failed: {}", e))?;
        pending(seen.as_ref())?;
        finished(self.last, &mut self.revision)
    }
    fn save(&mut self, prj: &Project) -> Result<Revision, String> {
        self.last = Saved::default();
        let seen = self.seen.get_mut().unwrap_or_else(|e| e.into_inner());
        self.last = folder::save_tracked_in(&*self.fs, &self.index, prj, seen)?;
        pending(seen.as_ref())?;
        finished(self.last, &mut self.revision)
    }
    fn changes(&self, old: Option<&Project>, new: &Project, upgrade: bool) -> Result<Changeset, String> {
        Changeset::between_in(old, new, upgrade, &|name| self.is_file(name))
    }
    fn touched(&self, old: &Project, new: &Project, set: &ChangeSet) -> Result<Changeset, String> {
        Changeset::touched_in(old, new, set, &|name| self.is_file(name))
    }
    // shortcut: reads the whole project for one page, as the project folder does
    fn read_page(&self, id: u64) -> Result<Option<Page>, String> {
        Ok(self.peek()?.project.pages.into_iter().find(|pg| pg.id == id))
    }
    fn get_file(&self, hash: &str) -> Result<Option<Vec<u8>>, String> {
        let prefix = format!("{}{hash}.", storage::EMBEDDED);
        match folder::names(&*self.fs, &self.index)?.into_iter().find(|name| name.starts_with(&prefix)) {
            Some(name) => self.read_file(&name),
            None => Ok(None),
        }
    }
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        let file = folder::path_of(&self.index, path);
        match self.fs.read(&file) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(tr_fmt!("Cannot read {}: {}", file.display(), openecraft_i18n::io_error(&e))),
        }
    }
    fn meta(&self) -> Meta {
        Meta { revision: self.revision, layout: storage::LAYOUT, files: folder::names(&*self.fs, &self.index).map_or(0, |names| names.len()) }
    }
    fn saved(&self) -> Saved {
        self.last
    }
}

#[cfg(test)]
mod tests;
