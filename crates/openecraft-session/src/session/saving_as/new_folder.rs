//! The folder a Save as writes, as a file system for its job ([`NewFolder`]).

use openecraft_core::fsys::{self, Entry, FileSystem, Fs, Stat};
use openecraft_core::store::layout;
use openecraft_i18n::{io_error, tr_fmt};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long apart the tries of [`NewFolder::finish_within`] are.
const AGAIN: Duration = Duration::from_millis(250);

/// The file system of the job: it notes what the job makes, refuses to change what somebody else made, and keeps the
/// manifest under another name until the project moves ([`NewFolder::finish`]). No program can open the folder before,
/// and [`NewFolder::clear`] removes what the job wrote and nothing else.
#[derive(Debug)]
pub(super) struct NewFolder {
    fs: Fs,
    manifest: PathBuf,
    aside: PathBuf,
    made: Mutex<Made>,
}

/// Why the manifest did not get its name ([`NewFolder::finish`]).
enum Unnamed {
    /// Another program holds the file, or the share does not answer: worth another try.
    ForNow(String),
    Failed(String),
}

/// An error of a share that does not answer now. Windows tells some only by their number (network path, name or
/// connection gone, time-out, no network).
fn is_out_of_reach(e: &io::Error) -> bool {
    use ErrorKind::*;
    matches!(e.kind(), TimedOut | Interrupted | WouldBlock | ConnectionReset | ConnectionAborted | ConnectionRefused | NotConnected | BrokenPipe | HostUnreachable | NetworkUnreachable | NetworkDown)
        || (cfg!(windows) && matches!(e.raw_os_error(), Some(53 | 54 | 59 | 64 | 67 | 121 | 1231 | 1232 | 1236)))
}

#[derive(Debug, Default)]
struct Made {
    /// The files, each with the hash of its content.
    files: HashMap<PathBuf, u64>,
    folders: Vec<PathBuf>,
}

fn hash(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn occupied(path: &Path) -> io::Error {
    io::Error::new(ErrorKind::AlreadyExists, format!("{}: exists", path.display()))
}

impl NewFolder {
    pub(super) fn new(fs: Fs, manifest: &Path) -> NewFolder {
        let mut aside = manifest.as_os_str().to_owned();
        aside.push(layout::SAVING);
        NewFolder { fs, manifest: manifest.to_path_buf(), aside: aside.into(), made: Mutex::default() }
    }

    /// Why nothing is written into its folder, which is not empty.
    pub(super) fn not_empty(&self) -> String {
        let dir = self.manifest.parent().unwrap_or(Path::new(""));
        layout::not_empty(dir, &self.fs.list(dir).unwrap_or_default())
    }

    fn made(&self) -> MutexGuard<'_, Made> {
        self.made.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn at<'a>(&'a self, path: &'a Path) -> &'a Path {
        if path == self.manifest { &self.aside } else { path }
    }

    fn is_made(&self, path: &Path) -> bool {
        self.made().files.contains_key(path)
    }

    /// Whether nothing is at `path`; an error when that cannot be told.
    fn is_vacant(&self, path: &Path) -> io::Result<bool> {
        match self.fs.stat(path) {
            Ok(_) => Ok(false),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(self.fs.link_target(path).is_none()),
            Err(e) => Err(e),
        }
    }

    /// Notes the file `path` after a write of `bytes`; one that stopped half-way with the part that is there.
    fn note(&self, path: &Path, bytes: &[u8], written: io::Result<()>) -> io::Result<()> {
        match &written {
            Ok(()) => _ = self.made().files.insert(path.to_path_buf(), hash(bytes)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(_) => {
                if let Some(part) = self.fs.read(path).ok().filter(|part| bytes.starts_with(part)) {
                    self.made().files.insert(path.to_path_buf(), hash(&part));
                }
            }
        }
        written
    }

    /// Whether the manifest has its name already: a share may do the rename and lose its answer. An error when that
    /// cannot be told.
    fn is_named(&self) -> io::Result<bool> {
        if !self.is_vacant(&self.aside)? {
            return Ok(false);
        }
        let written = self.made().files.get(&self.aside).copied();
        match self.fs.read(&self.manifest) {
            Ok(bytes) => Ok(written == Some(hash(&bytes))),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Makes the folder a project: the manifest gets its name, unless something has it by now.
    fn finish(&self) -> Result<(), Unnamed> {
        let why = |e: &io::Error| tr_fmt!("Cannot write {}: {}", self.manifest.display(), io_error(e));
        // One that cannot be told is not known to have failed.
        let unknown = |e: io::Error| Unnamed::ForNow(why(&e));
        if !self.is_named().map_err(unknown)? {
            if !self.is_vacant(&self.manifest).map_err(unknown)? {
                return Err(Unnamed::Failed(why(&occupied(&self.manifest))));
            }
            if let Err(e) = self.fs.rename(&self.aside, &self.manifest) {
                if !self.is_named().map_err(unknown)? {
                    return Err(if fsys::held(&e) || is_out_of_reach(&e) { Unnamed::ForNow(why(&e)) } else { Unnamed::Failed(why(&e)) });
                }
            }
        }
        if let Some(dir) = self.manifest.parent() {
            _ = self.fs.flush(dir);
        }
        Ok(())
    }

    /// [`NewFolder::finish`], tried again for `patience` while another program holds the manifest or the share does not
    /// answer. In the job: a call to a share may take long.
    pub(super) fn finish_within(&self, patience: Duration) -> Result<(), String> {
        // The browser has no clock here.
        let start = (!patience.is_zero()).then(Instant::now);
        loop {
            match self.finish() {
                Ok(()) => return Ok(()),
                Err(Unnamed::ForNow(_)) if start.is_some_and(|start| start.elapsed() < patience) => std::thread::sleep(AGAIN),
                Err(Unnamed::ForNow(why) | Unnamed::Failed(why)) => return Err(why),
            }
        }
    }

    /// Whether something is in the folder the job did not make: a program may have opened the project.
    pub(super) fn is_touched(&self) -> bool {
        let entries = self.manifest.parent().map(|dir| self.fs.list(dir).unwrap_or_default()).unwrap_or_default();
        let made = self.made();
        entries.iter().any(|entry| entry.path != self.manifest && !made.files.contains_key(&entry.path) && !made.folders.contains(&entry.path))
    }

    /// Removes the files the job wrote that still have its content, and the folders it made that are empty then. They stay
    /// on a share out of reach.
    pub(super) fn clear(&self) {
        let Made { mut files, folders } = std::mem::take(&mut *self.made());
        // The next Save as to this folder writes every file again, also those with the content of now.
        layout::forget(&self.fs, &self.manifest);
        // Renamed after all, on a share that did not say so.
        if let Some(manifest) = files.get(&self.aside).copied() {
            files.insert(self.manifest.clone(), manifest);
        }
        for (path, written) in files {
            let removed = match self.fs.read(&path) {
                Ok(bytes) if hash(&bytes) == written && self.fs.link_target(&path).is_none() => self.fs.remove_file(&path),
                Ok(_) => Ok(()),
                Err(e) => Err(e),
            };
            // Each further call would take as long.
            if removed.is_err_and(|e| is_out_of_reach(&e)) {
                return;
            }
        }
        // Those inside others were made after them.
        for folder in folders.iter().rev() {
            if self.fs.list(folder).is_ok_and(|entries| entries.is_empty()) {
                _ = self.fs.remove_dir(folder);
            }
        }
    }
}

impl FileSystem for NewFolder {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.fs.read(self.at(path))
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let path = self.at(path);
        let written = if self.is_made(path) { self.fs.write(path, bytes) } else { self.fs.create_new(path, bytes) };
        self.note(path, bytes, written)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let path = self.at(path);
        self.note(path, bytes, self.fs.create_new(path, bytes))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (self.at(from), self.at(to));
        if !self.is_made(to) && !self.is_vacant(to)? {
            return Err(occupied(to));
        }
        self.fs.rename(from, to)?;
        let mut made = self.made();
        let moved = |path: &Path| path.strip_prefix(from).ok().map(|rest| if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) });
        made.files = std::mem::take(&mut made.files).into_iter().filter(|(path, _)| path != to).map(|(path, hash)| (moved(&path).unwrap_or(path), hash)).collect();
        for folder in &mut made.folders {
            if let Some(new) = moved(folder) {
                *folder = new;
            }
        }
        Ok(())
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        let path = self.at(path);
        if !self.is_made(path) && !self.is_vacant(path)? {
            return Err(occupied(path));
        }
        self.fs.remove_file(path)?;
        self.made().files.remove(path);
        Ok(())
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        if !self.made().folders.iter().any(|folder| folder == path) && !self.is_vacant(path)? {
            return Err(occupied(path));
        }
        self.fs.remove_dir(path)?;
        self.made().folders.retain(|folder| folder != path);
        Ok(())
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        // Held to the end: another thread of the job making the same folder waits.
        let mut made = self.made();
        let mut missing = Vec::new();
        for folder in path.ancestors().filter(|folder| !folder.as_os_str().is_empty()) {
            if !self.is_vacant(folder)? {
                break;
            }
            missing.push(folder.to_path_buf());
        }
        self.fs.create_dir_all(path)?;
        made.folders.extend(missing.into_iter().rev());
        Ok(())
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut entries = self.fs.list(dir)?;
        for entry in entries.iter_mut().filter(|entry| entry.path == self.aside) {
            entry.name = self.manifest.file_name().unwrap_or_default().to_string_lossy().into_owned();
            entry.path.clone_from(&self.manifest);
        }
        Ok(entries)
    }
    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.fs.stat(self.at(path))
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.fs.flush(self.at(path))
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(self.at(path))
    }
    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        self.fs.link_target(self.at(path))
    }
    fn id(&self) -> u64 {
        self.fs.id()
    }
    fn hold(&self, path: &Path) -> io::Result<Box<dyn Send>> {
        let vacant = self.is_vacant(path)?;
        let held = self.fs.hold(path)?;
        if vacant && self.fs.exists(path) {
            self.made().files.insert(path.to_path_buf(), hash(&[]));
        }
        Ok(held)
    }
    fn try_hold(&self, path: &Path) -> io::Result<Option<Box<dyn Send>>> {
        let vacant = self.is_vacant(path)?;
        let held = self.fs.try_hold(path)?;
        if vacant && self.fs.exists(path) {
            self.made().files.insert(path.to_path_buf(), hash(&[]));
        }
        Ok(held)
    }
    fn is_held(&self, path: &Path) -> bool {
        self.fs.is_held(path)
    }
    fn nonce(&self) -> u64 {
        self.fs.nonce()
    }
    fn now(&self) -> std::time::SystemTime {
        self.fs.now()
    }
    fn barrier(&self) -> u64 {
        self.fs.barrier()
    }
    fn durable(&self, mark: u64) -> io::Result<bool> {
        self.fs.durable(mark)
    }
}
