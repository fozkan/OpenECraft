use super::*;
use crate::fsys::{Entry, Fs, MemoryFs, Stat};
use crate::store::{ProjectFolderStore, ProjectStore};
use std::sync::{Arc, Mutex};

const DIR_A: &str = "/Plant A";

fn folder() -> (Arc<MemoryFs>, PathBuf) {
    let fs = MemoryFs::shared();
    let dir = PathBuf::from(DIR_A);
    fs.create_dir_all(&dir.join("pages")).unwrap();
    fs.write(&dir.join("pages/1.json"), b"old 1").unwrap();
    fs.write(&dir.join("pages/2.json"), b"old 2").unwrap();
    fs.write(&dir.join("pages/3.json"), b"old 3").unwrap();
    (fs, dir)
}

fn step() -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    (vec![("pages/1.json".into(), b"new 1".to_vec()), ("data/devices.json".into(), b"new devices".to_vec()), ("project.json".into(), b"new index".to_vec())], vec!["pages/3.json".into()])
}

fn read(fs: &dyn FileSystem, dir: &Path, rel: &str) -> Option<String> {
    fs.read(&dir.join(rel)).ok().map(|b| String::from_utf8(b).unwrap())
}

fn leftovers(fs: &MemoryFs) -> Vec<PathBuf> {
    fs.files().into_iter().filter(|p| p.to_string_lossy().ends_with(TMP)).collect()
}

fn quick() -> Retry {
    Retry { tries: 4, first: Duration::from_millis(1) }
}

/// A memory file system whose renames fail: `fail_after` renames succeed, then every one
/// fails (a crash in the middle of a step); `held` renames of `held_path` are refused as by
/// another program first; `writes_fail_from` fails the writes from that one on.
#[derive(Debug)]
struct Faulty {
    fs: Arc<MemoryFs>,
    fail_after: Mutex<Option<usize>>,
    held: Mutex<(String, usize)>,
    writes_fail_from: Mutex<Option<usize>>,
    renames: Mutex<usize>,
    no_locks: bool,
}

impl Faulty {
    fn new(fs: &Arc<MemoryFs>) -> Faulty {
        Faulty { fs: fs.clone(), fail_after: Mutex::new(None), held: Mutex::new((String::new(), 0)), writes_fail_from: Mutex::new(None), renames: Mutex::new(0), no_locks: false }
    }

    /// Counts a write of `writes_fail_from`.
    fn room(&self) -> io::Result<()> {
        if let Some(n) = self.writes_fail_from.lock().unwrap().as_mut() {
            if *n == 0 {
                return Err(io::Error::new(io::ErrorKind::StorageFull, "disk full"));
            }
            *n -= 1;
        }
        Ok(())
    }
}

impl FileSystem for Faulty {
    fn try_hold(&self, _path: &Path) -> io::Result<Option<Box<dyn Send>>> {
        if self.no_locks { Err(io::ErrorKind::Unsupported.into()) } else { Ok(Some(Box::new(()))) }
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.room()?;
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        // The file the time of the folder is taken from is empty.
        if !bytes.is_empty() {
            self.room()?;
        }
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut held = self.held.lock().unwrap();
        if held.1 > 0 && to.ends_with(&held.0) {
            held.1 -= 1;
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "held by another program"));
        }
        let mut renames = self.renames.lock().unwrap();
        if self.fail_after.lock().unwrap().is_some_and(|n| *renames >= n) {
            return Err(io::Error::other("the program was killed"));
        }
        *renames += 1;
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        if self.fail_after.lock().unwrap().is_some_and(|n| *self.renames.lock().unwrap() >= n) {
            return Err(io::Error::other("the program was killed"));
        }
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
    fn id(&self) -> u64 {
        self.fs.id()
    }
}

#[test]
fn a_step_puts_every_file_in_place_and_leaves_no_journal() {
    let (fs, dir) = folder();
    let (writes, removes) = step();
    apply(&*fs, &dir, &writes, &removes, &quick()).unwrap();
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("new 1"));
    assert_eq!(read(&*fs, &dir, "data/devices.json").as_deref(), Some("new devices"));
    assert_eq!(read(&*fs, &dir, "project.json").as_deref(), Some("new index"));
    assert_eq!(read(&*fs, &dir, "pages/2.json").as_deref(), Some("old 2"), "a file of no step stays");
    assert_eq!(read(&*fs, &dir, "pages/3.json"), None);
    assert!(!fs.exists(&dir.join(JOURNAL)) && leftovers(&fs).is_empty());
    assert!(recover(&*fs, &dir, &quick()).unwrap().is_none(), "nothing to finish");
}

#[test]
fn a_kill_in_the_middle_of_a_step_is_finished_by_the_next_open() {
    let (fs, dir) = folder();
    let faulty = Faulty::new(&fs);
    // The journal and one file are in place when the program dies.
    *faulty.fail_after.lock().unwrap() = Some(2);
    let (writes, removes) = step();
    assert!(apply(&faulty, &dir, &writes, &removes, &quick()).unwrap_err().journaled);
    assert!(fs.exists(&dir.join(JOURNAL)));
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("new 1"));
    assert_eq!(read(&*fs, &dir, "project.json"), None, "the index takes its place last");
    assert!(recover(&*fs, &dir, &quick()).unwrap().is_some());
    for (rel, content) in &writes {
        assert_eq!(read(&*fs, &dir, rel).as_deref().map(str::as_bytes), Some(content.as_slice()), "{rel}");
    }
    assert_eq!(read(&*fs, &dir, "pages/3.json"), None);
    assert!(!fs.exists(&dir.join(JOURNAL)) && leftovers(&fs).is_empty());
    // Finishing it again changes nothing.
    assert!(recover(&*fs, &dir, &quick()).unwrap().is_none());
}

#[test]
fn a_kill_before_the_journal_leaves_the_folder_as_it_was() {
    let (fs, dir) = folder();
    let faulty = Faulty::new(&fs);
    *faulty.writes_fail_from.lock().unwrap() = Some(2);
    let (writes, removes) = step();
    assert!(apply(&faulty, &dir, &writes, &removes, &quick()).is_err());
    assert!(!fs.exists(&dir.join(JOURNAL)) && leftovers(&fs).is_empty());
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("old 1"));
    assert_eq!(read(&*fs, &dir, "pages/3.json").as_deref(), Some("old 3"));
    // The files a crash leaves beside their places are no part of the project.
    fs.write(&dir.join("pages/1.json.tmp"), b"half").unwrap();
    assert!(recover(&*fs, &dir, &quick()).unwrap().is_none());
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("old 1"));
}

#[test]
fn a_rename_refused_twice_succeeds_on_retry() {
    let (fs, dir) = folder();
    let faulty = Faulty::new(&fs);
    *faulty.held.lock().unwrap() = ("pages/1.json".into(), 2);
    let (writes, removes) = step();
    apply(&faulty, &dir, &writes, &removes, &quick()).unwrap();
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("new 1"));
    assert_eq!(faulty.held.lock().unwrap().1, 0, "refused twice, then taken");
    // Refused longer than the tries: the step stops, its journal finishes it later.
    let (fs, dir) = folder();
    let faulty = Faulty::new(&fs);
    *faulty.held.lock().unwrap() = ("pages/1.json".into(), 10);
    assert!(apply(&faulty, &dir, &writes, &removes, &quick()).is_err());
    assert!(recover(&*fs, &dir, &quick()).unwrap().is_some());
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("new 1"));
}

#[test]
fn a_journal_that_cannot_be_read_is_refused_and_one_that_leads_outside_dropped() {
    let (fs, dir) = folder();
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    for damaged in [&b"{\"write\":[\"pages/1.js"[..], b"", b"\0\0\0"] {
        for journal in [JOURNAL, STAGED] {
            fs.write(&dir.join(journal), damaged).unwrap();
            let e = recover_as(&*fs, &dir, None, &quick()).unwrap_err();
            assert!(e.contains(&dir.join(journal).display().to_string()) && fs.exists(&dir.join(journal)), "{e}");
            // A staged step is the host's: a program that only reads leaves it.
            assert_eq!(recover(&*fs, &dir, &quick()).is_ok(), journal == STAGED);
            fs.remove_file(&dir.join(journal)).unwrap();
        }
    }
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("old 1"));
    fs.write(&dir.join(JOURNAL), br#"{"write":[],"remove":["../outside.json","pages/2.json"]}"#).unwrap();
    fs.write(Path::new("/outside.json"), b"theirs").unwrap();
    assert!(recover(&*fs, &dir, &quick()).unwrap().is_some());
    assert!(fs.exists(Path::new("/outside.json")) && fs.exists(&dir.join("pages/2.json")), "nothing it names is touched");
    assert!(!fs.exists(&dir.join(JOURNAL)));
}

#[test]
fn one_file_needs_no_journal_and_nothing_writes_nothing() {
    let (fs, dir) = folder();
    apply(&*fs, &dir, &[], &[], &quick()).unwrap();
    assert!(!fs.exists(&dir.join(DIR)));
    apply(&*fs, &dir, &[("pages/2.json".into(), b"new 2".to_vec())], &[], &quick()).unwrap();
    assert!(!fs.exists(&dir.join(DIR)), "one rename is one step");
    assert_eq!(read(&*fs, &dir, "pages/2.json").as_deref(), Some("new 2"));
}

// Staged steps of a host under the lease of a share (ADR 0008, "Fencing without locks").

use crate::store::lease::{self, Claim, SessionFile, Times};

/// The folder hosted under a lease: the host of session 1 and its fence.
fn leased() -> (Arc<MemoryFs>, PathBuf) {
    let (fs, dir) = folder();
    let Claim::Host(lease) = lease::claim(fs.clone(), &dir, SessionFile { computer: "pc-1".into(), ..SessionFile::default() }, 0, Times::default()).unwrap() else { panic!("hosts") };
    assert_eq!(lease.file().n, 1);
    (fs, dir)
}

/// A takeover by session 2 whose repair did not happen (it failed, or the program stopped
/// before it): its session file and fence are made, the fence of session 1 moved aside.
fn move_aside(fs: &Arc<MemoryFs>, dir: &Path) -> u64 {
    fs.create_new(&dir.join(".session/2.json"), b"{}").unwrap();
    fs.create_dir_all(&dir.join(".save/stale")).unwrap();
    fs.rename(&lease::fence(dir, 1), &dir.join(".save/stale/1")).unwrap();
    fs.create_dir_all(&lease::fence(dir, 2)).unwrap();
    2
}

/// Another program takes the folder over once the lease of session 1 ran out.
fn take_over(fs: &Arc<MemoryFs>, dir: &Path) -> u64 {
    let Claim::Host(lease) = lease::claim(fs.clone(), dir, SessionFile { computer: "pc-2".into(), ..SessionFile::default() }, 10 * 60_000, Times::default()).unwrap() else { panic!("takes over") };
    lease.file().n
}

fn entries(fs: &MemoryFs, dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs.list(dir).map(|e| e.into_iter().map(|e| e.name).collect()).unwrap_or_default();
    names.sort();
    names
}

/// A memory file system that runs `takeover` before the rename number `at` (from 0): the
/// host stalls there, and another program takes the folder over meanwhile.
struct Stalled {
    fs: Arc<MemoryFs>,
    at: usize,
    renames: Mutex<usize>,
    takeover: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl std::fmt::Debug for Stalled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stalled").field("at", &self.at).finish_non_exhaustive()
    }
}

impl FileSystem for Stalled {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let n = {
            let mut renames = self.renames.lock().unwrap();
            *renames += 1;
            *renames - 1
        };
        if n == self.at {
            if let Some(takeover) = self.takeover.lock().unwrap().take() {
                takeover();
            }
        }
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
}

#[test]
fn a_staged_step_is_written_in_the_fence_and_renamed_into_place() {
    let (fs, dir) = leased();
    let (writes, removes) = step();
    // Stopped before its first placing rename: the files wait in the fence, the journal names it.
    let faulty = Faulty::new(&fs);
    *faulty.fail_after.lock().unwrap() = Some(1);
    assert!(apply_staged(&faulty, &dir, 1, &writes, &removes, &quick()).is_err());
    let fence = lease::fence(&dir, 1);
    assert_eq!(entries(&fs, &fence), ["w0", "w1", "w2"], "staged in .save/1/, not beside their places");
    assert!(leftovers(&fs).is_empty());
    let journal: serde_json::Value = serde_json::from_slice(&fs.read(&dir.join(STAGED)).unwrap()).unwrap();
    assert_eq!(journal["stage"], 1);
    assert_eq!(journal["blake3"].as_array().map(Vec::len), Some(3));
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("old 1"));
    // The whole step.
    let (fs, dir) = leased();
    apply_staged(&*fs, &dir, 1, &writes, &removes, &quick()).unwrap();
    for (rel, content) in &writes {
        assert_eq!(read(&*fs, &dir, rel).as_deref().map(str::as_bytes), Some(content.as_slice()), "{rel}");
    }
    assert_eq!(read(&*fs, &dir, "pages/3.json"), None);
    assert!(entries(&fs, &lease::fence(&dir, 1)).is_empty(), "the fence stays, empty");
    assert!(!fs.exists(&dir.join(STAGED)) && leftovers(&fs).is_empty());
    // One file: one rename from the fence, no journal.
    apply_staged(&*fs, &dir, 1, &[("pages/2.json".into(), b"new 2".to_vec())], &[], &quick()).unwrap();
    assert_eq!(read(&*fs, &dir, "pages/2.json").as_deref(), Some("new 2"));
    assert!(entries(&fs, &lease::fence(&dir, 1)).is_empty() && !fs.exists(&dir.join(STAGED)));
}

#[test]
fn a_host_stalled_in_a_save_whose_fence_was_moved_aside_changes_no_file_afterwards() {
    let (fs, dir) = leased();
    let (writes, removes) = step();
    // The journal and the first file are in place when the host stalls; the lease runs out
    // and another program takes over, moving the fence aside.
    let (taker, at) = (fs.clone(), dir.clone());
    let stalled = Stalled { fs: fs.clone(), at: 2, renames: Mutex::new(0), takeover: Mutex::new(Some(Box::new(move || assert_eq!(move_aside(&taker, &at), 2)))) };
    let error = apply_staged(&stalled, &dir, 1, &writes, &removes, &quick()).unwrap_err().error;
    assert_eq!(error, lease::LeaseError::Lost { by: 2 }.to_string(), "it reports that it lost the lease");
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("new 1"), "placed before the takeover");
    assert_eq!(read(&*fs, &dir, "data/devices.json"), None, "its renames find no source");
    assert_eq!(read(&*fs, &dir, "project.json"), None);
    assert_eq!(read(&*fs, &dir, "pages/3.json").as_deref(), Some("old 3"), "nor does it remove a file");
    assert!(fs.exists(&dir.join(STAGED)), "the journal stays for the new host");
    // It wakes again and saves: nothing is written, and no fence is made again.
    let later = [("pages/2.json".to_string(), b"late 2".to_vec()), ("project.json".to_string(), b"late index".to_vec())];
    assert_eq!(apply_staged(&*fs, &dir, 1, &later, &["pages/1.json".into()], &quick()).unwrap_err().error, lease::LeaseError::Lost { by: 2 }.to_string());
    assert_eq!(read(&*fs, &dir, "pages/2.json").as_deref(), Some("old 2"));
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("new 1"));
    assert!(!fs.exists(&lease::fence(&dir, 1)));
    // A program that only reads (a guest, a tool, the old host loading a page) leaves the
    // step to the host, also with its fence moved aside.
    assert!(recover(&*fs, &dir, &quick()).unwrap().is_none());
    assert!(fs.exists(&dir.join(STAGED)));
    assert_eq!(read(&*fs, &dir, "pages/3.json").as_deref(), Some("old 3"));
    assert_eq!(entries(&fs, &dir.join(".save/stale/1")), ["w1", "w2"]);
    // The new host finishes it from the fence moved aside, by the save journal and the hashes of the files.
    assert_eq!(recover_as(&*fs, &dir, Some(2), &quick()).unwrap().map(|done| done.damaged), Some(Vec::new()));
    for (rel, content) in &writes {
        assert_eq!(read(&*fs, &dir, rel).as_deref().map(str::as_bytes), Some(content.as_slice()), "{rel}");
    }
    assert_eq!(read(&*fs, &dir, "pages/3.json"), None);
    assert!(!fs.exists(&dir.join(STAGED)));
    // The new host saves through its own fence.
    apply_staged(&*fs, &dir, 2, &later, &[], &quick()).unwrap();
    assert_eq!(read(&*fs, &dir, "pages/2.json").as_deref(), Some("late 2"));
}

#[test]
fn a_crash_between_two_renames_of_a_staged_step_is_repaired() {
    for by_new_host in [false, true] {
        let (fs, dir) = leased();
        let (writes, removes) = step();
        // The journal and one file are in place when the program dies.
        let faulty = Faulty::new(&fs);
        *faulty.fail_after.lock().unwrap() = Some(2);
        assert!(apply_staged(&faulty, &dir, 1, &writes, &removes, &quick()).is_err());
        assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("new 1"));
        assert_eq!(read(&*fs, &dir, "data/devices.json"), None);
        // Its fence is still there: a program without the lease leaves the step to its host.
        assert!(recover(&*fs, &dir, &quick()).unwrap().is_none());
        assert!(fs.exists(&dir.join(STAGED)));
        // The host itself at its next save, or the program that took over after the lease.
        let own = if by_new_host { take_over(&fs, &dir) } else { 1 };
        // (the takeover finishes it before it reads the files)
        if !by_new_host {
            assert_eq!(recover_as(&*fs, &dir, Some(own), &quick()).unwrap().map(|done| done.damaged), Some(Vec::new()));
        }
        for (rel, content) in &writes {
            assert_eq!(read(&*fs, &dir, rel).as_deref().map(str::as_bytes), Some(content.as_slice()), "{rel} {by_new_host}");
        }
        assert_eq!(read(&*fs, &dir, "pages/3.json"), None);
        assert!(!fs.exists(&dir.join(STAGED)) && leftovers(&fs).is_empty());
        assert!(entries(&fs, &lease::fence(&dir, own)).is_empty());
        assert_eq!(recover_as(&*fs, &dir, Some(own), &quick()).unwrap(), None, "finished once");
    }
}

#[test]
fn a_staged_file_that_lost_its_bytes_is_not_put_in_place() {
    for by_takeover in [false, true] {
        let (fs, dir) = leased();
        let (writes, removes) = step();
        let faulty = Faulty::new(&fs);
        *faulty.fail_after.lock().unwrap() = Some(1);
        assert!(apply_staged(&faulty, &dir, 1, &writes, &removes, &quick()).is_err());
        // A staged file that does not hold what the journal's hash says (cut short on the share).
        fs.write(&lease::fence(&dir, 1).join("w0"), b"ne").unwrap();
        if by_takeover {
            // Counted once by the first save of the new host.
            let Claim::Host(taken) = lease::claim(fs.clone(), &dir, SessionFile::default(), 10 * 60_000, Times::default()).unwrap() else { panic!("takes over") };
            let held = lease::Held::new(taken);
            assert_eq!((held.take_damaged(), held.take_damaged()), (1, 0));
        } else {
            let own = move_aside(&fs, &dir);
            assert_eq!(recover_as(&*fs, &dir, Some(own), &quick()).unwrap().map(|done| done.damaged), Some(vec!["pages/1.json".to_string()]), "named as not put in place");
        }
        assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("old 1"), "the file stays as it was");
        assert_eq!(read(&*fs, &dir, "project.json").as_deref(), Some("new index"));
    }
}

/// A memory file system that runs `takeover` before the first rename or removal of `path`:
/// the program stalls there, and another program takes the folder over meanwhile.
struct Touching {
    fs: Arc<MemoryFs>,
    path: PathBuf,
    takeover: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl std::fmt::Debug for Touching {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Touching").field("path", &self.path).finish_non_exhaustive()
    }
}

impl Touching {
    fn touch(&self, path: &Path) {
        if path == self.path {
            if let Some(takeover) = self.takeover.lock().unwrap().take() {
                takeover();
            }
        }
    }
}

impl FileSystem for Touching {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.touch(from);
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.touch(path);
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
}

#[test]
fn a_host_that_lost_the_lease_in_the_middle_of_a_repair_removes_nothing() {
    let (fs, dir) = leased();
    let (writes, removes) = step();
    // Host 1 dies after its journal took its place.
    let faulty = Faulty::new(&fs);
    *faulty.fail_after.lock().unwrap() = Some(1);
    assert!(apply_staged(&faulty, &dir, 1, &writes, &removes, &quick()).is_err());
    // Host 2 takes over and finishes the step; it stalls before it removes pages/3.json, and
    // host 3 takes over, finishes the step, writes pages/3.json again and begins a step of its own.
    let (taker, at) = (fs.clone(), dir.clone());
    let live = br#"{"write":["pages/3.json","project.json"],"remove":[],"stage":3}"#;
    let touching = Arc::new(Touching {
        fs: fs.clone(),
        path: dir.join("pages/3.json"),
        takeover: Mutex::new(Some(Box::new(move || {
            let me = SessionFile { computer: "pc-3".into(), ..SessionFile::default() };
            let Claim::Host(_) = lease::claim(taker.clone(), &at, me, 20 * 60_000, Times::default()).unwrap() else { panic!("takes over") };
            let _ = recover_as(&*taker, &at, Some(3), &quick());
            taker.write(&at.join("pages/3.json"), b"host 3").unwrap();
            taker.write(&at.join(STAGED), live).unwrap();
        }))),
    });
    let me = SessionFile { computer: "pc-2".into(), ..SessionFile::default() };
    let Claim::Host(_) = lease::claim(touching.clone(), &dir, me, 10 * 60_000, Times::default()).unwrap() else { panic!("takes over") };
    let _ = recover_as(&*touching, &dir, Some(2), &quick());
    assert_eq!(read(&*fs, &dir, "pages/3.json").as_deref(), Some("host 3"), "the file of host 3 stays");
    assert_eq!(fs.read(&dir.join(STAGED)).unwrap(), live, "and so does its journal");
}

/// A staged step with the folded number, stopped after its journal and its first file.
fn stopped_staged() -> (Arc<MemoryFs>, PathBuf) {
    let (fs, dir) = leased();
    let faulty = Faulty::new(&fs);
    *faulty.fail_after.lock().unwrap() = Some(2);
    let (mut writes, removes) = step();
    writes.push(("journal/seq.json".into(), b"7".to_vec()));
    assert!(apply_staged(&faulty, &dir, 1, &writes, &removes, &quick()).unwrap_err().journaled);
    (fs, dir)
}

#[test]
fn a_file_changed_after_the_crash_is_not_overwritten_by_the_staged_step() {
    for by_new_host in [false, true] {
        let (fs, dir) = stopped_staged();
        fs.write(&dir.join("project.json"), b"their index").unwrap();
        fs.write(&dir.join("pages/3.json"), b"their 3").unwrap();
        let own = if by_new_host { move_aside(&fs, &dir) } else { 1 };
        let done = recover_as(&*fs, &dir, Some(own), &quick()).unwrap().unwrap();
        assert_eq!(done.damaged, ["project.json", "pages/3.json"]);
        assert_eq!(read(&*fs, &dir, "project.json").as_deref(), Some("their index"));
        assert_eq!(read(&*fs, &dir, "pages/3.json").as_deref(), Some("their 3"));
        assert_eq!(read(&*fs, &dir, "data/devices.json").as_deref(), Some("new devices"), "the others are finished");
        assert_eq!(read(&*fs, &dir, "journal/seq.json"), None, "the lines do not count as folded");
        assert!(!fs.exists(&dir.join(STAGED)) && entries(&fs, &lease::fence(&dir, own)).is_empty());
    }
    // Without changes of others the number follows its files.
    let (fs, dir) = stopped_staged();
    assert_eq!(recover_as(&*fs, &dir, Some(1), &quick()).unwrap().map(|done| done.damaged), Some(Vec::new()));
    assert_eq!(read(&*fs, &dir, "journal/seq.json").as_deref(), Some("7"));
}

#[test]
fn a_staged_file_that_lost_its_bytes_keeps_the_folded_number_back() {
    let (fs, dir) = stopped_staged();
    fs.write(&lease::fence(&dir, 1).join("w1"), b"new dev").unwrap();
    assert_eq!(recover_as(&*fs, &dir, Some(1), &quick()).unwrap().map(|done| done.damaged), Some(vec!["data/devices.json".to_string()]));
    assert_eq!(read(&*fs, &dir, "data/devices.json"), None);
    assert_eq!(read(&*fs, &dir, "project.json").as_deref(), Some("new index"));
    assert_eq!(read(&*fs, &dir, "journal/seq.json"), None, "its line is replayed");
}

/// A step stopped after its journal and its first file.
fn stopped() -> (Arc<MemoryFs>, PathBuf) {
    let (fs, dir) = folder();
    let faulty = Faulty::new(&fs);
    *faulty.fail_after.lock().unwrap() = Some(2);
    let (mut writes, removes) = step();
    writes.push(("journal/seq.json".into(), b"7".to_vec()));
    assert!(apply(&faulty, &dir, &writes, &removes, &quick()).unwrap_err().journaled);
    (fs, dir)
}

#[test]
fn a_file_changed_after_the_crash_is_not_overwritten_by_the_step() {
    let (fs, dir) = stopped();
    // A pull brings another index and another page 3 before the folder is opened again.
    fs.write(&dir.join("project.json"), b"their index").unwrap();
    fs.write(&dir.join("pages/3.json"), b"their 3").unwrap();
    assert_eq!(recover(&*fs, &dir, &quick()).unwrap(), Some(vec!["project.json".to_string(), "pages/3.json".to_string()]));
    assert_eq!(read(&*fs, &dir, "project.json").as_deref(), Some("their index"));
    assert_eq!(read(&*fs, &dir, "pages/3.json").as_deref(), Some("their 3"));
    assert_eq!(read(&*fs, &dir, "data/devices.json").as_deref(), Some("new devices"), "the others are finished");
    assert_eq!(read(&*fs, &dir, "journal/seq.json"), None, "the lines do not count as folded");
    assert!(!fs.exists(&dir.join(JOURNAL)));
    // Without changes of others the number follows its files.
    let (fs, dir) = stopped();
    assert_eq!(recover(&*fs, &dir, &quick()).unwrap(), Some(Vec::new()));
    assert_eq!(read(&*fs, &dir, "journal/seq.json").as_deref(), Some("7"));
}

#[test]
fn a_half_written_file_beside_its_place_is_never_put_there() {
    let (fs, dir) = stopped();
    // The next step of a program that still runs, or a file the power cut left torn.
    fs.write(&dir.join("data/devices.json.tmp"), b"new dev").unwrap();
    assert_eq!(recover(&*fs, &dir, &quick()).unwrap(), Some(vec!["data/devices.json".to_string()]));
    assert_eq!(read(&*fs, &dir, "data/devices.json"), None);
    assert_eq!(read(&*fs, &dir, "project.json").as_deref(), Some("new index"));
}

#[test]
fn a_staged_step_keeps_its_journal_from_programs_before_staged_saves() {
    let (fs, dir) = leased();
    let (writes, removes) = step();
    let faulty = Faulty::new(&fs);
    *faulty.fail_after.lock().unwrap() = Some(1);
    assert!(apply_staged(&faulty, &dir, 1, &writes, &removes, &quick()).is_err());
    // A program before staged saves finishes `.save/fold.json` as a step beside its places.
    assert!(!fs.exists(&dir.join(JOURNAL)), "no journal it would finish");
    assert!(fs.exists(&dir.join(STAGED)));
    let own = take_over(&fs, &dir);
    assert!(!fs.exists(&dir.join(STAGED)), "the new host finished it");
    for (rel, content) in &writes {
        assert_eq!(read(&*fs, &dir, rel).as_deref().map(str::as_bytes), Some(content.as_slice()), "{rel}");
    }
    assert!(entries(&fs, &lease::fence(&dir, own)).is_empty());
}

#[test]
fn the_graphics_of_a_page_stay_with_a_page_changed_by_others() {
    let (fs, dir) = folder();
    let faulty = Faulty::new(&fs);
    // Only the journal is in place.
    *faulty.fail_after.lock().unwrap() = Some(1);
    let writes = vec![("pages/1.graphics.json".to_string(), b"new graphics".to_vec()), ("pages/1.json".to_string(), b"new 1".to_vec())];
    assert!(apply(&faulty, &dir, &writes, &[], &quick()).unwrap_err().journaled);
    fs.write(&dir.join("pages/1.json"), b"their 1").unwrap();
    assert_eq!(recover(&*fs, &dir, &quick()).unwrap().map(|kept| kept.len()), Some(2));
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("their 1"));
    assert_eq!(read(&*fs, &dir, "pages/1.graphics.json"), None);
}

#[test]
fn a_full_disk_at_the_journal_leaves_nothing_behind() {
    let (fs, dir) = folder();
    let faulty = Faulty::new(&fs);
    // The three files are written, the journal is not.
    *faulty.writes_fail_from.lock().unwrap() = Some(3);
    let (writes, removes) = step();
    assert!(!apply(&faulty, &dir, &writes, &removes, &quick()).unwrap_err().journaled);
    assert!(!fs.exists(&dir.join(JOURNAL)) && leftovers(&fs).is_empty());
    assert_eq!(read(&*fs, &dir, "pages/1.json").as_deref(), Some("old 1"));
}

#[test]
fn a_page_changed_again_after_a_stopped_step_is_no_file_of_another_program() {
    let mem = MemoryFs::shared();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let plain: Fs = mem.clone();
    ProjectFolderStore::create_in(&plain, &manifest, &crate::sample::demo_project()).unwrap();
    let faulty = Arc::new(Faulty::new(&mem));
    let fs: Fs = faulty.clone();
    let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    let old = store.load().unwrap().project;
    let mut first = old.clone();
    first.pages[1].name = "First".into();
    *faulty.held.lock().unwrap() = (format!("pages/{}.json", old.pages[1].id), 100);
    let changes = store.changes(Some(&old), &first, false).unwrap();
    assert!(store.commit_folded(&changes, Some(1), &quick(), None).unwrap_err().journaled);
    faulty.held.lock().unwrap().1 = 0;
    // The next fold counts from the project of the stopped one.
    let mut second = first.clone();
    second.pages[1].name = "Second".into();
    let changes = store.changes(Some(&first), &second, false).unwrap();
    assert_eq!(store.commit_folded(&changes, Some(2), &quick(), None).unwrap().foreign, 0);
    let read = ProjectFolderStore::open_in(&plain, &manifest).unwrap().load().unwrap().project;
    assert_eq!(read.pages[1].name, "Second");
}

/// A project folder of split layout 8 (folder layout 25) on a memory file system, with its project.
fn folder_of_layout_8(format: crate::model::FileFormat) -> (Arc<MemoryFs>, PathBuf, crate::model::Project) {
    let mem = MemoryFs::shared();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let plain: Fs = mem.clone();
    let prj = crate::storage::with_keyed_maps(crate::sample::demo_project());
    ProjectFolderStore::create_in(&plain, &manifest, &prj).unwrap();
    crate::store::layout::as_layout_8(&*mem, &manifest, &prj);
    let index = PathBuf::from("/plant/project.json");
    let mut node: serde_json::Value = serde_json::from_slice(&mem.read(&index).unwrap()).unwrap();
    node["project"]["format"] = format.number().into();
    mem.write(&index, crate::storage::canonical(&node).unwrap().as_slice()).unwrap();
    (mem, manifest, prj)
}

/// The formats a folder of layout 8 was written in: by the builds before the store form by ID and by
/// those of its first steps.
const LAYOUT_8_FORMATS: [crate::model::FileFormat; 2] = [crate::model::PROP_IDS_FORMAT, crate::model::FORMAT];

/// The files of the tables by device in `mem` named by the tag of a device of `prj` (layouts before 9).
fn tag_named(mem: &MemoryFs, prj: &crate::model::Project) -> Vec<String> {
    let stems: Vec<String> = prj.complete().names.iter().map(|(tag, _)| format!("/{}.json", crate::storage::file_stem(tag))).collect();
    let files = mem.files().into_iter().map(|p| p.to_string_lossy().replace('\\', "/"));
    files.filter(|p| crate::storage::BY_DEVICE.iter().any(|f| p.contains(&format!("/data/{f}/"))) && stems.iter().any(|s| p.ends_with(s.as_str()))).collect()
}

/// The tables by device, the layings and the fluid links of a project as the exchange form writes them.
fn keyed(prj: &crate::model::Project) -> serde_json::Value {
    serde_json::json!([prj.devices, prj.strips, prj.plugs, prj.plc_cards, prj.layout.laying, prj.fluid.links])
}

/// A project folder of split layout 9 (folder layout 26) on a memory file system, with its project.
fn folder_of_layout_9() -> (Arc<MemoryFs>, PathBuf, crate::model::Project) {
    let mem = MemoryFs::shared();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let plain: Fs = mem.clone();
    let prj = crate::storage::with_keyed_maps(crate::sample::demo_project());
    ProjectFolderStore::create_in(&plain, &manifest, &prj).unwrap();
    crate::store::layout::as_layout_9(&*mem, &manifest, &prj);
    (mem, manifest, prj)
}

/// The files of the tables by device in `mem` with a row each (layouts before 10).
fn row_files(mem: &MemoryFs) -> Vec<String> {
    let files = mem.files().into_iter().map(|p| p.to_string_lossy().replace('\\', "/"));
    files.filter(|p| crate::storage::BY_DEVICE.iter().any(|f| p.split_once(&format!("/data/{f}/")).is_some_and(|(_, rest)| rest.contains('/')))).collect()
}

#[test]
fn an_upgrade_of_a_folder_of_layout_26_killed_at_any_step_reopens_with_the_same_project() {
    let (mut journaled, mut before) = (0, 0);
    for killed_after in 1.. {
        let (mem, manifest, prj) = folder_of_layout_9();
        assert!(!row_files(&mem).is_empty());
        let faulty = Arc::new(Faulty::new(&mem));
        let fs: Fs = faulty.clone();
        let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
        let base = store.load().unwrap().project;
        assert_eq!(keyed(&base), keyed(&prj));
        *faulty.fail_after.lock().unwrap() = Some(killed_after);
        let set = store.changes(Some(&base), &base, true).unwrap();
        let Err(stopped) = store.commit_folded(&set, None, &quick(), None) else {
            // Done: the rows in group files, none a file each.
            assert_eq!(row_files(&mem), Vec::<String>::new());
            break;
        };
        let plain: Fs = mem.clone();
        let store = ProjectFolderStore::open_in(&plain, &manifest).unwrap();
        let read = store.load().unwrap().project;
        assert_eq!(keyed(&read), keyed(&prj), "{killed_after}");
        assert_eq!(store.pages_stale(&read).unwrap(), !stopped.journaled, "{killed_after}");
        if stopped.journaled {
            journaled += 1;
            assert_eq!(row_files(&mem), Vec::<String>::new(), "{killed_after}");
        } else {
            before += 1;
        }
    }
    assert!(journaled > 0 && before > 0, "{journaled} {before}");
}

#[test]
fn an_upgrade_killed_before_its_journal_leaves_the_folder_of_the_older_layout() {
    for format in LAYOUT_8_FORMATS {
        let (mem, manifest, prj) = folder_of_layout_8(format);
        assert!(!tag_named(&mem, &prj).is_empty());
        // The files of the project: not the journal, the lock, the cache or the backup of the session.
        // The manifest names the new layout before any file is written (`ProjectFolder::stamp`).
        let own = |p: &PathBuf| ["project.json", "/data/", "/pages/"].iter().any(|part| p.to_string_lossy().replace('\\', "/").contains(part));
        let before = mem.files().into_iter().filter(own).map(|p| (p.clone(), mem.read(&p).unwrap())).collect::<Vec<_>>();
        let faulty = Arc::new(Faulty::new(&mem));
        let fs: Fs = faulty.clone();
        let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
        let base = store.load().unwrap().project;
        assert!(store.pages_stale(&base).unwrap());
        *faulty.writes_fail_from.lock().unwrap() = Some(3);
        let set = store.changes(Some(&base), &base, true).unwrap();
        assert!(!store.commit_folded(&set, None, &quick(), None).unwrap_err().journaled);
        // Every file is as it was: reopened, the project of the older layout, still to be upgraded.
        let plain: Fs = mem.clone();
        let store = ProjectFolderStore::open_in(&plain, &manifest).unwrap();
        let read = store.load().unwrap().project;
        assert_eq!(keyed(&read), keyed(&prj));
        assert!(store.pages_stale(&read).unwrap());
        let changed: Vec<_> = before.iter().filter(|(p, content)| mem.read(p).ok().as_ref() != Some(content)).map(|(p, _)| p).collect();
        assert!(changed.is_empty() && mem.files().into_iter().filter(own).count() == before.len(), "{format}: {changed:?}");
    }
}

#[test]
fn an_upgrade_killed_at_any_step_reopens_with_the_same_project() {
    for format in LAYOUT_8_FORMATS {
        let (mut journaled, mut before) = (0, 0);
        for killed_after in 1.. {
            let (mem, manifest, prj) = folder_of_layout_8(format);
            let faulty = Arc::new(Faulty::new(&mem));
            let fs: Fs = faulty.clone();
            let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
            let base = store.load().unwrap().project;
            *faulty.fail_after.lock().unwrap() = Some(killed_after);
            let set = store.changes(Some(&base), &base, true).unwrap();
            let Err(stopped) = store.commit_folded(&set, None, &quick(), None) else { break };
            // Reopened: the same project; after the journal the next open finishes the step, before it the folder is still to be upgraded.
            let plain: Fs = mem.clone();
            let store = ProjectFolderStore::open_in(&plain, &manifest).unwrap();
            let read = store.load().unwrap().project;
            assert_eq!(keyed(&read), keyed(&prj), "{killed_after}");
            assert_eq!(store.pages_stale(&read).unwrap(), !stopped.journaled, "{killed_after}");
            assert!(!mem.exists(&manifest.parent().unwrap().join(JOURNAL)), "{killed_after}");
            if stopped.journaled {
                journaled += 1;
                assert_eq!(tag_named(&mem, &prj), Vec::<String>::new(), "{format} {killed_after}");
            } else {
                before += 1;
            }
        }
        assert!(journaled > 0 && before > 0, "{format}: {journaled} {before}");
    }
}

/// #1736: a folder from somebody else may bring a journal and a link that leads out of it.
#[test]
fn a_step_is_not_finished_through_a_link_that_leads_out_of_the_folder() {
    let (fs, dir) = folder();
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    fs.create_dir_all(Path::new("/outside")).unwrap();
    let (outside, tmp) = (Path::new("/outside/1.json"), Path::new("/outside/1.json.tmp"));
    fs.write(outside, b"theirs").unwrap();
    fs.write(tmp, b"new").unwrap();
    fs.remove_file(&dir.join("pages/1.json")).unwrap();
    fs.link(&dir.join("pages/1.json"), outside).unwrap();
    fs.write(&dir.join(JOURNAL), br#"{"write":["pages/1.json"],"remove":["pages/2.json"]}"#).unwrap();
    assert!(recover(&*fs, &dir, &quick()).is_err_and(|e| e.contains("leads out")));
    assert!(fs.read(outside).unwrap() == b"theirs" && fs.exists(&dir.join("pages/2.json")));
}

/// A journal may name any file, not only those of the project.
#[test]
fn a_step_leaves_what_lies_behind_other_links_out_of_the_folder() {
    let outside = Path::new("/outside/notes.txt");
    let stopped = |rel: &str, there: bool| {
        let (fs, dir) = folder();
        fs.create_dir_all(&dir.join(DIR)).unwrap();
        fs.create_dir_all(Path::new("/outside")).unwrap();
        fs.create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        if there {
            fs.write(outside, b"theirs").unwrap();
        }
        fs.write(Path::new("/outside/notes.txt.tmp"), b"planted").unwrap();
        fs.link(&dir.join(rel), outside).unwrap();
        fs.write(&dir.join(JOURNAL), format!("{{\"write\":[\"{rel}\"],\"remove\":[\"pages/2.json\"]}}").as_bytes()).unwrap();
        let refused = recover(&*fs, &dir, &quick()).is_err_and(|e| e.contains("leads out"));
        (refused, fs.read(outside).ok(), fs.exists(&dir.join("pages/2.json")))
    };
    assert_eq!(stopped("stuff/notes.txt", true), (true, Some(b"theirs".to_vec()), true));
    assert_eq!(stopped("documents/notes.txt", true), (true, Some(b"theirs".to_vec()), true));
    // Nor is a file made that was not there.
    assert_eq!(stopped("pages/9.json", false), (true, None, true));
}

#[test]
fn a_file_behind_a_linked_folder_is_not_removed_by_a_step() {
    let dir = std::env::temp_dir().join(format!("openecraft-fold-linked-{}", std::process::id()));
    let (project, outside) = (dir.join("project"), dir.join("outside"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(project.join(DIR)).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("thesis.txt"), "theirs").unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args([project.join("stuff"), outside.clone()]).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, project.join("stuff")).unwrap();
    std::fs::write(project.join(JOURNAL), r#"{"write":[],"remove":["stuff/thesis.txt"]}"#).unwrap();
    assert!(recover(&*fsys::native(), &project, &quick()).is_err_and(|e| e.contains("leads out")));
    assert!(outside.join("thesis.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder on the disk of this computer, where locks hold.
fn on_disk(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-fold-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    dir
}

#[test]
fn only_one_program_at_a_time_has_the_turn() {
    let dir = on_disk("turn");
    let fs = &crate::fsys::Native;
    let held = turn(fs, &dir).unwrap();
    let e = turn_within(fs, &dir, (2, Duration::from_millis(1))).map(|_| ()).unwrap_err();
    assert_eq!(crate::error_kind::kind_of(&e), ErrorKind::Locked);
    drop(held);
    turn_within(fs, &dir, (1, Duration::ZERO)).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_step_leaves_a_file_that_changed_since_it_was_looked_at() {
    for (rel, at) in [("pages/1.json", "old 1"), ("pages/3.json", "old 3"), ("project.json", "")] {
        let (fs, dir) = folder();
        let (writes, removes) = step();
        let looked: Looked = [(rel.to_string(), if at.is_empty() { String::new() } else { stamps::hash(at.as_bytes()) })].into();
        fs.write(&dir.join(rel), b"theirs").unwrap();
        let stopped = apply_over(&*fs, &dir, &writes, &removes, &looked, &quick()).unwrap_err();
        assert_eq!(crate::error_kind::kind_of(&stopped.error), ErrorKind::ChangedElsewhere, "{rel}");
        assert!(!stopped.journaled && !fs.exists(&dir.join(JOURNAL)) && leftovers(&fs).is_empty());
        assert_eq!(read(&*fs, &dir, rel).as_deref(), Some("theirs"));
        assert_eq!(read(&*fs, &dir, "data/devices.json"), None, "nothing of the step is written");
    }
}

/// Programs that find a stopped step at the same time: one finishes it, the others wait for it, and all go on.
#[test]
fn programs_that_find_a_stopped_step_together_finish_it_once() {
    let dir = on_disk("together");
    let fs = &crate::fsys::Native;
    let (writes, _) = step();
    for (rel, content) in &writes {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(tmp_path(&dir.join(rel)), content).unwrap();
    }
    let entry = super::Entry { write: writes.iter().map(|(rel, _)| rel.clone()).collect(), blake3: writes.iter().map(|(_, content)| stamps::hash(content)).collect(), before: vec![String::new(); writes.len()], ..super::Entry::default() };
    std::fs::create_dir_all(dir.join(DIR)).unwrap();
    std::fs::write(dir.join(JOURNAL), serde_json::to_vec(&entry).unwrap()).unwrap();
    let start = std::sync::Barrier::new(8);
    let finished: usize = std::thread::scope(|scope| {
        let programs: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    let found = recover(fs, &dir, &quick()).unwrap();
                    let _turn = turn(fs, &dir).unwrap();
                    usize::from(found.is_some())
                })
            })
            .collect();
        programs.into_iter().map(|program| program.join().unwrap()).sum()
    });
    assert_eq!(finished, 1);
    for (rel, content) in &writes {
        assert_eq!(&std::fs::read(dir.join(rel)).unwrap(), content, "{rel}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_staged_step_leaves_a_file_that_changed_since_it_was_looked_at() {
    let one = (vec![("pages/2.json".to_string(), b"new 2".to_vec())], Vec::new());
    for (rel, at, (writes, removes)) in [("pages/1.json", "old 1", step()), ("pages/3.json", "old 3", step()), ("pages/2.json", "old 2", one)] {
        let (fs, dir) = leased();
        let looked: Looked = [(rel.to_string(), stamps::hash(at.as_bytes()))].into();
        fs.write(&dir.join(rel), b"theirs").unwrap();
        let stopped = apply_staged_over(&*fs, &dir, 1, &writes, &removes, &looked, &quick()).unwrap_err();
        assert_eq!(crate::error_kind::kind_of(&stopped.error), ErrorKind::ChangedElsewhere, "{rel}");
        assert!(!stopped.journaled && !fs.exists(&dir.join(STAGED)) && entries(&fs, &lease::fence(&dir, 1)).is_empty());
        assert_eq!(read(&*fs, &dir, rel).as_deref(), Some("theirs"));
    }
}

/// The journal of a program that is making its step is no stopped step: a host that does not get the turn leaves it.
#[test]
fn a_host_does_not_finish_the_step_of_a_program_that_is_making_it() {
    let dir = on_disk("live-step");
    let fs = &crate::fsys::Native;
    let held = turn(fs, &dir).unwrap();
    let without = turn_of_host(fs, &dir).unwrap();
    std::fs::write(tmp_path(&dir.join("project.json")), "new").unwrap();
    let entry = super::Entry { write: vec!["project.json".into()], blake3: vec![stamps::hash(b"new")], before: vec![String::new()], ..super::Entry::default() };
    std::fs::write(dir.join(JOURNAL), serde_json::to_vec(&entry).unwrap()).unwrap();
    assert_eq!(without.recover_as(fs, &dir, None, &quick()).unwrap(), None);
    assert!(dir.join(JOURNAL).is_file() && !dir.join("project.json").exists());
    let e = turn_of_host(fs, &dir).map(|_| ()).unwrap_err();
    assert_eq!(crate::error_kind::kind_of(&e), ErrorKind::Locked);
    // The program died: the step is finished.
    drop(held);
    assert!(turn_of_host(fs, &dir).unwrap().recover_as(fs, &dir, None, &quick()).unwrap().is_some());
    assert!(!dir.join(JOURNAL).exists() && dir.join("project.json").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

/// Where the file system has no locks the age of the journal tells a program that is writing from one that died.
#[test]
fn without_locks_a_journal_made_just_now_is_left_alone() {
    let (fs, dir) = folder();
    let faulty = Faulty { no_locks: true, ..Faulty::new(&fs) };
    drop(turn_within(&faulty, &dir, (1, Duration::ZERO)).unwrap());
    fs.create_dir_all(&dir.join(DIR)).unwrap();
    fs.write(&dir.join(JOURNAL), b"{}").unwrap();
    let e = turn_within(&faulty, &dir, (2, Duration::ZERO)).map(|_| ()).unwrap_err();
    assert_eq!(crate::error_kind::kind_of(&e), ErrorKind::Locked);

    let dir = on_disk("journal-age");
    std::fs::create_dir_all(dir.join(DIR)).unwrap();
    assert!(!fresh_journal(&crate::fsys::Native, &dir));
    let journal = std::fs::File::create(dir.join(JOURNAL)).unwrap();
    assert!(fresh_journal(&crate::fsys::Native, &dir));
    journal.set_modified(std::time::SystemTime::now() - 2 * FRESH).unwrap();
    assert!(!fresh_journal(&crate::fsys::Native, &dir));
    let _ = std::fs::remove_dir_all(dir);
}
