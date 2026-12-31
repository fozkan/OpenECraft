//! The file system layer (roadmap 3.30): the project folder store, the split folder
//! store, the working copy record and the writer of the operation journal (roadmap 3.26,
//! `store::journal`) read and write files through [`FileSystem`], never through
//! `std::fs` (a convention test), as does the open cache (3.27, `store::cache`). [`Native`]
//! is the file system of the desktop; [`MemoryFs`] keeps the files in memory (tests,
//! stores kept in memory); [`mirror::MirrorFs`] is the browser's: files in memory whose
//! changes a worker writes to the private file system (OPFS) in order.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Bound;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub mod mirror;

/// A file system shared by the stores of one application.
pub type Fs = Arc<dyn FileSystem>;

/// Writes the new file `path` (an error when it exists) readable by its owner alone where the
/// system keeps that per file (Unix; on Windows the user's local application data is its own):
/// a key of the user. It is written under another name, flushed and then put in its place, so
/// that a full disk or a power cut leaves no part of it at `path`.
pub fn create_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{:016x}.tmp", Native.nonce()));
    let tmp = PathBuf::from(tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&tmp).and_then(|mut file| io::Write::write_all(&mut file, bytes));
    let placed = written.and_then(|()| Native.flush(&tmp)).and_then(|()| match std::fs::hard_link(&tmp, path) {
        // A file system without second names (FAT).
        Err(e) if e.kind() != ErrorKind::AlreadyExists && !Native.exists(path) => std::fs::rename(&tmp, path),
        linked => linked,
    });
    _ = std::fs::remove_file(&tmp);
    placed?;
    if let Some(parent) = path.parent() {
        _ = Native.flush(parent);
    }
    Ok(())
}

/// The file system of the computer.
pub fn native() -> Fs {
    Arc::new(Native)
}

/// `path` as people write it: a canonical path of Windows without its verbatim prefix
/// (`\\?\C:\…` as `C:\…`, `\\?\UNC\server\…` as `\\server\…`), for messages and answers.
pub fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => rest.strip_prefix(r"UNC\").map_or_else(|| rest.to_string(), |unc| format!(r"\\{unc}")),
        None => text,
    }
}

/// The absolute path without `.` and `..`, with symbolic links and junctions resolved, also one whose target does not
/// exist.
pub fn resolved_path(path: &Path) -> PathBuf {
    follow(path, &mut 64)
}

/// [`resolved_path`], through at most `links` links without a target: links can name each other.
fn follow(path: &Path, links: &mut u32) -> PathBuf {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            Component::ParentDir => {
                // Windows takes `..` out of the text of a path, the others go up from where a link leads.
                if !cfg!(windows) {
                    out = follow(&out, links);
                }
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    let mut missing = Vec::new();
    let mut existing = out.as_path();
    while !existing.exists() {
        let (Some(name), Some(parent)) = (existing.file_name(), existing.parent()) else {
            break;
        };
        if let Some(target) = existing.read_link().ok().filter(|_| *links > 0) {
            *links -= 1;
            let mut next = parent.canonicalize().unwrap_or_else(|_| parent.to_path_buf()).join(target);
            next.extend(missing.iter().rev());
            return follow(&next, links);
        }
        missing.push(name.to_owned());
        existing = parent;
    }
    let mut resolved = existing.canonicalize().unwrap_or_else(|_| existing.to_path_buf());
    resolved.extend(missing.iter().rev());
    resolved
}

/// What [`FileSystem::stat`] knows of a file or folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stat {
    pub is_dir: bool,
    pub len: u64,
    pub modified: Option<SystemTime>,
    /// A link, as a listing gives it ([`FileSystem::stat`] follows links: never there).
    pub is_link: bool,
    /// Neither a file, a folder nor a link: a named pipe, a socket or a device, whose reading may
    /// never end.
    pub is_special: bool,
    /// On Unix the change time of the inode (`ctime`), which no program sets back.
    pub changed: Option<SystemTime>,
    /// On Unix the number of the inode.
    pub inode: Option<u64>,
}

/// One entry of a folder listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name in the folder, without the folder's path.
    pub name: String,
    pub path: PathBuf,
    pub stat: Stat,
}

/// The calls the stores make. Paths are absolute or relative to the process, as the
/// store was given them; an implementation for a sandbox maps them to its own root.
pub trait FileSystem: Send + Sync + fmt::Debug {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// Creates the file or replaces its content. The folder must exist.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Creates the file; fails with `AlreadyExists` if there is one.
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Moves a file or folder, replacing a file at `to`.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// Removes an empty folder.
    fn remove_dir(&self, path: &Path) -> io::Result<()>;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    /// The files and folders directly in `dir`, in no particular order, each as it is
    /// itself: a link is no folder and has its own size and times.
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>>;
    /// The file or folder at `path`; a link is followed to its target.
    fn stat(&self, path: &Path) -> io::Result<Stat>;
    /// Hands the content of a file, or the entries of a folder, to the disk, as far as the file system offers it.
    fn flush(&self, path: &Path) -> io::Result<()>;
    /// The path of an existing file or folder without `.` and `..`; the desktop makes it
    /// absolute and resolves links.
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;

    /// Where the link `path` leads, as the link names it (relative to its folder or
    /// absolute); none when `path` is no link.
    fn link_target(&self, _path: &Path) -> Option<PathBuf> {
        None
    }

    /// Tells file systems apart in the caches of a process: 0 for the disk, however many
    /// [`Native`] there are; every [`MemoryFs`] has its own.
    fn id(&self) -> u64 {
        0
    }

    /// Holds the lock of the operating system on the file `path` (made if missing) until
    /// the guard is dropped: the programs of a computer wait for each other. In memory
    /// there is no other program, so nothing is held.
    fn hold(&self, _path: &Path) -> io::Result<Box<dyn Send>> {
        Ok(Box::new(()))
    }

    /// Like [`FileSystem::hold`] without waiting: none when another holder has the lock now.
    fn try_hold(&self, path: &Path) -> io::Result<Option<Box<dyn Send>>> {
        self.hold(path).map(Some)
    }

    /// Whether another holder has the lock of the operating system on the file `path`
    /// ([`FileSystem::hold`]) now; false for a file that is missing. Asks without waiting
    /// and makes nothing; a file that cannot be opened counts as held. In memory there is
    /// no other program, so nothing is held.
    fn is_held(&self, _path: &Path) -> bool {
        false
    }

    /// A number no other program using this file system draws, for the line of a
    /// [`Lock`]. The default is the hash seed of the process: random on the desktop; in
    /// the browser std has no entropy and every page draws the same, so a file system
    /// shared between pages gives its own (`crypto.getRandomValues`).
    fn nonce(&self) -> u64 {
        std::collections::hash_map::RandomState::new().build_hasher().finish()
    }

    /// The time now, for what a store dates (the daily backup, the ID of a new folder).
    /// The default is the clock of the system; the browser has none in std (it panics
    /// there), so its file system tells the page's ([`mirror::MirrorFs::with_clock`]).
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    /// A mark of the changes made so far, for [`FileSystem::durable`]. A file system whose
    /// [`FileSystem::flush`] returns before the disk has the changes (the browser's mirror,
    /// whose worker confirms them later) counts its changes; one whose flush waits gives 0.
    fn barrier(&self) -> u64 {
        0
    }

    /// Whether the changes up to `mark` ([`FileSystem::barrier`]) and the flushes among them
    /// are on the disk: true at once where a flush waits for the disk. An error when they
    /// never will be (the worker of the mirror could not make a change).
    fn durable(&self, _mark: u64) -> io::Result<bool> {
        Ok(true)
    }

    fn is_file(&self, path: &Path) -> bool {
        self.stat(path).is_ok_and(|s| !s.is_dir)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.stat(path).is_ok_and(|s| s.is_dir)
    }

    fn exists(&self, path: &Path) -> bool {
        self.stat(path).is_ok()
    }

    /// Adds `bytes` to the end of the file, made if missing (the folder must exist). The
    /// default reads the file and writes it whole; the desktop appends.
    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut all = match self.read(path) {
            Ok(old) => old,
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        all.extend_from_slice(bytes);
        self.write(path, &all)
    }

    /// Copies a file; returns the number of bytes.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        let bytes = self.read(from)?;
        self.write(to, &bytes)?;
        Ok(bytes.len() as u64)
    }

    /// Writes `<path>.tmp`, then renames it over `path`: a reader sees the old or the
    /// new content, never a part.
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        write_new(self, &tmp, bytes)?;
        self.rename(&tmp, path)
    }

    /// Writes the file `path` a user keeps a project in: after a crash or a power cut it has its old or its new content.
    /// A link stays one. On the disk [`save_file`].
    fn save(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.flushed(&written_path(self, path), bytes)
    }

    /// [`FileSystem::write_atomic`], flushed before the rename, and the folder after it.
    fn flushed(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        write_new(self, &tmp, bytes)?;
        if let Err(e) = self.flush(&tmp).and_then(|()| self.rename(&tmp, path)) {
            let _ = self.remove_file(&tmp);
            return Err(e);
        }
        let _ = self.flush(parent_of(path));
        Ok(())
    }
}

/// Writes the file `path` made anew: what has its name (left by a crash, or a link another user
/// of the folder put there) is removed, never written through, also when it comes back meanwhile;
/// a folder there is an error.
pub fn write_new<F: FileSystem + ?Sized>(fs: &F, path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs.create_new(path, bytes) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            if fs.link_target(path).is_some() || !fs.is_dir(path) {
                remove_one(fs, path)?;
            }
            fs.create_new(path, bytes)
        }
        done => done,
    }
}

/// Removes the file, the link or the empty folder `path`; one that is gone already is no error.
fn remove_one<F: FileSystem + ?Sized>(fs: &F, path: &Path) -> io::Result<()> {
    // A link to a folder is removed as a folder on Windows (a junction).
    match fs.remove_file(path).or_else(|e| fs.remove_dir(path).map_err(|_| e)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Removes the folder `dir` with everything in it.
pub fn remove_tree(fs: &dyn FileSystem, dir: &Path) -> io::Result<()> {
    for entry in fs.list(dir)? {
        if entry.stat.is_dir {
            remove_tree(fs, &entry.path)?;
        } else {
            fs.remove_file(&entry.path)?;
        }
    }
    fs.remove_dir(dir)
}

/// Gives what another user of the folder put at `path` another name beside it, with what it holds.
pub fn move_aside<F: FileSystem + ?Sized>(fs: &F, path: &Path) -> io::Result<()> {
    let mut to = path.as_os_str().to_owned();
    to.push(format!("-{:016x}", fs.nonce()));
    fs.rename(path, Path::new(&to))
}

/// Removes `path` when it is a link: the link itself, never what it leads to. Whether it was one;
/// an error when it is one still.
pub fn remove_link(fs: &dyn FileSystem, path: &Path) -> io::Result<bool> {
    if fs.link_target(path).is_none() {
        return Ok(false);
    }
    remove_one(fs, path)?;
    Ok(true)
}

/// Makes the folder `path` with those above it, in a folder other users may write to: a link at
/// its name is removed first, so that nothing is written where another user leads it, and a file
/// makes way ([`move_aside`]); an error when a link is there still.
pub fn create_own_dir(fs: &dyn FileSystem, path: &Path) -> io::Result<()> {
    remove_link(fs, path)?;
    if fs.is_file(path) {
        move_aside(fs, path)?;
    }
    fs.create_dir_all(path)?;
    match fs.link_target(path) {
        Some(_) => Err(io::Error::new(ErrorKind::InvalidData, format!("{}: a link", path.display()))),
        None => Ok(()),
    }
}

/// The content of the file `path` in a folder other users may write to: an error for a link, a
/// folder, a named pipe or device and a file longer than `max` bytes, none of which is read.
pub fn read_short(fs: &dyn FileSystem, path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let stat = fs.stat(path)?;
    if stat.is_dir || stat.is_special || stat.len > max || fs.link_target(path).is_some() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{}: no file of this program", path.display())));
    }
    fs.read(path)
}

/// Writes `path` beside its place (`<path>.tmp`), flushes it, renames it into place and flushes its folder, made if
/// missing: after a power cut the file has its old or its new content. A folder that cannot be flushed costs only the
/// durability of the name.
pub fn write_durable(fs: &dyn FileSystem, path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs.create_dir_all(parent)?;
    }
    fs.flushed(path, bytes)
}

/// The folder of `path`; that of a bare file name is the current one.
pub fn parent_of(path: &Path) -> &Path {
    path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// Flushes `folders` and those above them in `dir`, which may be new too. A failure costs only the durability of the
/// names in them against a power cut.
pub fn flush_folders(fs: &dyn FileSystem, dir: &Path, folders: impl IntoIterator<Item = PathBuf>) {
    let mut all = BTreeSet::new();
    for folder in folders {
        all.extend(folder.ancestors().take_while(|above| above.starts_with(dir)).map(Path::to_path_buf));
        all.insert(folder);
    }
    for folder in all {
        let _ = fs.flush(&folder);
    }
}

/// Flushes the folders above the new folder `dir`, which may be new too.
pub fn flush_above(fs: &dyn FileSystem, dir: &Path) {
    for above in dir.ancestors().skip(1) {
        let _ = fs.flush(if above.as_os_str().is_empty() { Path::new(".") } else { above });
    }
}

/// An error of a file another program holds for a moment (a virus scanner, a sync client). Windows: a sharing or
/// lock violation.
pub fn held(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ResourceBusy) || (cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)))
}

/// Writes the file `path` of the user on the disk ([`FileSystem::save`]). The new content is written beside it under a
/// name of its own, flushed and renamed into place, so that a crash or a full disk leaves the old content. The target of
/// a link is written; a write-protected file is refused; the folder must exist.
///
/// The file keeps its permissions, owner and group. Where they cannot be given to a new file (a file of another user),
/// or the rename is refused (a folder that lets nobody else remove the file, a single file mounted), the file is written
/// in place ([`write_in_place`]), while a copy of the new content lies beside it ([`unsaved_copies`]) until the file is
/// on the disk. In a folder that lets this user make no file at all, it is written in place without a copy. An access
/// list set on the file itself is not kept by a rename.
pub fn save_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    save_with(path, bytes, give_owner, rename_now, |_, _| Ok(()))
}

/// [`save_file`] that asks `ready` with the file it writes, links followed, each time the new content is on the disk and is
/// to take its place: before every try of the rename, and before the file is written in place. Then the file is open and
/// locked, and `ready` gets it: on Windows nobody else reads it. After an error of `ready` the file is as it was.
pub fn save_file_if(path: &Path, bytes: &[u8], ready: impl FnMut(&Path, Option<&mut std::fs::File>) -> io::Result<()>) -> io::Result<()> {
    save_with(path, bytes, give_owner, rename_now, ready)
}

/// What the name of the temporary file of [`save_file`] begins with, before 16 digits and `.tmp`.
const SAVING: &str = ".oec-save-";
/// The age from which a temporary file was left by a program that was stopped.
const LEFT: Duration = Duration::from_secs(7 * 24 * 3600);

/// Removes the temporary files of saves in the folder `dir` that programs of this user left when they were stopped, a
/// week ago or more.
fn remove_left(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let digits = name.to_str().and_then(|name| name.strip_prefix(SAVING)?.strip_suffix(".tmp"));
        if digits.is_none_or(|digits| digits.len() != 16 || !digits.bytes().all(|b| b.is_ascii_hexdigit())) {
            continue;
        }
        // The entry itself: a link is none of ours.
        let old = |meta: &std::fs::Metadata| meta.modified().is_ok_and(|time| time.elapsed().is_ok_and(|age| age > LEFT));
        if entry.metadata().is_ok_and(|meta| meta.is_file() && old(&meta) && is_own(&meta)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether the file `meta` belongs to the user of this program; elsewhere than on Unix the name tells.
#[cfg(unix)]
fn is_own(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // The user a file this program makes belongs to.
    static USER: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    let user = USER.get_or_init(|| {
        let probe = std::env::temp_dir().join(format!("{SAVING}{:016x}.tmp", Native.nonce()));
        let uid = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).and_then(|file| file.metadata()).map(|meta| meta.uid()).ok();
        let _ = std::fs::remove_file(&probe);
        uid
    });
    *user == Some(meta.uid())
}

#[cfg(not(unix))]
fn is_own(_: &std::fs::Metadata) -> bool {
    true
}

fn save_with(path: &Path, bytes: &[u8], own: impl FnOnce(&std::fs::File, &std::fs::Metadata) -> io::Result<()>, mut rename: impl FnMut(&Path, &Path) -> io::Result<Moved>, mut ready: impl FnMut(&Path, Option<&mut std::fs::File>) -> io::Result<()>) -> io::Result<()> {
    let path = &written_path(&Native, path);
    let old = std::fs::metadata(path).ok();
    if old.as_ref().is_some_and(|old| !old.is_file()) {
        // A device or a pipe takes no rename.
        return ready(path, None).and_then(|()| std::fs::write(path, bytes));
    }
    if old.is_some() {
        std::fs::OpenOptions::new().write(true).open(path)?;
    }
    let tmp = path.with_file_name(format!("{SAVING}{:016x}.tmp", Native.nonce()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // Nobody else reads the content of a private file meanwhile.
    #[cfg(unix)]
    if old.is_some() {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    // Closed before it is renamed.
    let kept = match options.open(&tmp) {
        Ok(mut file) => io::Write::write_all(&mut file, bytes).map(|()| old.as_ref().map_or(Ok(()), |old| own(&file, old))),
        Err(e) if old.is_some() && matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) => return write_in_place(path, bytes, |file| ready(path, Some(file))),
        Err(e) => return Err(e),
    };
    let kept = match kept.and_then(|kept| Native.flush(&tmp).map(|()| kept)) {
        Ok(kept) => kept,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    let mut tries = 0;
    let moved = loop {
        // Another program may have written the file since the last try.
        if let Err(e) = ready(path, None) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = kept {
            break Err(e);
        }
        match rename(&tmp, path) {
            Ok(Moved::Yes) => break Ok(()),
            Ok(Moved::Held(_)) if tries < HELD_TRIES => {
                tries += 1;
                std::thread::sleep(HELD_PAUSE);
            }
            Ok(Moved::Held(e)) | Err(e) => break Err(e),
        }
    };
    if let Err(e) = moved {
        let Some(old) = old else {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        };
        let copy = keep_copy(&tmp, path, &old);
        // Its name too: a power cut while the file is written in part must not take the copy.
        let _ = Native.flush(parent_of(path));
        let mut refused = false;
        let written = write_in_place(path, bytes, |file| ready(path, Some(file)).inspect_err(|_| refused = true));
        if refused || written.is_ok() {
            let _ = std::fs::remove_file(&copy);
        }
        written.map_err(|e| if refused { e } else { io::Error::other(tr_fmt!("{}; the new content is kept in {}", io_error(&e), copy.display())) })?;
    }
    let _ = Native.flush(parent_of(path));
    remove_left(parent_of(path));
    Ok(())
}

/// What the name of a copy of unsaved content adds to that of its file, before a number.
const UNSAVED: &str = ".unsaved-copy-";

/// What the name of a copy of content that was overwritten adds to that of its file, before a number.
const REPLACED: &str = ".replaced-";

/// The copies of content that did not reach the file `path`, because writing it in place was stopped ([`save_file`]).
pub fn unsaved_copies(path: &Path) -> Vec<PathBuf> {
    copies_named(path, UNSAVED)
}

/// The copies of what other programs had written to the file `path` before it was overwritten ([`keep_replaced`]).
pub fn replaced_copies(path: &Path) -> Vec<PathBuf> {
    copies_named(path, REPLACED)
}

/// Keeps the content `bytes` of the file `path`, which is to be overwritten, beside it as `<file>.replaced-<n>`, flushed and
/// for those who may read the file.
pub fn keep_replaced(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let path = &written_path(&Native, path);
    let old = std::fs::metadata(path)?;
    for n in 1..1000 {
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(format!("{REPLACED}{n}"));
        let copy = path.with_file_name(name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let written = match options.open(&copy) {
            Ok(mut file) => io::Write::write_all(&mut file, bytes),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Err(e) = written.and_then(|()| Native.flush(&copy)) {
            let _ = std::fs::remove_file(&copy);
            return Err(e);
        }
        share_with_group(&copy, &old);
        let _ = Native.flush(parent_of(path));
        return Ok(copy);
    }
    Err(ErrorKind::AlreadyExists.into())
}

fn copies_named(path: &Path, kind: &str) -> Vec<PathBuf> {
    let path = &written_path(&Native, path);
    let Some(name) = path.file_name().map(|name| format!("{}{kind}", name.to_string_lossy())) else { return Vec::new() };
    let mut copies: Vec<PathBuf> = std::fs::read_dir(parent_of(path)).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&name)).map(|e| e.path()).collect();
    copies.sort();
    copies
}

/// Gives the new content `tmp` of `path` a name people find, `<file>.unsaved-copy-<n>`, and lets the group of the file
/// `old` read it where the system allows. Where that name cannot be made (a long one), `oec-unsaved-<16 digits>`, which no
/// clean-up takes.
fn keep_copy(tmp: &Path, path: &Path, old: &std::fs::Metadata) -> PathBuf {
    share_with_group(tmp, old);
    for n in 1..1000 {
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(format!("{UNSAVED}{n}"));
        let copy = path.with_file_name(name);
        // The empty file takes the name: another program that keeps a copy now gets the next one.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(_) if std::fs::rename(tmp, &copy).is_ok() => return copy,
            Ok(_) => {
                let _ = std::fs::remove_file(&copy);
                break;
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(_) => break,
        }
    }
    let copy = path.with_file_name(format!("oec-unsaved-{:016x}", Native.nonce()));
    if std::fs::rename(tmp, &copy).is_ok() { copy } else { tmp.to_path_buf() }
}

/// Gives the file `tmp` the group of `old` and that group its rights; others get none.
#[cfg(unix)]
fn share_with_group(tmp: &Path, old: &std::fs::Metadata) {
    use std::os::unix::fs::{chown, MetadataExt, PermissionsExt};
    let same = || std::fs::metadata(tmp).is_ok_and(|now| now.gid() == old.gid());
    if same() || chown(tmp, None, Some(old.gid())).is_ok() {
        let _ = std::fs::set_permissions(tmp, std::fs::Permissions::from_mode(0o600 | old.mode() & 0o070));
    }
}

#[cfg(not(unix))]
fn share_with_group(_: &Path, _: &std::fs::Metadata) {}

/// How often the lock of a file is asked for, 50 ms apart: 2 s, as the window of the editor waits for a save.
const LOCK_TRIES: u32 = 40;

/// Writes over the existing file `path` and flushes it. It is cut to its new length last: a full disk refuses less.
/// One writer at a time: the lock of the operating system is held meanwhile, and as a share may ignore it the file is
/// read back. An error when it is not what was written. `ready` is asked once the lock is held; after an error of it
/// nothing is written.
fn write_in_place(path: &Path, bytes: &[u8], ready: impl FnOnce(&mut std::fs::File) -> io::Result<()>) -> io::Result<()> {
    use io::{Read, Seek, Write};
    let mut file = std::fs::OpenOptions::new().read(true).write(true).open(path).or_else(|_| std::fs::OpenOptions::new().write(true).open(path))?;
    // Another save takes a moment; who holds the file longer has it open.
    for tries in 0.. {
        match file.try_lock() {
            Err(std::fs::TryLockError::WouldBlock) if tries < LOCK_TRIES => std::thread::sleep(Duration::from_millis(50)),
            Err(std::fs::TryLockError::WouldBlock) => return Err(ErrorKind::ResourceBusy.into()),
            // Held, or a file system without locks.
            _ => break,
        }
    }
    ready(&mut file)?;
    file.rewind()?;
    file.write_all(bytes)?;
    file.set_len(bytes.len() as u64)?;
    Native.flush(path)?;
    let mut now = Vec::new();
    // A file this user may write but not read cannot be compared.
    if file.rewind().and_then(|()| file.read_to_end(&mut now)).is_ok() && now != bytes {
        return Err(io::Error::other(tr("another program wrote the file at the same time")));
    }
    Ok(())
}

/// Gives the new file `file` the owner, group and permissions of `old`; an error when the system refuses one.
#[cfg(unix)]
fn give_owner(file: &std::fs::File, old: &std::fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::{fchown, MetadataExt};
    let new = file.metadata()?;
    if (new.uid(), new.gid()) != (old.uid(), old.gid()) {
        fchown(file, Some(old.uid()).filter(|uid| *uid != new.uid()), Some(old.gid()).filter(|gid| *gid != new.gid()))?;
    }
    // After the owner: a change of it takes permissions away.
    if file.metadata()?.permissions() != old.permissions() {
        file.set_permissions(old.permissions())?;
    }
    Ok(())
}

/// Elsewhere a file has no permissions but the write protection, and one with it is not written.
#[cfg(not(unix))]
fn give_owner(_: &std::fs::File, _: &std::fs::Metadata) -> io::Result<()> {
    Ok(())
}

/// What came of a try to rename a file just written.
enum Moved {
    Yes,
    /// Another program holds one of the files, for a moment perhaps.
    Held(io::Error),
}

/// How often such a rename is tried again, and the pause before.
const HELD_TRIES: u32 = 10;
const HELD_PAUSE: Duration = Duration::from_millis(50);

/// Renames a file just written: on Windows a virus scanner that reads it, or the file it replaces, refuses that for a moment.
fn rename_now(from: &Path, to: &Path) -> io::Result<Moved> {
    match std::fs::rename(from, to) {
        Err(e) if cfg!(windows) && held(&e) => Ok(Moved::Held(e)),
        done => done.map(|()| Moved::Yes),
    }
}

/// The file a write of `path` changes: the target of a link, followed through links, so
/// that a save keeps a link a link (a write by a temporary file and a rename would replace
/// the link).
pub fn written_path<F: FileSystem + ?Sized>(fs: &F, path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        let Some(target) = fs.link_target(&at) else { break };
        at = match at.parent() {
            Some(dir) if target.is_relative() => dir.join(target),
            _ => target,
        };
    }
    at
}

/// Whether the link `path` leads to a file or folder that is not in the folder `dir`, which may lie
/// behind a link itself. A link to nothing does not.
pub fn leads_out(fs: &dyn FileSystem, dir: &Path, path: &Path) -> bool {
    // The folder of a file given by its name alone.
    let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
    // The disk resolves every link of the path; in memory only `written_path` follows links.
    match fs.canonicalize(path).and_then(|at| fs.canonicalize(&written_path(fs, &at))) {
        Ok(target) => !fs.canonicalize(dir).is_ok_and(|root| target.starts_with(root)),
        // A target that is there but whose path the system cannot resolve (some drives of Windows).
        Err(_) => fs.exists(path),
    }
}

/// Holds the lock file `path` until dropped: [`Lock::take`] fails with `AlreadyExists`
/// while another holder has it. A lock left by a program that was killed stays until
/// it is removed.
#[derive(Debug)]
pub struct Lock {
    fs: Fs,
    path: PathBuf,
    content: String,
}

static LOCKS: AtomicU64 = AtomicU64::new(0);

impl Lock {
    /// Creates the lock file with `holder` (who holds it, for the message of the next one)
    /// and a line of its own: dropping the lock never removes another holder's file.
    pub fn take(fs: &Fs, path: &Path, holder: &str) -> io::Result<Lock> {
        // Drawn from the file system (the browser has no process id), counted within the process.
        let nonce = fs.nonce();
        let content = format!("{holder}\n{nonce:016x}-{}", LOCKS.fetch_add(1, Ordering::Relaxed));
        fs.create_new(path, content.as_bytes())?;
        Ok(Lock { fs: fs.clone(), path: path.to_path_buf(), content })
    }

    /// Whether the lock file is still this one's: another program may have taken it for one left behind.
    /// An error: it cannot be read now.
    pub fn held(&self) -> io::Result<bool> {
        match self.fs.read(&self.path) {
            Ok(b) => Ok(b == self.content.as_bytes()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Who holds the lock file `path`, if it exists.
    pub fn holder(fs: &dyn FileSystem, path: &Path) -> Option<String> {
        fs.read(path).ok().map(|b| String::from_utf8_lossy(&b).lines().next().unwrap_or_default().to_string())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if self.held().is_ok_and(|held| held) {
            let _ = self.fs.remove_file(&self.path);
        }
    }
}

/// The desktop's file system (`std::fs`). In the browser every call fails with
/// `Unsupported`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Native;

fn stat_of(meta: &std::fs::Metadata) -> Stat {
    let (changed, inode) = inode_of(meta);
    let kind = meta.file_type();
    let is_special = !kind.is_file() && !kind.is_dir() && !kind.is_symlink();
    Stat { is_dir: meta.is_dir(), len: meta.len(), modified: meta.modified().ok(), is_link: kind.is_symlink(), is_special, changed, inode }
}

/// The change time and number of the inode.
#[cfg(unix)]
fn inode_of(meta: &std::fs::Metadata) -> (Option<SystemTime>, Option<u64>) {
    use std::os::unix::fs::MetadataExt;
    let changed = u64::try_from(meta.ctime()).ok().map(|secs| UNIX_EPOCH + Duration::new(secs, u32::try_from(meta.ctime_nsec()).unwrap_or(0)));
    (changed, Some(meta.ino()))
}

/// Windows lists neither.
#[cfg(not(unix))]
fn inode_of(_: &std::fs::Metadata) -> (Option<SystemTime>, Option<u64>) {
    (None, None)
}

impl FileSystem for Native {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        // The file is closed before it is removed.
        let written = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?.write_all(bytes);
        if written.is_err() {
            let _ = std::fs::remove_file(path);
        }
        written
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn save(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        save_file(path, bytes)
    }

    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).create(true).open(path)?.write_all(bytes)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir(path)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    /// Names that are not valid UTF-8 are left out. The entries are taken as the listing
    /// has them: a link is no folder (a listing never goes into one), and an entry whose
    /// metadata fails is kept without length and time.
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else { continue };
            let kind = entry.file_type();
            let (is_dir, is_link) = (kind.as_ref().is_ok_and(|t| t.is_dir()), kind.is_ok_and(|t| t.is_symlink()));
            let stat = entry.metadata().map_or(Stat { is_dir, is_link, ..Stat::default() }, |m| Stat { is_dir, is_link, ..stat_of(&m) });
            out.push(Entry { name, path: entry.path(), stat });
        }
        Ok(out)
    }

    fn stat(&self, path: &Path) -> io::Result<Stat> {
        std::fs::metadata(path).map(|m| stat_of(&m))
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        std::fs::copy(from, to)
    }

    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        std::fs::read_link(path).ok()
    }

    fn hold(&self, path: &Path) -> io::Result<Box<dyn Send>> {
        let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        file.lock()?;
        Ok(Box::new(file))
    }

    fn try_hold(&self, path: &Path) -> io::Result<Option<Box<dyn Send>>> {
        let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Box::new(file))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }

    /// Asks with a shared lock: two programs that ask at once do not take each other for the holder.
    fn is_held(&self, path: &Path) -> bool {
        match std::fs::File::open(path) {
            Ok(file) => file.try_lock_shared().is_err(),
            Err(e) => e.kind() != ErrorKind::NotFound,
        }
    }

    /// A folder as far as the system can: Windows opens none as a file (its renames are
    /// flushed with the files), and some file systems refuse it ([`flush_unsupported`]).
    fn flush(&self, path: &Path) -> io::Result<()> {
        if std::fs::metadata(path)?.is_dir() {
            return match std::fs::File::open(path).map(|dir| dir.sync_all()) {
                Ok(Err(e)) if !flush_unsupported(&e) => Err(e),
                _ => Ok(()),
            };
        }
        // Windows flushes only a file opened for writing.
        let file = std::fs::OpenOptions::new().write(true).open(path)?;
        match file.sync_all() {
            Err(e) if flush_unsupported(&e) => offered(plain_fsync(&file)),
            done => done,
        }
    }
}

/// A flush the file system does not offer (`EINVAL`, `ENOTSUP`, `ENOTTY`): network shares,
/// FAT mounts, folders on some systems.
pub fn flush_unsupported(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::InvalidInput) || (cfg!(unix) && e.raw_os_error() == Some(25))
}

/// The outcome `done` of a flush: written is all there is where the file system offers none. A disk that fails or is full
/// is an error.
fn offered(done: io::Result<()>) -> io::Result<()> {
    done.or_else(|e| if flush_unsupported(&e) { Ok(()) } else { Err(e) })
}

/// Apple's `sync_all` is `F_FULLFSYNC`, which shares and external disks may refuse; the
/// plain `fsync` is what they offer (as SQLite does).
#[cfg(target_vendor = "apple")]
fn plain_fsync(file: &std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: the descriptor belongs to `file`, open for the call.
    match unsafe { libc::fsync(file.as_raw_fd()) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(not(target_vendor = "apple"))]
fn plain_fsync(_: &std::fs::File) -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

#[derive(Clone, Debug)]
enum Node {
    Dir,
    /// `modified`: none for a file whose time is not known ([`MemoryFs::set_modified`]).
    File { bytes: Arc<Vec<u8>>, modified: Option<SystemTime> },
    /// A link to another path, made at `modified`.
    Link { target: PathBuf, modified: SystemTime },
}

/// Files in memory. Folders exist explicitly, as on a disk: a write into a missing
/// folder fails. The clock counts up from the epoch by one microsecond per write (the
/// clock of the browser is not read); a change time is the clock, or on a coarse file
/// system ([`MemoryFs::coarse`]) the clock in whole steps of 2 seconds, as on FAT.
#[derive(Debug)]
pub struct MemoryFs {
    id: u64,
    nodes: Mutex<(BTreeMap<PathBuf, Node>, u64)>,
    /// The step of the change times in microseconds.
    step: u64,
    reads: AtomicU64,
    writes: AtomicU64,
    /// The changes and flushes in their order, when they are kept ([`MemoryFs::logged`]).
    log: Option<Mutex<Vec<Call>>>,
}

/// A change or flush of a [`MemoryFs`] that keeps them ([`MemoryFs::logged`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// A new file.
    Create(PathBuf),
    Write(PathBuf),
    Flush(PathBuf),
    Rename(PathBuf, PathBuf),
    Remove(PathBuf),
}

/// What a power cut after `calls` may take back: the files whose content was not flushed since it was written, and the
/// folders not flushed since a name in them was given or removed. For the tests of the order of a save: no
/// test can cut the power.
pub fn unflushed(calls: &[Call]) -> BTreeSet<PathBuf> {
    let mut open = BTreeSet::new();
    for call in calls {
        let folder = |path: &Path| path.parent().map(Path::to_path_buf);
        match call {
            Call::Create(path) => {
                open.insert(path.clone());
                open.extend(folder(path));
            }
            Call::Write(path) => _ = open.insert(path.clone()),
            Call::Flush(path) => _ = open.remove(path),
            Call::Rename(from, to) => {
                if open.remove(from) {
                    open.insert(to.clone());
                } else {
                    open.remove(to);
                }
                open.extend(folder(to));
                open.extend(folder(from));
            }
            Call::Remove(path) => {
                open.remove(path);
                open.extend(folder(path));
            }
        }
    }
    open
}

static MEMORY_IDS: AtomicU64 = AtomicU64::new(1);

impl Default for MemoryFs {
    fn default() -> MemoryFs {
        MemoryFs { id: MEMORY_IDS.fetch_add(1, Ordering::Relaxed), nodes: Mutex::default(), step: 1, reads: AtomicU64::new(0), writes: AtomicU64::new(0), log: None }
    }
}

/// Links followed before a path counts as missing (a loop of links).
const MAX_LINKS: usize = 8;

fn not_found(path: &Path) -> io::Error {
    io::Error::new(ErrorKind::NotFound, format!("{}: not found", path.display()))
}

/// A root (`/`, `C:\`) or the empty path counts as an existing folder.
fn is_root(path: &Path) -> bool {
    path.as_os_str().is_empty() || path.parent().is_none()
}

impl MemoryFs {
    pub fn new() -> MemoryFs {
        MemoryFs::default()
    }

    /// A shared memory file system, for stores that take an [`Fs`].
    pub fn shared() -> Arc<MemoryFs> {
        Arc::new(MemoryFs::new())
    }

    fn with<T>(&self, f: impl FnOnce(&mut BTreeMap<PathBuf, Node>, &mut u64) -> io::Result<T>) -> io::Result<T> {
        let mut guard = self.nodes.lock().unwrap_or_else(|e| e.into_inner());
        let (nodes, clock) = &mut *guard;
        f(nodes, clock)
    }

    /// A file system whose change times have steps of 2 seconds (FAT, some shares).
    pub fn coarse() -> MemoryFs {
        MemoryFs { step: 2_000_000, ..MemoryFs::default() }
    }

    /// A file system that keeps its changes and flushes ([`MemoryFs::calls`]).
    pub fn logged() -> MemoryFs {
        MemoryFs { log: Some(Mutex::default()), ..MemoryFs::default() }
    }

    /// The changes and flushes since the last call of this, of a [`MemoryFs::logged`].
    pub fn calls(&self) -> Vec<Call> {
        self.log.as_ref().map(|log| std::mem::take(&mut *log.lock().unwrap_or_else(|e| e.into_inner()))).unwrap_or_default()
    }

    /// The call that writes `path`, as it is before.
    fn written(&self, path: &Path) -> Call {
        if self.exists(path) { Call::Write(path.to_path_buf()) } else { Call::Create(path.to_path_buf()) }
    }

    /// Keeps `call` when `done` succeeded.
    fn noted<T>(&self, done: io::Result<T>, call: impl FnOnce() -> Call) -> io::Result<T> {
        if let (Ok(_), Some(log)) = (&done, &self.log) {
            log.lock().unwrap_or_else(|e| e.into_inner()).push(call());
        }
        done
    }

    /// Moves the clock on by `time`, as if that time passed.
    pub fn advance(&self, time: Duration) {
        let _ = self.with(|_, clock| {
            *clock += u64::try_from(time.as_micros()).unwrap_or(u64::MAX);
            Ok(())
        });
    }

    /// Makes `path` a link to `target` (which need not exist).
    pub fn link(&self, path: &Path, target: &Path) -> io::Result<()> {
        let step = self.step;
        self.with(|nodes, clock| {
            parent_exists(nodes, path)?;
            if nodes.contains_key(path) {
                return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: exists", path.display())));
            }
            *clock += 1;
            nodes.insert(path.to_path_buf(), Node::Link { target: target.to_path_buf(), modified: time_of(*clock, step) });
            Ok(())
        })
    }

    /// Dates the file `path` (through links) `time` instead of the clock's time of its last
    /// write, as a disk read back gives it (the browser's mirror); none: a file whose time is
    /// not known. Not a write: the clock and [`MemoryFs::writes`] stay.
    pub fn set_modified(&self, path: &Path, time: Option<SystemTime>) -> io::Result<()> {
        self.with(|nodes, _| {
            let at = resolve(nodes, path).ok_or_else(|| not_found(path))?;
            match nodes.get_mut(&at) {
                Some(Node::File { modified, .. }) => {
                    *modified = time;
                    Ok(())
                }
                Some(_) => Err(io::Error::new(ErrorKind::IsADirectory, format!("{}: is a folder", path.display()))),
                None => Err(not_found(path)),
            }
        })
    }

    /// The number of files read so far (reads that failed left out).
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }

    /// The number of files and links written so far (also those removed again).
    pub fn writes(&self) -> u64 {
        self.writes.load(Ordering::Relaxed)
    }

    /// The paths of all files, sorted.
    pub fn files(&self) -> Vec<PathBuf> {
        self.with(|nodes, _| Ok(nodes.iter().filter(|(_, n)| matches!(n, Node::File { .. })).map(|(p, _)| p.clone()).collect())).unwrap_or_default()
    }
}

/// The change time of a write at `clock` microseconds, in steps of `step`.
fn time_of(clock: u64, step: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_micros(clock / step * step)
}

/// The path `path` leads to through links (`path` itself when it is none); none for a
/// loop.
fn resolve(nodes: &BTreeMap<PathBuf, Node>, path: &Path) -> Option<PathBuf> {
    let mut at = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        match nodes.get(&at) {
            Some(Node::Link { target, .. }) => at = target.clone(),
            _ => return Some(at),
        }
    }
    None
}

/// The nodes inside `dir`, at any depth: they follow it in the order of paths, which compares
/// component by component, so a range finds them without going through the others.
fn under<'a>(nodes: &'a BTreeMap<PathBuf, Node>, dir: &'a Path) -> impl Iterator<Item = (&'a PathBuf, &'a Node)> {
    nodes.range::<Path, _>((Bound::Excluded(dir), Bound::Unbounded)).take_while(move |(p, _)| p.starts_with(dir))
}

fn dir_exists(nodes: &BTreeMap<PathBuf, Node>, dir: &Path) -> bool {
    is_root(dir) && !nodes.contains_key(dir) || matches!(nodes.get(dir), Some(Node::Dir))
}

fn parent_exists(nodes: &BTreeMap<PathBuf, Node>, path: &Path) -> io::Result<()> {
    match path.parent() {
        None => Ok(()),
        Some(dir) if dir.as_os_str().is_empty() || dir_exists(nodes, dir) => Ok(()),
        Some(dir) => Err(not_found(dir)),
    }
}

/// Writes the file `path`, or the target of the link `path` is.
fn put(nodes: &mut BTreeMap<PathBuf, Node>, clock: &mut u64, step: u64, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let path = &resolve(nodes, path).ok_or_else(|| not_found(path))?;
    parent_exists(nodes, path)?;
    if matches!(nodes.get(path), Some(Node::Dir)) {
        return Err(io::Error::new(ErrorKind::IsADirectory, format!("{}: is a folder", path.display())));
    }
    *clock += 1;
    nodes.insert(path.to_path_buf(), Node::File { bytes: Arc::new(bytes.to_vec()), modified: Some(time_of(*clock, step)) });
    Ok(())
}

/// The node as it is itself: a link as a link.
fn stat_node(node: &Node) -> Stat {
    match node {
        Node::Dir => Stat { is_dir: true, ..Stat::default() },
        Node::File { bytes, modified } => Stat { len: bytes.len() as u64, modified: *modified, ..Stat::default() },
        Node::Link { target, modified } => Stat { len: target.as_os_str().len() as u64, modified: Some(*modified), is_link: true, ..Stat::default() },
    }
}

impl FileSystem for MemoryFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.with(|nodes, _| match resolve(nodes, path).and_then(|at| nodes.get(&at)) {
            Some(Node::File { bytes, .. }) => {
                self.reads.fetch_add(1, Ordering::Relaxed);
                Ok(bytes.to_vec())
            }
            Some(Node::Dir) => Err(io::Error::new(ErrorKind::IsADirectory, format!("{}: is a folder", path.display()))),
            _ => Err(not_found(path)),
        })
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        let call = self.written(path);
        self.noted(self.with(|nodes, clock| put(nodes, clock, self.step, path, bytes)), || call)
    }

    /// Extends the file in place: the file is not read and written whole for each piece.
    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        let call = self.written(path);
        let done = self.with(|nodes, clock| {
            let at = resolve(nodes, path).ok_or_else(|| not_found(path))?;
            match nodes.get_mut(&at) {
                Some(Node::File { bytes: old, modified }) => {
                    *clock += 1;
                    Arc::make_mut(old).extend_from_slice(bytes);
                    *modified = Some(time_of(*clock, self.step));
                    Ok(())
                }
                _ => put(nodes, clock, self.step, path, bytes),
            }
        });
        self.noted(done, || call)
    }

    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let done = self.with(|nodes, clock| {
            if nodes.contains_key(path) {
                return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: exists", path.display())));
            }
            self.writes.fetch_add(1, Ordering::Relaxed);
            put(nodes, clock, self.step, path, bytes)
        });
        self.noted(done, || Call::Create(path.to_path_buf()))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let done = self.with(|nodes, _| {
            let node = nodes.get(from).cloned().ok_or_else(|| not_found(from))?;
            parent_exists(nodes, to)?;
            match (&node, nodes.get(to)) {
                (_, Some(Node::Dir)) if from != to => return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: is a folder", to.display()))),
                (Node::Dir, Some(Node::File { .. })) => return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: exists", to.display()))),
                _ => {}
            }
            if from == to {
                return Ok(());
            }
            if to.starts_with(from) {
                return Err(io::Error::new(ErrorKind::InvalidInput, format!("{}: is inside {}", to.display(), from.display())));
            }
            let moved: Vec<PathBuf> = nodes.get_key_value(from).into_iter().chain(under(nodes, from)).map(|(p, _)| p.clone()).collect();
            for old in moved {
                let node = nodes.remove(&old).expect("listed");
                let rest = old.strip_prefix(from).expect("under from");
                let new = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
                nodes.insert(new, node);
            }
            Ok(())
        });
        self.noted(done, || Call::Rename(from.to_path_buf(), to.to_path_buf()))
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        let done = self.with(|nodes, _| match nodes.get(path) {
            Some(Node::File { .. } | Node::Link { .. }) => {
                nodes.remove(path);
                Ok(())
            }
            Some(Node::Dir) => Err(io::Error::new(ErrorKind::IsADirectory, format!("{}: is a folder", path.display()))),
            None => Err(not_found(path)),
        });
        self.noted(done, || Call::Remove(path.to_path_buf()))
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.with(|nodes, _| {
            if !matches!(nodes.get(path), Some(Node::Dir)) {
                return Err(not_found(path));
            }
            if under(nodes, path).next().is_some() {
                return Err(io::Error::other(format!("{}: folder not empty", path.display())));
            }
            nodes.remove(path);
            Ok(())
        })
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.with(|nodes, _| {
            let mut dirs: Vec<&Path> = path.ancestors().filter(|p| !is_root(p)).collect();
            dirs.reverse();
            for dir in dirs {
                match nodes.get(dir) {
                    Some(Node::Dir) => {}
                    Some(Node::File { .. } | Node::Link { .. }) => return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: is a file", dir.display()))),
                    None => {
                        nodes.insert(dir.to_path_buf(), Node::Dir);
                    }
                }
            }
            Ok(())
        })
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.with(|nodes, _| {
            if !dir_exists(nodes, dir) {
                return Err(not_found(dir));
            }
            Ok(under(nodes, dir)
                .filter(|(p, _)| p.parent() == Some(dir))
                .map(|(p, n)| Entry { name: p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(), path: p.clone(), stat: stat_node(n) })
                .collect())
        })
    }

    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.with(|nodes, _| match resolve(nodes, path).and_then(|at| nodes.get(&at)) {
            Some(node) => Ok(stat_node(node)),
            None if is_root(path) => Ok(Stat { is_dir: true, ..Stat::default() }),
            None => Err(not_found(path)),
        })
    }

    fn flush(&self, path: &Path) -> io::Result<()> {
        self.noted(self.stat(path).map(|_| ()), || Call::Flush(path.to_path_buf()))
    }

    /// Without `.` and `..`, taken away from the path as given: there is no current
    /// folder (a rooted path stays without a drive on Windows).
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let mut out = PathBuf::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                part => out.push(part.as_os_str()),
            }
        }
        self.stat(&out)?;
        Ok(out)
    }

    fn id(&self) -> u64 {
        self.id
    }

    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        self.with(|nodes, _| match nodes.get(path) {
            Some(Node::Link { target, .. }) => Ok(Some(target.clone())),
            _ => Ok(None),
        })
        .ok()
        .flatten()
    }
}

#[cfg(test)]
mod tests;
