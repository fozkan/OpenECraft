//! An archive (`.oecz`) as a [`ProjectStore`]: the files of the split project it holds, read
//! once. A commit writes the archive anew in one step, with the date and the comment it had.

use super::{Changeset, Core, Loaded, Meta, ProjectStore, Revision, Saved};
use crate::archive::{self, ArchiveOptions, Held, Manifest};
use crate::fsys::{self, Fs};
use crate::model::{Page, Project};
use crate::storage::{self, stamps};
use openecraft_i18n::{io_error, tr_fmt};
use std::path::{Path, PathBuf};

/// A store in one archive file.
///
/// - An archive of version 1 (one project file) becomes one of split files with its first commit.
/// - An archive of a project folder is only read: it also holds the history, the models and the
///   library of the folder, which a commit of the project alone would leave behind.
/// - The PDF of all pages an archive may hold shows the project as it was: a commit leaves it out.
pub struct ArchiveStore {
    fs: Fs,
    path: PathBuf,
    core: Core,
    held: Held,
    manifest: Manifest,
    /// Hash of the archive as it was read or last written: a commit writes over no other.
    seen: String,
}

impl ArchiveStore {
    /// Opens the archive `path`.
    pub fn open(path: &Path) -> Result<ArchiveStore, String> {
        ArchiveStore::open_in(&fsys::native(), path)
    }

    /// [`ArchiveStore::open`] on the file system `fs`.
    pub fn open_in(fs: &Fs, path: &Path) -> Result<ArchiveStore, String> {
        let bytes = fs.read(path).map_err(|e| cannot_read(path, &e))?;
        ArchiveStore::of_bytes(fs, path, &bytes)
    }

    /// The archive `path` whose content was read already (`bytes`).
    pub fn of_bytes(fs: &Fs, path: &Path, bytes: &[u8]) -> Result<ArchiveStore, String> {
        let (manifest, held, files) = archive::unpacked(bytes)?;
        let core = Core { files, ..Default::default() };
        let mut store = ArchiveStore { fs: fs.clone(), path: path.to_path_buf(), core, held, manifest, seen: stamps::hash(bytes) };
        if matches!(store.held, Held::File(_)) {
            // A project that cannot be split is still read; its first commit says why not.
            store.core.files = storage::split(&store.load()?.project).unwrap_or_default();
        }
        Ok(store)
    }

    /// Writes `prj` into the archive `path` and opens it.
    pub fn create(path: &Path, prj: &Project) -> Result<ArchiveStore, String> {
        ArchiveStore::create_in(&fsys::native(), path, prj)
    }

    /// [`ArchiveStore::create`] on the file system `fs`.
    pub fn create_in(fs: &Fs, path: &Path, prj: &Project) -> Result<ArchiveStore, String> {
        let bytes = ArchiveStore::write_in(fs, path, prj, &ArchiveOptions::default(), Vec::new())?;
        ArchiveStore::of_bytes(fs, path, &bytes)
    }

    /// Writes `prj` into the archive `path` with the comment, the date and the PDF of `opts`
    /// (drawn with `reports`), without opening it. Returns what was written.
    pub fn write(path: &Path, prj: &Project, opts: &ArchiveOptions, reports: archive::Reports) -> Result<Vec<u8>, String> {
        ArchiveStore::write_in(&fsys::native(), path, prj, opts, reports)
    }

    fn write_in(fs: &Fs, path: &Path, prj: &Project, opts: &ArchiveOptions, reports: archive::Reports) -> Result<Vec<u8>, String> {
        let bytes = archive::archive_with(prj, opts, reports)?;
        fs.write(path, &bytes).map_err(|e| cannot_write(path, &e))?;
        Ok(bytes)
    }

    /// What the archive says of itself.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
}

fn cannot_read(path: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot read {}: {}", path.display(), io_error(e))
}

fn cannot_write(path: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot write {}: {}", path.display(), io_error(e))
}

impl ProjectStore for ArchiveStore {
    fn load(&self) -> Result<Loaded, String> {
        let (project, conversion) = archive::project_of(&self.held, &self.core.files)?;
        Ok(Loaded { project, conversion, changed: Vec::new() })
    }
    fn commit(&mut self, changes: &Changeset) -> Result<Revision, String> {
        self.core.last = Saved::default();
        if matches!(self.held, Held::Folder(_)) {
            return Err(tr_fmt!("{} is the archive of a project folder and is only read: import it as a project folder to change the project", self.path.display()));
        }
        // Written through a link, so that the link stays.
        let path = fsys::written_path(&*self.fs, &self.path);
        match self.fs.read(&path) {
            Ok(now) if stamps::hash(&now) != self.seen => return Err(tr_fmt!("{} was changed by another program since it was read: open it again and repeat the changes", self.path.display())),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(cannot_read(&path, &e)),
            _ => {}
        }
        let files = if self.core.files.is_empty() { storage::split(&self.load()?.project)? } else { self.core.files.clone() };
        // Write first: a failed write leaves the store as it was.
        let mut next = Core { files, revision: self.core.revision, last: Saved::default() };
        let revision = next.apply(changes);
        let (bytes, manifest) = archive::packed(&next.files, &self.manifest)?;
        self.fs.write_atomic(&path, &bytes).map_err(|e| cannot_write(&path, &e))?;
        (self.core, self.held, self.manifest, self.seen) = (next, Held::Split, manifest, stamps::hash(&bytes));
        Ok(revision)
    }
    // shortcut: joins the whole project for one page, as the memory store does
    fn read_page(&self, id: u64) -> Result<Option<Page>, String> {
        Ok(self.load()?.project.pages.into_iter().find(|pg| pg.id == id))
    }
    fn put_file(&mut self, ext: &str, bytes: &[u8]) -> Result<String, String> {
        let (hash, set) = self.core.file_changes(ext, bytes);
        if let Some(set) = set {
            self.commit(&set)?;
        }
        Ok(hash)
    }
    fn get_file(&self, hash: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.core.get_file(hash))
    }
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.core.read_file(path))
    }
    fn meta(&self) -> Meta {
        self.core.meta()
    }
    fn saved(&self) -> Saved {
        self.core.last
    }
}

#[cfg(test)]
mod tests;
