use super::*;
use openecraft_core::engine::{Origin, PropRef, Value};
use openecraft_core::fsys::{Entry, FileSystem, MemoryFs, Stat};
use openecraft_core::sample::demo_project;
use std::io;
use std::path::Path;
use std::sync::Condvar;
use std::thread::ThreadId;

/// A folder in memory whose changes by other threads than the window's (the folds) stop at the gate.
#[derive(Debug)]
struct Gated {
    fs: Fs,
    window: ThreadId,
    gate: Mutex<Gate>,
    moved: Condvar,
}

#[derive(Debug, Default)]
struct Gate {
    /// So many changes of the folds pass; none: all.
    pass: Option<usize>,
    /// A change waits at the gate.
    waiting: bool,
    /// Every change fails: of the folds (a full disk), or of everybody (the program was killed).
    full: bool,
    killed: bool,
}

impl Gated {
    fn new(fs: Fs) -> Arc<Gated> {
        Arc::new(Gated { fs, window: std::thread::current().id(), gate: Mutex::default(), moved: Condvar::new() })
    }

    fn set(&self, f: impl FnOnce(&mut Gate)) {
        f(&mut self.gate.lock().unwrap());
        self.moved.notify_all();
    }

    fn open(&self) {
        self.set(|g| g.pass = None);
    }

    fn pass(&self) -> io::Result<()> {
        let mut g = self.gate.lock().unwrap();
        if std::thread::current().id() != self.window {
            while g.pass == Some(0) {
                g.waiting = true;
                self.moved.notify_all();
                g = self.moved.wait(g).unwrap();
            }
            g.waiting = false;
            if let Some(n) = &mut g.pass {
                *n -= 1;
            }
            if g.full {
                return Err(io::Error::new(io::ErrorKind::StorageFull, "disk full"));
            }
        }
        if g.killed { Err(io::Error::other("the program was killed")) } else { Ok(()) }
    }

    /// Waits until the fold of `s` stops at the gate; whether it did, or was over before.
    fn stopped(&self, s: &Session) -> bool {
        while !self.gate.lock().unwrap().waiting {
            if s.folding.as_ref().is_none_or(|f| f.job.is_over()) {
                return false;
            }
            std::thread::yield_now();
        }
        true
    }
}

impl FileSystem for Gated {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.pass()?;
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.pass()?;
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.pass()?;
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.pass()?;
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.pass()?;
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
    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.pass()?;
        self.fs.append(path, bytes)
    }
}

fn threads() -> Runner {
    Runner::new(|work| drop(std::thread::spawn(work)), || {})
}

fn manifest() -> PathBuf {
    PathBuf::from("/projects/plant/plant.oecproj")
}

fn read(fs: &Fs) -> Project {
    ProjectFolderStore::open_in(fs, &manifest()).unwrap().load().unwrap().project
}

/// The folder opened with threads, folded at every commit.
fn open(fs: Fs) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.replace_in(Some(fs.clone()), read(&fs), Some(manifest().display().to_string()), None);
    s.set_runner(Some(threads()));
    s.set_fold_times(FoldTimes { idle: std::time::Duration::ZERO, longest: std::time::Duration::ZERO });
    s
}

fn gated() -> (Arc<Gated>, Session) {
    let gated = Gated::new(MemoryFs::shared());
    let fs: Fs = gated.clone();
    ProjectFolderStore::create_in(&fs, &manifest(), &demo_project()).unwrap();
    (gated, open(fs))
}

fn rename_page(s: &mut Session, index: usize, name: &str) {
    let op = TypedOp::set(&s.prj, s.prj.pages[index].id, PropRef::PageName, Value::Text(name.into())).unwrap();
    s.edit_ops(Origin::Editor, "rename_page", vec![Op::Typed(op)]).unwrap();
}

fn names(prj: &Project) -> [&str; 2] {
    [&prj.pages[0].name, &prj.pages[1].name]
}

fn lines(fs: &dyn FileSystem) -> usize {
    journal::segments(fs, manifest().parent().unwrap()).unwrap().segments.iter().map(|s| s.lines.len()).sum()
}

#[test]
fn the_window_goes_on_while_a_fold_is_written_and_the_next_one_has_its_edits() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(0));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s), "the edit did not wait for its files");
    assert!(s.is_folding() && s.dirty() && s.fold_due_in().is_none(), "nothing to do until the fold is over");
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    assert_eq!((lines(&*gated.fs), s.store_writes()), (2, 0), "both in the journal, one fold");
    gated.open();
    s.folding.as_ref().unwrap().job.wait();
    // Taken without folding again: the files hold what the fold was of.
    s.take_folded();
    let files: Fs = gated.fs.clone();
    assert_eq!(names(&read(&files)), ["First", s.stored.as_ref().unwrap().pages[1].name.as_str()]);
    assert_eq!(lines(&*gated.fs), 1, "the line of the edit made meanwhile stays");
    assert!(s.dirty() && s.fold_due_in().is_some());
    s.commit(true);
    s.finish_fold();
    assert!(!s.dirty());
    assert_eq!((names(&read(&files)), lines(&*gated.fs), s.store_writes()), (["First", "Second"], 0, 2));
}

#[test]
fn leaving_the_folder_waits_for_the_fold_and_folds_the_rest() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    let opener = std::thread::spawn({
        let gated = gated.clone();
        move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            gated.open();
        }
    });
    drop(s);
    opener.join().unwrap();
    let files: Fs = gated.fs.clone();
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
}

#[test]
fn a_fold_that_fails_beside_the_window_is_told_and_tried_again() {
    let (gated, mut s) = gated();
    let before = s.prj.pages[0].name.clone();
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "First");
    s.finish_fold();
    assert!(s.dirty() && s.folder_failed());
    assert!(s.take_save_error().is_some_and(|e| !e.is_empty()));
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), lines(&*gated.fs)), (before.as_str(), 1), "the journal has it");
    gated.set(|g| g.full = false);
    rename_page(&mut s, 1, "Second");
    s.finish_fold();
    assert!(!s.dirty() && !s.folder_failed());
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
}

#[test]
fn a_job_that_panics_loses_nothing() {
    let (gated, mut s) = gated();
    s.set_runner(Some(Runner::inline()));
    // The gate's lock is poisoned: every change of the fold panics.
    let poisoned = gated.clone();
    let _ = std::thread::spawn(move || {
        let _held = poisoned.gate.lock().unwrap();
        panic!("poisoned for the test");
    })
    .join();
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("First".into())).unwrap();
    s.journal = None;
    s.edit_ops(Origin::Editor, "rename_page", vec![Op::Typed(op)]).unwrap();
    assert!(s.dirty() && s.take_save_error().is_some());
    gated.gate.clear_poison();
    s.fold_now();
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), s.dirty()), ("First", false));
}

/// The program ends at every change a fold makes, with an edit made while it was written: the next
/// open has both.
#[test]
fn a_kill_at_any_change_of_a_fold_beside_the_window_loses_nothing() {
    for changes in 0.. {
        let (gated, mut s) = gated();
        gated.set(|g| g.pass = Some(changes));
        rename_page(&mut s, 0, "First");
        let stopped = gated.stopped(&s);
        rename_page(&mut s, 1, "Second");
        gated.set(|g| (g.killed, g.pass) = (true, None));
        s.wait_folded();
        std::mem::forget(s);
        let s = open(gated.fs.clone());
        assert_eq!(names(&s.prj), ["First", "Second"], "killed after {changes} changes");
        assert!(s.replay_conflicts().is_empty(), "{changes}");
        if !stopped {
            assert!(changes > 4, "the fold made changes");
            return;
        }
    }
}

#[test]
fn a_file_changed_by_another_program_is_found_by_a_fold_beside_the_window() {
    let (gated, mut s) = gated();
    let files: Fs = gated.fs.clone();
    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
    let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
    let name = format!("\"{}\"", s.prj.pages[0].name);
    assert!(old.contains(&name));
    files.write(&theirs, old.replace(&name, "\"Theirs\"").as_bytes()).unwrap();
    // An edit of the same page beside its name.
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    s.finish_fold();
    assert!(s.dirty() && s.foreign.is_some());
    s.serve_clients(true);
    s.finish_fold();
    let page = &read(&files).pages[0];
    assert_eq!((page.name.as_str(), page.description.as_str(), s.prj.pages[0].name.as_str()), ("Theirs", "Ours", "Theirs"));
}

/// A fold that writes the manifest too must not put the old ID back, wherever it is.
#[test]
fn a_new_project_id_given_during_a_fold_stays_in_the_folder() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-new-id-{}", std::process::id()));
    for changes in 0.. {
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("plant").join("plant.oecproj");
        let gated = Gated::new(openecraft_core::fsys::native());
        let fs: Fs = gated.clone();
        ProjectFolderStore::create_in(&fs, &file, &demo_project()).unwrap();
        let mut s = Session::new(Project::default(), None);
        let project = ProjectFolderStore::open_in(&fs, &file).unwrap().load().unwrap().project;
        s.replace_in(Some(fs), project, Some(file.display().to_string()), None);
        s.set_runner(Some(threads()));
        s.set_fold_times(FoldTimes { idle: std::time::Duration::ZERO, longest: std::time::Duration::ZERO });
        gated.set(|g| g.pass = Some(changes));
        s.edit(Origin::Editor, "rename", |p| p.info.name = "Renamed".into());
        let stopped = gated.stopped(&s);
        let opener = std::thread::spawn({
            let gated = gated.clone();
            move || {
                std::thread::sleep(std::time::Duration::from_millis(50));
                gated.open();
            }
        });
        let id = s.new_project_id().unwrap();
        opener.join().unwrap();
        s.finish_fold();
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!((manifest["id"].as_str(), manifest["name"].as_str()), (Some(id.as_str()), Some("Renamed")), "after {changes} changes");
        drop(s);
        if !stopped {
            assert!(changes > 4, "the fold made changes");
            break;
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// On the computer's disk the journal is written by a thread of its own beside the folds.
#[test]
fn edits_that_keep_coming_beside_the_folds_all_reach_the_files() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-beside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("plant").join("plant.oecproj");
    let fs = openecraft_core::fsys::native();
    ProjectFolderStore::create_in(&fs, &file, &demo_project()).unwrap();
    let mut s = Session::new(Project::default(), None);
    s.replace(ProjectFolderStore::open(&file).unwrap().load().unwrap().project, Some(file.display().to_string()), None);
    s.set_runner(Some(threads()));
    s.set_fold_times(FoldTimes { idle: std::time::Duration::ZERO, longest: std::time::Duration::ZERO });
    for i in 0..60 {
        rename_page(&mut s, i % 2, &format!("Name {i}"));
        std::thread::sleep(std::time::Duration::from_millis(i as u64 % 5));
    }
    s.finish_fold();
    let kept = openecraft_core::store::journal_history::read(&*fs, file.parent().unwrap());
    let open = journal::segments(&*fs, file.parent().unwrap()).unwrap();
    let mut seqs: Vec<u64> = kept.iter().flat_map(|k| k.lines.iter()).chain(open.segments.iter().flat_map(|k| k.lines.iter())).map(|l| l.seq).collect();
    seqs.sort_unstable();
    seqs.dedup();
    drop(s);
    assert_eq!(names(&ProjectFolderStore::open(&file).unwrap().load().unwrap().project), ["Name 58", "Name 59"]);
    let kept = openecraft_core::store::journal_history::read(&*fs, file.parent().unwrap());
    assert_eq!(kept.iter().map(|k| k.lines.len()).sum::<usize>(), 60, "every line is in the history: {seqs:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Folds only when asked: a save writes what waits.
fn rarely(s: &mut Session) {
    s.set_fold_times(FoldTimes { idle: std::time::Duration::from_secs(3600), longest: std::time::Duration::from_secs(3600) });
}

#[test]
fn a_save_beside_the_window_leaves_the_edits_made_meanwhile_unsaved() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    rename_page(&mut s, 0, "First");
    gated.set(|g| g.pass = Some(0));
    assert!(s.save_beside());
    assert!(gated.stopped(&s) && s.is_saving() && s.dirty());
    assert_eq!(s.take_saved(), None, "not told before it is over");
    rename_page(&mut s, 1, "Second");
    gated.open();
    s.finish_fold();
    assert_eq!((s.take_saved(), s.take_saved(), s.is_saving()), (Some(true), None, false));
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), lines(&*gated.fs)), ("First", 1), "the line of the later edit stays");
    assert!(s.dirty() && s.fold_due_in().is_some(), "changed again");
    assert!(s.save_beside());
    s.finish_fold();
    assert_eq!((s.take_saved(), s.dirty()), (Some(true), false));
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
    // Nothing to fold: every file is compared all the same.
    let seq = journal::folded_seq(&*files, manifest().parent().unwrap()).unwrap();
    assert!(s.save_beside());
    s.finish_fold();
    assert_eq!((s.take_saved(), s.dirty()), (Some(true), false));
    assert_eq!(journal::folded_seq(&*files, manifest().parent().unwrap()).unwrap(), seq);
}

#[test]
fn a_save_waits_for_the_fold_being_written() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s) && !s.is_saving());
    rename_page(&mut s, 1, "Second");
    assert!(s.save_beside());
    assert!(s.is_saving() && !s.folding.as_ref().unwrap().is_save(), "one at a time");
    gated.open();
    s.wait_folded();
    // The next frame starts it.
    s.commit(true);
    assert!(s.is_saving() || s.saved_beside.is_some());
    s.finish_fold();
    assert_eq!((s.take_saved(), s.dirty(), s.store_writes()), (Some(true), false, 2));
    let files: Fs = gated.fs.clone();
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
}

#[test]
fn a_save_that_fails_beside_the_window_is_never_told_as_saved() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let before = s.prj.pages[0].name.clone();
    rename_page(&mut s, 0, "First");
    gated.set(|g| g.full = true);
    assert!(s.save_beside());
    s.finish_fold();
    assert_eq!(s.take_saved(), Some(false));
    assert!(s.dirty() && s.folder_failed() && s.take_save_error().is_some());
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), lines(&*gated.fs)), (before.as_str(), 1), "the journal has it");
    gated.set(|g| g.full = false);
    s.fold_now();
    assert_eq!((read(&files).pages[0].name.as_str(), s.dirty()), ("First", false));
}

/// Files another program changed: one the fold writes over, and one only the save of the whole project looks at.
#[test]
fn a_save_beside_the_window_finds_the_files_another_program_changed() {
    for page in [0, 1] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        let files: Fs = gated.fs.clone();
        let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[page].id));
        let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
        files.write(&theirs, old.replace(&format!("\"{}\"", s.prj.pages[page].name), "\"Theirs\"").as_bytes()).unwrap();
        s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
        assert!(s.save_beside());
        s.finish_fold();
        assert_eq!((s.take_saved(), s.foreign.is_some()), (Some(false), page == 0), "{page}");
        assert_eq!(read(&files).pages[page].name, "Theirs", "kept");
        if page == 0 {
            assert!(s.dirty() && !s.save_beside(), "they are read first, where the project may change");
        }
        s.fold_now();
        let read = read(&files);
        assert_eq!((read.pages[page].name.as_str(), read.pages[0].description.as_str(), s.dirty()), ("Theirs", "Ours", false), "{page}");
    }
}

/// A merge of git waits for the fold and the save beside the window. None starts during it, nor after it before the
/// files git changed are read.
#[test]
fn a_merge_of_git_and_the_folds_beside_the_window_never_write_at_once() {
    let (gated, mut s) = gated();
    let files: Fs = gated.fs.clone();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s) && s.save_beside());
    let opener = std::thread::spawn({
        let gated = gated.clone();
        move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            gated.open();
        }
    });
    let hold = s.hold_for_merge().unwrap();
    opener.join().unwrap();
    assert!(!s.is_folding() && read(&files).pages[0].name == "First", "both are over");

    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[1].id));
    let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
    let merged = old.replace(&format!("\"{}\"", s.prj.pages[1].name), "\"Theirs\"");
    assert_ne!(merged, old);
    s.edit(Origin::Editor, "describe_page", |p| p.pages[1].description = "Ours".into());
    assert!(!s.save_beside() && !s.is_folding());
    files.write(&theirs, merged.as_bytes()).unwrap();
    drop(hold);
    assert!(!s.save_beside());
    s.commit(true);
    assert!(!s.is_folding());
    assert_eq!(files.read(&theirs).unwrap(), merged.as_bytes(), "not written before it is read");

    s.serve_clients(true);
    s.finish_fold();
    let both = |p: &Project| (p.pages[1].name.clone(), p.pages[1].description.clone());
    assert_eq!((both(&read(&files)), s.dirty()), (("Theirs".to_string(), "Ours".to_string()), false));
    assert_eq!(both(&s.prj), both(&read(&files)));
    rename_page(&mut s, 0, "Next");
    s.finish_fold();
    assert_eq!(names(&read(&files)), ["Next", "Theirs"], "beside the window again");
}

/// The files of another program are read in with nothing open: a Save over them ends the open edit
/// first, so that none of the changes made here counts as written without being so.
#[test]
fn a_save_over_changed_files_ends_the_open_edit() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let files: Fs = gated.fs.clone();
    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
    let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
    files.write(&theirs, old.replace(&format!("\"{}\"", s.prj.pages[0].name), "\"Theirs\"").as_bytes()).unwrap();
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    let op = TypedOp::set(&s.prj, s.prj.pages[1].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    s.fold_now();
    assert!(!s.has_open_ops() && s.foreign.is_none() && !s.dirty());
    let read = read(&files);
    assert_eq!((names(&read), read.pages[0].description.as_str()), (["Theirs", "Typed"], "Ours"));
}

/// The program ends at every change a save makes, with an edit made while it was written.
#[test]
fn a_kill_at_any_change_of_a_save_beside_the_window_loses_nothing() {
    for changes in 0.. {
        let (gated, mut s) = gated();
        rarely(&mut s);
        rename_page(&mut s, 0, "First");
        gated.set(|g| g.pass = Some(changes));
        assert!(s.save_beside());
        let stopped = gated.stopped(&s);
        rename_page(&mut s, 1, "Second");
        gated.set(|g| (g.killed, g.pass) = (true, None));
        s.wait_folded();
        std::mem::forget(s);
        let s = open(gated.fs.clone());
        assert_eq!(names(&s.prj), ["First", "Second"], "killed after {changes} changes");
        assert!(s.replay_conflicts().is_empty(), "{changes}");
        if !stopped {
            assert!(changes > 4, "the save made changes");
            return;
        }
    }
}

#[test]
fn a_save_is_left_to_the_caller_where_it_cannot_run_beside_the_window() {
    let (_, mut s) = gated();
    rarely(&mut s);
    s.set_runner(None);
    assert!(!s.save_beside(), "no runner");
    s.set_runner(Some(threads()));
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    assert!(!s.save_beside(), "an edit is open");
    s.commit(true);
    assert!(s.save_beside());
    let file = s.file_name.take();
    s.finish_fold();
    assert!(!s.save_beside(), "no folder of its own");
    s.file_name = file;
}

/// The state of the app is stored without waiting for a fold: the journal has the edits, and the next
/// open replays them.
#[test]
fn keeping_the_edits_for_the_next_start_waits_for_no_fold() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    s.keep_committed();
    assert!(s.is_folding() && s.dirty() && !s.needs_copy());
    gated.set(|g| (g.killed, g.pass) = (true, None));
    s.wait_folded();
    std::mem::forget(s);
    assert_eq!(names(&open(gated.fs.clone()).prj), ["First", "Second"]);
}

#[test]
fn edits_the_journal_does_not_have_are_folded_before_the_next_start() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    // Without a runner the edits are folded, as before.
    s.set_runner(None);
    rename_page(&mut s, 0, "First");
    s.keep_committed();
    assert!(!s.dirty());
    s.set_runner(Some(threads()));
    rename_page(&mut s, 0, "Second");
    s.unfolded_since = Some(0);
    s.keep_committed();
    assert!(!s.dirty(), "a change without a line");
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "Third");
    s.fold_beside();
    s.finish_fold();
    assert!(s.folder_failed() && s.needs_copy(), "the folds fail");
    gated.set(|g| g.full = false);
    s.mark_unsaved();
    assert!(s.needs_copy(), "restored with unsaved changes");
}
