use super::*;
use crate::session::folding::{gated, lines, manifest, names, open, rarely, rename_page, root, threads, Gated};
use openecraft_core::engine::{Origin, PropRef, Value};
use openecraft_core::fsys::MemoryFs;
use openecraft_core::sample::demo_project;

fn target() -> PathBuf {
    root().join("copy").join("copy.oecproj")
}

fn load(fs: &Fs, manifest: &Path) -> Project {
    ProjectFolderStore::open_in(fs, manifest).unwrap().load().unwrap().project
}

fn opened(fs: &Fs, manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.replace_in(Some(fs.clone()), load(fs, manifest), Some(manifest.display().to_string()), None);
    s
}

fn save_as(s: &mut Session) -> bool {
    s.save_as_beside(&target().display().to_string())
}

/// The files in `dir` and its folders.
fn files(fs: &dyn FileSystem, dir: &Path) -> Vec<PathBuf> {
    fs.list(dir).unwrap().into_iter().flat_map(|e| if e.stat.is_dir { files(fs, &e.path) } else { vec![e.path] }).collect()
}

/// The files are written and the job that gives the manifest its name is over; the project has yet to move.
fn named(s: &mut Session) {
    s.wait_folded();
    s.take_folded();
    if let Some(naming) = &s.naming {
        naming.job.wait();
    }
}

fn is_there(gated: &Gated) -> bool {
    gated.fs.is_file(&target())
}

#[test]
fn the_window_goes_on_while_the_new_folder_is_written_and_the_edits_go_there_too() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let id = s.prj.info.id.clone();
    rename_page(&mut s, 0, "First");
    s.fold_now();
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s));
    assert!(gated.stopped(&s) && s.is_saving() && s.is_folding() && s.dirty());
    assert!(s.take_saved_as().is_none() && s.saving_to() == Some(target().as_path()));
    assert!(s.has_folder_of(&target()) && s.has_folder_of(&manifest()), "no other window opens either");
    assert!(!save_as(&mut s) && s.hold_files().is_err(), "one at a time");
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    assert_eq!((s.file_name.as_deref(), s.prj.info.id.as_str(), lines(&*gated.fs)), (manifest().to_str(), id.as_str(), 1), "still in the folder before, whose journal has the edit");
    gated.open();
    named(&mut s);
    s.commit(true);
    assert_eq!(s.take_saved_as(), Some(Ok(target().display().to_string())));
    assert_eq!((s.take_saved_as(), s.saving_to(), s.file_name.as_deref()), (None, None, target().to_str()));
    let files: Fs = gated.fs.clone();
    s.finish_fold();
    assert!(!s.dirty() && !s.is_folding());
    let copy = load(&files, &target());
    assert_eq!((names(&copy), &copy.info.id), (["First", "Second"], &s.prj.info.id));
    assert_ne!(copy.info.id, id);
    rename_page(&mut s, 1, "Third");
    s.fold_now();
    s.undo();
    s.undo();
    s.fold_now();
    drop(s);
    let copy = load(&files, &target());
    let before = opened(&files, &manifest());
    assert_eq!((copy.pages[0].name.as_str(), before.prj.info.id.as_str()), ("First", id.as_str()));
    assert_eq!(copy.pages[1].name, demo_project().pages[1].name, "the undo steps moved along");
    assert_eq!(names(&before.prj), ["First", "Second"], "what was edited before the move is in the folder before too");
}

#[test]
fn the_files_of_a_save_as_are_on_the_disk_before_the_manifest_gets_its_name() {
    use openecraft_core::fsys::{unflushed, Call};
    let memory = Arc::new(MemoryFs::logged());
    let fs: Fs = memory.clone();
    ProjectFolderStore::create_in(&fs, &manifest(), &demo_project()).unwrap();
    let mut s = opened(&fs, &manifest());
    s.set_runner(Some(threads()));
    memory.calls();
    assert!(save_as(&mut s) && s.finish_save_as());
    let calls = memory.calls();
    let copy = |calls: &[Call]| -> Vec<PathBuf> { unflushed(calls).into_iter().filter(|path| path.starts_with(target().parent().unwrap())).collect() };
    let placed = calls.iter().position(|call| matches!(call, Call::Rename(_, to) if *to == target())).expect("its name comes last");
    assert_eq!(copy(&calls[..placed]), Vec::<PathBuf>::new(), "every file and folder before the name");
    let written = calls[..placed].iter().filter(|call| matches!(call, Call::Create(path) if path.starts_with(target().parent().unwrap().join("pages")))).count();
    assert!(written >= demo_project().pages.len());
    let flushed = calls[placed..].iter().any(|call| *call == Call::Flush(target().parent().unwrap().to_path_buf()));
    assert!(flushed, "then the name");
}

#[test]
fn a_project_without_a_folder_gets_its_first_one_beside_the_window() {
    let gated = Gated::new(MemoryFs::shared());
    let mut project = demo_project();
    project.info.id = "of its own".into();
    let mut s = Session::new(project, None);
    s.fs = Some(gated.clone());
    s.set_runner(Some(threads()));
    gated.set(|g| g.pass = Some(1));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 0, "First");
    s.keep_committed();
    assert!(s.is_saving() && s.needs_copy(), "storing the state of the app does not wait");
    gated.open();
    s.finish_save_as();
    assert_eq!(s.take_saved_as(), Some(Ok(target().display().to_string())));
    let files: Fs = gated.fs.clone();
    let copy = load(&files, &target());
    assert_eq!((copy.pages[0].name.as_str(), copy.info.id.as_str(), s.dirty()), ("First", "of its own", false));
}

#[test]
fn a_new_folder_that_cannot_be_written_leaves_the_project_where_it_was() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let id = s.prj.info.id.clone();
    gated.set(|g| g.pass = Some(6));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 0, "First");
    // The disk is full for this write only: what was written can be removed.
    let before = gated.fs.list(target().parent().unwrap()).unwrap().len();
    assert!(before > 0);
    gated.set(|g| (g.fail_once, g.pass) = (true, None));
    s.finish_fold();
    assert!(matches!(s.take_saved_as(), Some(Err(_))));
    assert_eq!((s.file_name.as_deref(), s.prj.info.id.as_str(), s.saving_to()), (manifest().to_str(), id.as_str(), None));
    assert!(!gated.fs.exists(target().parent().unwrap()), "nothing is left");
    s.fold_now();
    assert!(!s.dirty());
    assert!(save_as(&mut s), "tried again at the same place");
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))));
    let files: Fs = gated.fs.clone();
    assert_eq!((load(&files, &manifest()).pages[0].name.as_str(), load(&files, &target()).pages[0].name.as_str()), ("First", "First"));
}

/// The program ends at every change the job and the fold after it make, with an edit made meanwhile.
#[test]
fn a_kill_at_any_change_of_a_save_as_loses_nothing() {
    for changes in 0.. {
        let (gated, mut s) = gated();
        rarely(&mut s);
        rename_page(&mut s, 0, "First");
        gated.set(|g| g.pass = Some(changes));
        assert!(save_as(&mut s));
        let stopped = gated.stopped(&s);
        rename_page(&mut s, 1, "Second");
        gated.set(|g| (g.killed, g.pass) = (true, None));
        s.wait_folded();
        std::mem::forget(s);
        let files: Fs = gated.fs.clone();
        assert_eq!(names(&open(files.clone()).prj), ["First", "Second"], "killed after {changes} changes");
        if is_there(&gated) {
            assert_eq!(load(&files, &target()).pages[0].name, "First", "a folder with a manifest is whole, {changes}");
        }
        if !stopped {
            assert!(changes > 10, "the job made changes");
            return;
        }
    }
}

/// Killed after the move, before the new folder has the edits in its files: its journal has them.
#[test]
fn a_kill_after_the_move_finds_the_edits_in_the_journal_of_the_new_folder() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 0, "First");
    gated.open();
    named(&mut s);
    gated.set(|g| g.pass = Some(0));
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && gated.stopped(&s), "the fold into the new folder");
    s.journal.as_mut().unwrap().flush().unwrap();
    gated.set(|g| (g.killed, g.pass) = (true, None));
    s.wait_folded();
    std::mem::forget(s);
    let files: Fs = gated.fs.clone();
    assert_eq!(opened(&files, &target()).prj.pages[0].name, "First");
    assert_eq!(opened(&files, &manifest()).prj.pages[0].name, "First");
}

#[test]
fn the_project_moves_once_the_edit_is_over_and_closing_waits() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s) && gated.stopped(&s));
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    gated.open();
    s.wait_folded();
    s.take_folded();
    assert!(s.is_saving() && s.has_open_ops(), "not under the hands of the user");
    assert!(!is_there(&gated), "no program opens the folder before the project is there");
    s.replace(Project::default(), None, None);
    assert_eq!(s.take_saved_as(), Some(Ok(target().display().to_string())), "another project was opened");
    let files: Fs = gated.fs.clone();
    assert_eq!(load(&files, &target()).pages[0].name, "Typed");
    // Closed while it is written.
    let mut s = open(files.clone());
    s.replace_in(Some(gated.clone()), load(&files, &target()), Some(target().display().to_string()), None);
    let last = root().join("last").join("last.oecproj");
    assert!(s.save_as_beside(last.to_str().unwrap()));
    rename_page(&mut s, 1, "Second");
    drop(s);
    assert_eq!(names(&load(&files, &last)), ["Typed", "Second"]);
}

#[test]
fn a_save_as_is_left_to_the_caller_where_it_cannot_run_beside_the_window() {
    let (_, mut s) = gated();
    rarely(&mut s);
    assert!(!s.save_as_beside(root().join("copy.oec").to_str().unwrap()) && !s.save_as_beside(manifest().to_str().unwrap()), "a file, its own folder");
    s.set_runner(None);
    assert!(!save_as(&mut s), "no runner");
    assert!(!s.save_file_beside(root().join("copy.oec").to_str().unwrap(), Box::new(|_, _, _| panic!("not written"))));
}

#[test]
fn a_save_as_into_a_folder_with_other_files_tells_why_not() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let full = root().join("full");
    gated.fs.create_dir_all(&full).unwrap();
    gated.fs.write(&full.join("other.txt"), b"x").unwrap();
    assert!(s.save_as_beside(full.join("full.oecproj").to_str().unwrap()));
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Err(_))) && s.file_name.as_deref() == manifest().to_str());
    assert_eq!(files(&*gated.fs, &full), [full.join("other.txt")]);
}

#[test]
fn an_edit_still_open_goes_along_with_a_save_as() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    assert!(save_as(&mut s) && !s.has_open_ops());
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))));
    assert_eq!(names(&load(&gated.fs, &target()))[0], "Typed");
}

/// The folder of [`target`] with another project, and its ID.
fn occupied(gated: &Arc<Gated>) -> String {
    let fs: Fs = gated.clone();
    let mut other = demo_project();
    other.info.id = "the other".into();
    other.pages[0].name = "Other".into();
    ProjectFolderStore::create_in(&fs, &target(), &other).unwrap();
    load(&fs, &target()).info.id
}

#[test]
fn a_project_is_saved_over_another_one_beside_the_window() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let there = occupied(&gated);
    rename_page(&mut s, 0, "First");
    s.fold_now();
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    assert_eq!(load(&gated.fs, &target()).pages[0].name, "Other");
    gated.open();
    named(&mut s);
    s.commit(true);
    assert_eq!(s.take_saved_as(), Some(Ok(target().display().to_string())));
    s.finish_fold();
    assert!(!s.dirty() && s.foreign.is_none());
    assert_eq!(s.prj.info.id, there, "the ID of the folder stays");
    drop(s);
    let file = target().with_file_name("pages").join(format!("{}.json", demo_project().pages[1].id));
    assert!(String::from_utf8(gated.fs.read(&file).unwrap()).unwrap().contains("\"Second\""), "in the file itself");
    let copy = load(&gated.fs, &target());
    assert_eq!((names(&copy), &copy.info.id), (["First", "Second"], &there));
    // The folder before has the edit made meanwhile in its journal.
    assert_eq!(names(&opened(&gated.fs, &manifest()).prj), ["First", "Second"]);
}

/// The user gave up the project as it was: the job looks at it once more, however late it starts.
#[test]
fn a_project_the_last_look_refuses_is_not_written_over() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    occupied(&gated);
    let path = target().display().to_string();
    assert!(s.save_as_beside_if(&path, Some(Box::new(|| Err("changed".into())))));
    s.finish_save_as();
    assert_eq!(s.take_saved_as(), Some(Err("changed".into())));
    assert_eq!((load(&gated.fs, &target()).pages[0].name.as_str(), s.file_name.as_deref()), ("Other", manifest().to_str()));
    assert!(s.save_as_beside_if(&path, Some(Box::new(|| Ok(())))));
    s.finish_save_as();
    assert_eq!(s.take_saved_as(), Some(Ok(path)));
}

/// The program ends at every change the job makes: the folder has the one project or the other.
#[test]
fn a_kill_at_any_change_of_a_save_over_a_project_leaves_one_of_them_whole() {
    let whole = |p: &Project| (p.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), p.pages.iter().map(|p| p.symbols.len()).collect::<Vec<_>>());
    for changes in 0.. {
        let (gated, mut s) = gated();
        rarely(&mut s);
        occupied(&gated);
        let before = whole(&load(&gated.fs, &target()));
        rename_page(&mut s, 0, "First");
        s.fold_now();
        let ours = whole(&s.prj);
        gated.set(|g| g.pass = Some(changes));
        assert!(save_as(&mut s));
        let stopped = gated.stopped(&s);
        rename_page(&mut s, 1, "Second");
        s.commit(true);
        // The job was over before: the project moved, and the journal there has the edit.
        let after = whole(&s.prj);
        gated.set(|g| (g.killed, g.pass) = (true, None));
        s.wait_folded();
        std::mem::forget(s);
        let files: Fs = gated.fs.clone();
        assert_eq!(names(&open(files.clone()).prj), ["First", "Second"], "killed after {changes} changes");
        let left = whole(&opened(&files, &target()).prj);
        assert!(left == before || left == ours || !stopped && left == after, "killed after {changes} changes: {left:?}");
        if !stopped {
            assert!(changes > 3 && left != before);
            return;
        }
    }
}

/// An open edit keeps the project where it is; another program opens the folder saved over meanwhile.
#[test]
fn what_another_program_changed_in_the_folder_saved_over_stays() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    occupied(&gated);
    assert!(save_as(&mut s));
    s.wait_folded();
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    s.take_folded();
    assert!(s.is_saving());
    let mut other = opened(&gated.fs, &target());
    rename_page(&mut other, 1, "Theirs");
    other.fold_now();
    drop(other);
    s.commit(true);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))));
    s.serve_clients(true);
    s.fold_now();
    assert_eq!(names(&s.prj), ["Typed", "Theirs"]);
    assert_eq!(names(&load(&gated.fs, &target())), ["Typed", "Theirs"]);
}

#[test]
fn a_branch_is_saved_as_a_project_beside_the_window_and_kept() {
    for over in [false, true] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        if over {
            occupied(&gated);
        }
        s.create_branch("variant").unwrap();
        s.enter_branch("variant").unwrap();
        rename_page(&mut s, 0, "First");
        s.commit(true);
        assert!(save_as(&mut s));
        rename_page(&mut s, 1, "Second");
        s.commit(true);
        assert!(s.finish_save_as());
        assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.branch_name().is_none());
        assert_eq!(s.file_name.as_deref(), target().to_str());
        s.fold_now();
        drop(s);
        assert_eq!(names(&load(&gated.fs, &target())), ["First", "Second"], "{over}");
        assert_eq!(names(&load(&gated.fs, &manifest())), names(&demo_project()), "the project waits without it");
        let mut s = open(gated.fs.clone());
        s.enter_branch("variant").unwrap();
        assert_eq!(names(&s.prj), ["First", "Second"], "the branch has every step");
    }
}

/// Writes a project as the text of a file on `fs`, as the front end does.
fn write_to(fs: &Arc<Gated>) -> WriteFile {
    let fs = fs.clone();
    Box::new(move |path, prj, _| {
        let beside = path.with_extension("tmp");
        fs.write(&beside, prj.checked_json()?.as_bytes()).and_then(|_| fs.rename(&beside, path)).map(|_| (0, None)).map_err(|e| e.to_string())
    })
}

fn in_file(gated: &Gated, path: &str) -> Project {
    serde_json::from_slice(&gated.fs.read(Path::new(path)).unwrap()).unwrap()
}

#[test]
fn a_file_is_written_beside_the_window_and_the_edits_since_stay_unsaved() {
    let file = root().join("plant.oec").display().to_string();
    let file = file.as_str();
    let (gated, mut s) = gated();
    rarely(&mut s);
    let id = s.prj.info.id.clone();
    rename_page(&mut s, 0, "First");
    s.fold_now();
    gated.set(|g| g.pass = Some(0));
    assert!(s.save_file_beside(file, write_to(&gated)) && gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    gated.open();
    s.finish_save_as();
    assert_eq!((s.take_saved_as(), s.file_name.as_deref(), s.dirty()), (Some(Ok(file.into())), Some(file), true));
    assert!(s.journal.is_none() && s.prj.info.id != id, "a project of its own");
    assert_eq!((names(&in_file(&gated, file)), &in_file(&gated, file).info.id), (["First", demo_project().pages[1].name.as_str()], &s.prj.info.id));
    // The folder before has the edit made meanwhile in its journal.
    assert_eq!(names(&opened(&gated.fs, &manifest()).prj), ["First", "Second"]);
    // Save: the same file, and the state it has is known.
    let of_the_file = s.prj.info.id.clone();
    gated.set(|g| g.pass = Some(0));
    assert!(s.save_file_beside(file, write_to(&gated)) && gated.stopped(&s));
    rename_page(&mut s, 0, "Third");
    s.commit(true);
    gated.open();
    s.finish_save_as();
    assert_eq!((s.take_saved_as(), s.dirty(), &s.prj.info.id), (Some(Ok(file.into())), true, &of_the_file));
    assert_eq!(names(&in_file(&gated, file)), ["First", "Second"]);
    s.undo();
    s.commit(true);
    assert!(!s.dirty(), "as the file has it");
}

/// The stamps of a save that is recorded and not finished: the next access finishes it, and what is edited since is no
/// change by both.
#[test]
fn a_split_project_whose_save_ended_with_an_error_is_saved_the_next_time() {
    use openecraft_core::store::FolderStore;
    let dir = std::env::temp_dir().join(format!("openecraft-session-split-error-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let index = dir.join("plant.oecp");
    FolderStore::create(&index, &demo_project()).unwrap();
    let (loaded, tracked) = FolderStore::read(&index).unwrap();
    let mut s = Session::new(Project::default(), None);
    s.replace(loaded.project, Some(index.display().to_string()), Some(tracked));
    s.set_runner(Some(threads()));
    let save = |s: &mut Session, fails: bool| {
        let write: WriteFile = Box::new(move |path, prj, known| {
            let saved = FolderStore::save_to(path, prj, &mut known.tracked)?;
            if fails { Err("another program has a file".into()) } else { Ok((saved.foreign, None)) }
        });
        assert!(s.save_file_beside(index.to_str().unwrap(), write));
        s.finish_save_as();
        s.take_saved_as().unwrap()
    };
    rename_page(&mut s, 0, "First");
    assert!(save(&mut s, true).is_err() && s.dirty());
    rename_page(&mut s, 0, "Second");
    assert!(save(&mut s, false).is_ok() && s.saved_as_kept() == 0 && !s.dirty());
    assert_eq!(FolderStore::read(&index).unwrap().0.project.pages[0].name, "Second");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_cannot_be_written_stays_as_it_was_at_every_change() {
    let file = root().join("plant.oec").display().to_string();
    let file = file.as_str();
    for changes in 0..2 {
        let (gated, _) = gated();
        let mut s = Session::new(demo_project(), Some(file.into()));
        s.set_runner(Some(threads()));
        gated.fs.write(Path::new(file), demo_project().checked_json().unwrap().as_bytes()).unwrap();
        rename_page(&mut s, 0, "First");
        gated.set(|g| g.pass = Some(changes));
        assert!(s.save_file_beside(file, write_to(&gated)) && gated.stopped(&s));
        gated.set(|g| (g.full, g.pass) = (true, None));
        s.finish_save_as();
        assert!(matches!(s.take_saved_as(), Some(Err(_))) && s.dirty() && s.file_name.as_deref() == Some(file));
        assert_eq!(names(&in_file(&gated, file)), names(&demo_project()));
        gated.set(|g| g.full = false);
        assert!(s.save_file_beside(file, write_to(&gated)));
        s.finish_save_as();
        assert!(matches!(s.take_saved_as(), Some(Ok(_))) && !s.dirty());
        assert_eq!(in_file(&gated, file).pages[0].name, "First");
    }
}

/// The share does not answer for a moment, so that nobody can tell what is in the folder.
#[test]
fn a_project_that_is_there_already_outlives_a_save_as_to_its_folder() {
    let (gated, s) = gated();
    let fs: Fs = gated.clone();
    let dir = target().parent().unwrap().to_path_buf();
    ProjectFolderStore::create_in(&fs, &target(), &demo_project()).unwrap();
    let there = gated.fs.list(&dir).unwrap().len();
    gated.set(|g| g.unlisted = Some(dir.clone()));
    let write = || write_new(&Arc::new(NewFolder::new(fs.clone(), &target())), &target(), &s.prj.project);
    assert!(write().is_err());
    gated.set(|g| g.unlisted = None);
    assert!(write().is_err());
    // Without the look into the folder: nothing of others is written over.
    let folder = NewFolder::new(fs.clone(), &target());
    let index = dir.join("project.json");
    let before = gated.fs.read(&index).unwrap();
    assert!(folder.write(&index, b"x").is_err() && folder.write_atomic(&index, b"x").is_err() && folder.remove_file(&index).is_err());
    // The file beside it that was to take its place.
    folder.clear();
    assert_eq!(gated.fs.read(&index).unwrap(), before);
    assert_eq!(gated.fs.list(&dir).unwrap().len(), there);
    assert_eq!(names(&load(&gated.fs, &target())), names(&demo_project()));
}

#[test]
fn a_save_as_that_fails_removes_only_the_files_it_wrote() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let dir = target().parent().unwrap().to_path_buf();
    gated.fs.create_dir_all(&dir).unwrap();
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s));
    // One of the job's own in a folder, which a sync client writes over.
    let replaced = loop {
        assert!(gated.stopped(&s), "no file in a folder: {:?}", files(&*gated.fs, &dir));
        if let Some(file) = files(&*gated.fs, &dir).into_iter().find(|f| f.parent() != Some(&dir) && f.extension().is_none_or(|e| e != "tmp")) {
            break file;
        }
        gated.set(|g| g.pass = Some(1));
    };
    let theirs = [dir.join("notes.txt"), replaced.with_file_name("notes.txt")];
    for path in theirs.iter().chain([&replaced]) {
        gated.fs.write(path, b"theirs").unwrap();
    }
    gated.set(|g| (g.fail_once, g.pass) = (true, None));
    s.finish_fold();
    assert!(matches!(s.take_saved_as(), Some(Err(_))));
    for path in theirs.iter().chain([&replaced]) {
        assert_eq!(gated.fs.read(path).unwrap(), b"theirs", "{}", path.display());
    }
    let left = files(&*gated.fs, &dir);
    assert_eq!(left.len(), 3, "{left:?}");
}

#[test]
fn a_project_put_there_before_the_move_is_not_written_over() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.serving = true;
    assert!(save_as(&mut s));
    s.wait_folded();
    gated.fs.write(&target(), b"theirs").unwrap();
    s.serving = false;
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Err(_))) && s.file_name.as_deref() == manifest().to_str());
    assert_eq!(gated.fs.read(&target()).unwrap(), b"theirs");
    let start = std::time::Instant::now();
    while gated.fs.list(target().parent().unwrap()).unwrap().len() > 1 {
        assert!(start.elapsed() < Duration::from_secs(20), "the job's files go");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(gated.fs.read(&target()).unwrap(), b"theirs");
}

/// Another program changed the page edited here in the folder of before.
#[test]
fn the_new_folder_has_what_another_program_changed_in_the_folder_before() {
    for (at_once, readable) in [(false, true), (true, true), (true, false)] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        let files: Fs = gated.fs.clone();
        let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
        let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
        let new = if readable { old.replace(&format!("\"{}\"", s.prj.pages[0].name), "\"Theirs\"") } else { "{".into() };
        assert_ne!(old, new);
        files.write(&theirs, new.as_bytes()).unwrap();
        s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
        s.commit(true);
        assert!(save_as(&mut s));
        if !at_once {
            s.wait_folded();
            s.commit(true);
            assert!(s.foreign.is_some() && s.is_saving() && s.folding.is_none(), "waits for the files");
            s.serve_clients(true);
            assert!(s.foreign.is_none() && s.folding.is_some());
        }
        s.finish_save_as();
        if !readable {
            assert!(matches!(s.take_saved_as(), Some(Err(_))) && !gated.fs.exists(target().parent().unwrap()));
            assert_eq!((s.file_name.as_deref(), s.prj.pages[0].description.as_str()), (manifest().to_str(), "Ours"));
            continue;
        }
        assert!(matches!(s.take_saved_as(), Some(Ok(_))));
        for page in [&load(&files, &target()).pages[0], &s.prj.pages[0]] {
            assert_eq!((page.name.as_str(), page.description.as_str()), ("Theirs", "Ours"), "{at_once}");
        }
    }
}

/// The log of the history dropped the first steps made during the job; the program ends before the fold after the move.
#[test]
fn the_journal_of_the_new_folder_has_every_step_of_a_long_save_as() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.history.set_limit(2);
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    for i in 0..20 {
        rename_page(&mut s, 0, &format!("First {i}"));
        s.commit(true);
    }
    assert!(s.history.log().entries()[0].seq > 2, "the first ones are gone");
    gated.open();
    named(&mut s);
    gated.set(|g| g.pass = Some(0));
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && gated.stopped(&s));
    s.journal.as_mut().unwrap().flush().unwrap();
    gated.set(|g| (g.killed, g.pass) = (true, None));
    s.wait_folded();
    std::mem::forget(s);
    assert_eq!(names(&opened(&gated.fs.clone(), &target()).prj), ["First 19", "Second"]);
}

fn aside() -> PathBuf {
    PathBuf::from(format!("{}{}", target().display(), layout::SAVING))
}

/// A session whose Save as is written while `gate` keeps the manifest from its name, tried for `patience`.
fn unnamed(patience: Duration, gate: impl FnOnce(&mut crate::session::folding::Gate)) -> (Arc<Gated>, Session) {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.save_as_patience = Some(patience);
    gated.set(gate);
    assert!(save_as(&mut s));
    s.wait_folded();
    s.commit(true);
    (gated, s)
}

const LONG: Duration = Duration::from_secs(60);

/// A share that does not answer: the call is made beside the window, which goes on in the folder of before; what needs
/// the files there does not give up the copy.
#[test]
fn a_share_that_does_not_answer_holds_neither_the_window_nor_ends_the_save_as() {
    let start = std::time::Instant::now();
    let (gated, mut s) = unnamed(LONG, |g| g.frozen = true);
    rename_page(&mut s, 0, "First");
    s.commit(true);
    for _ in 0..3 {
        s.finish_fold();
    }
    s.fold_now();
    assert!(start.elapsed() < openecraft_base::timing::limit(Duration::from_secs(4)), "{:?}", start.elapsed());
    assert!(s.is_saving() && s.take_saved_as().is_none() && s.file_name.as_deref() == manifest().to_str());
    assert_eq!(load(&gated.fs, &manifest()).pages[0].name, "First", "the folder of before is written as ever");
    assert!(s.fold_due_in().is_none_or(|wait| !wait.is_zero()), "no frame after frame");
    gated.set(|g| g.frozen = false);
    assert!(s.finish_save_as());
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert_eq!(load(&gated.fs, &target()).pages[0].name, "First");
}

/// A sync client or a virus scanner looks at the new files.
#[test]
fn a_save_as_waits_for_a_program_that_holds_the_manifest() {
    let (gated, mut s) = unnamed(LONG, |g| g.held = Some(aside()));
    s.finish_fold();
    assert!(gated.fs.is_file(&aside()) && s.is_saving() && s.take_saved_as().is_none(), "the copy stays");
    gated.set(|g| g.held = None);
    named(&mut s);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert!(!gated.fs.exists(&aside()));
}

#[test]
fn a_manifest_held_for_good_ends_the_save_as_with_the_error() {
    let (gated, mut s) = unnamed(Duration::from_millis(600), |g| g.held = Some(aside()));
    named(&mut s);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Err(_))) && !s.is_saving());
    assert_eq!(s.file_name.as_deref(), manifest().to_str());
    is_cleared(&gated);
}

/// What the program knew of the files it removed again does not keep the next Save as from writing them.
#[test]
fn a_save_as_to_the_folder_of_one_that_failed_writes_every_file() {
    let (gated, mut s) = unnamed(Duration::from_millis(600), |g| g.held = Some(aside()));
    named(&mut s);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Err(_))));
    is_cleared(&gated);
    gated.set(|g| g.held = None);
    s.save_as_patience = Some(LONG);
    assert!(save_as(&mut s));
    assert!(s.finish_save_as() && matches!(s.take_saved_as(), Some(Ok(_))));
    assert!(gated.fs.is_file(&target().with_file_name("journal").join("folded.json")));
}

/// Nobody waits for the job that removes the files.
fn is_cleared(gated: &Gated) {
    let start = std::time::Instant::now();
    while gated.fs.exists(target().parent().unwrap()) {
        assert!(start.elapsed() < Duration::from_secs(20), "nothing is left");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The share is dead by the time the files are to be removed.
#[test]
fn the_error_of_a_save_as_does_not_wait_until_its_files_are_removed() {
    let (gated, mut s) = unnamed(Duration::from_millis(800), |g| g.held = Some(aside()));
    gated.set(|g| g.stuck = true);
    assert!(s.finish_save_as() && !s.is_saving(), "the window may close");
    assert!(matches!(s.take_saved_as(), Some(Err(_))) && gated.fs.is_file(&aside()));
    gated.set(|g| g.stuck = false);
    is_cleared(&gated);
    // Out of reach: not asked for every file.
    let gated = Gated::new(MemoryFs::shared());
    let folder = Arc::new(NewFolder::new(gated.clone(), &target()));
    write_new(&folder, &target(), &demo_project()).unwrap();
    gated.set(|g| g.lost = Some(0));
    folder.clear();
    assert_eq!(gated.reads_lost(), Some(1));
}

/// The files of the folder of before cannot be read once the copy has its name.
#[test]
fn a_copy_left_without_the_changes_of_another_program_is_named() {
    let (gated, mut s) = unnamed(LONG, |g| g.frozen = true);
    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
    gated.fs.write(&theirs, b"{").unwrap();
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    s.commit(true);
    s.fold_now();
    assert!(s.foreign.is_some() && s.is_saving());
    gated.set(|g| g.frozen = false);
    assert!(s.finish_save_as() && is_there(&gated));
    let why = s.take_saved_as().unwrap().unwrap_err();
    assert!(why.contains(&target().display().to_string()) && why.contains("stays where it was"), "{why}");
    assert_eq!((s.file_name.as_deref(), s.prj.pages[0].description.as_str()), (manifest().to_str(), "Ours"));
}

/// The window waits a few seconds before the project is left, and says when that was not enough.
#[test]
fn leaving_the_project_waits_for_a_manifest_held_but_not_for_good() {
    let (gated, mut s) = unnamed(LONG, |g| g.held = Some(aside()));
    rename_page(&mut s, 0, "First");
    let start = std::time::Instant::now();
    assert!(!s.finish_save_as() && s.is_saving());
    assert!(start.elapsed() >= LEAVING && start.elapsed() < openecraft_base::timing::limit(LEAVING * 2), "{:?}", start.elapsed());
    // Left all the same.
    drop(s);
    assert_eq!(names(&load(&gated.fs, &manifest()))[0], "First");
    gated.set(|g| g.held = None);
}

#[test]
fn a_share_out_of_reach_for_a_moment_does_not_end_the_save_as() {
    let (gated, mut s) = unnamed(LONG, |g| g.unreachable = 2);
    assert!(s.finish_save_as());
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert_eq!(names(&load(&gated.fs, &target())), names(&demo_project()));
}

/// An edit keeps the project where it is once the new folder is a project: another program is faster there.
#[test]
fn what_another_program_changed_in_the_new_folder_before_the_move_stays() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    assert!(save_as(&mut s));
    named(&mut s);
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    s.take_named();
    assert!(s.is_saving() && is_there(&gated));
    let mut other = opened(&gated.fs, &target());
    rename_page(&mut other, 1, "Theirs");
    other.fold_now();
    drop(other);
    s.commit(true);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))));
    s.serve_clients(true);
    s.fold_now();
    assert_eq!(names(&s.prj), ["Typed", "Theirs"]);
    assert_eq!(names(&load(&gated.fs, &target())), ["Typed", "Theirs"]);
}

/// A window that closes waits for the file, which another program holds for a moment only.
#[cfg(windows)]
#[test]
fn closing_waits_for_a_manifest_held_for_a_moment() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("openecraft-session-save-as-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut s = Session::new(demo_project(), None);
    s.set_runner(Some(threads()));
    let copy = dir.join("copy.oecproj");
    s.serving = true;
    assert!(s.save_as_beside(copy.to_str().unwrap()));
    s.wait_folded();
    let file = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join(format!("copy.oecproj{}", layout::SAVING))).unwrap();
    let holder = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(900));
        drop(file);
    });
    s.serving = false;
    assert!(s.finish_save_as());
    holder.join().unwrap();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && copy.is_file());
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_manifest_renamed_without_an_answer_of_the_share_is_a_success() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.serving = true;
    assert!(save_as(&mut s));
    s.wait_folded();
    s.serving = false;
    gated.set(|g| g.unanswered = true);
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert_eq!(names(&load(&gated.fs, &target())), names(&demo_project()));
}

/// The program ends before the move: the files it wrote are no project, and the next Save as says what they are.
#[test]
fn the_rest_of_a_save_as_is_named_when_its_folder_is_chosen_again() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.serving = true;
    assert!(save_as(&mut s));
    s.wait_folded();
    std::mem::forget(s);
    let mut s = open(gated.fs.clone());
    assert!(!is_there(&gated) && save_as(&mut s));
    s.finish_save_as();
    let why = s.take_saved_as().unwrap().unwrap_err();
    assert!(why.contains("did not finish"), "{why}");
}

/// Writes a project file as the editor does: compared with what this program knows of it, `before` between the two looks.
fn compared(overwrite: bool, before: impl FnOnce() + Send + 'static) -> WriteFile {
    Box::new(move |path, prj, known| {
        let before = || {
            before();
            Ok(())
        };
        let written = openecraft_core::seen_file::write(path, prj.checked_json()?.as_bytes(), known.seen.as_ref(), overwrite, before)?;
        let note = written.note();
        known.seen = Some(written.seen);
        Ok((0, note))
    })
}

/// A project in a file on the disk, opened and edited, and what another program writes to the file.
fn on_disk(name: &str) -> (Session, PathBuf, Vec<u8>) {
    let dir = std::env::temp_dir().join(format!("openecraft-session-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plant.oec");
    let ours = demo_project().checked_json().unwrap();
    std::fs::write(&file, &ours).unwrap();
    let mut s = Session::new(demo_project(), Some(file.display().to_string()));
    s.seen_file = Some(SeenFile::of(&file, ours.as_bytes()));
    s.set_runner(Some(threads()));
    rename_page(&mut s, 0, "Ours");
    let mut theirs = demo_project();
    theirs.pages[0].name = "Theirs".into();
    (s, file, theirs.checked_json().unwrap().into_bytes())
}

/// Changed before the save or while it is written: the job finds it, the window learns of what kind the error is.
#[test]
fn a_file_another_program_changed_is_not_written_by_the_job() {
    for between in [false, true] {
        let (mut s, file, theirs) = on_disk(&format!("changed-{between}"));
        let seen = s.seen_file.clone();
        let change = {
            let (file, theirs) = (file.clone(), theirs.clone());
            move || std::fs::write(file, theirs).unwrap()
        };
        let write = if between {
            compared(false, change)
        } else {
            change();
            compared(false, || {})
        };
        assert!(s.save_file_beside(file.to_str().unwrap(), write));
        s.finish_save_as();
        assert!(s.save_untold() && matches!(s.take_saved_as(), Some(Err(_))));
        assert!(s.take_file_changed() && !s.take_file_changed() && s.dirty() && s.seen_file == seen);
        assert_eq!(std::fs::read(&file).unwrap(), theirs);
        // Another error of the same file is no question.
        assert!(s.save_file_beside(file.to_str().unwrap(), Box::new(|_, _, _| Err("disk full".into()))));
        s.finish_save_as();
        assert!(matches!(s.take_saved_as(), Some(Err(_))) && !s.take_file_changed());
        // Written over on purpose: the other version is kept and told.
        assert!(s.save_file_beside(file.to_str().unwrap(), compared(true, || {})));
        s.finish_save_as();
        assert!(matches!(s.take_saved_as(), Some(Ok(_))) && !s.dirty());
        assert!(s.take_saved_note().is_some_and(|note| note.contains("replaced-1")) && s.take_saved_note().is_none());
        assert_eq!(std::fs::read(file.with_file_name("plant.oec.replaced-1")).unwrap(), theirs);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }
}

/// The window edits while the job writes; what is known of the file afterwards is what the job wrote.
#[test]
fn the_file_known_after_a_save_is_the_one_the_job_wrote() {
    let (mut s, file, _) = on_disk("known");
    let path = file.to_str().unwrap();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    assert!(s.save_file_beside(path, compared(false, move || wait.recv_timeout(Duration::from_secs(20)).unwrap())));
    rename_page(&mut s, 1, "Meanwhile");
    s.commit(true);
    assert!(s.is_saving() && !s.save_untold(), "the window went on");
    go.send(()).unwrap();
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.dirty());
    assert!(s.seen_file.as_ref().unwrap().holds(&file));
    assert!(s.save_file_beside(path, compared(false, || {})));
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && !s.dirty() && !s.take_file_changed());
    // Saved as another file: known from now on, and the first one no more.
    let other = file.with_file_name("other.oec");
    assert!(s.save_file_beside(other.to_str().unwrap(), compared(false, || {})));
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.seen_file.as_ref().unwrap().holds(&other));
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

/// Another program writes the folder: the job waits for its turn, the window does not; one that keeps it is told as the
/// reason, and the window does not try again itself.
#[test]
fn a_save_waits_for_the_turn_of_the_folder_beside_the_window() {
    use openecraft_core::store::fold;
    let dir = std::env::temp_dir().join(format!("openecraft-session-turn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = dir.join("plant.oecproj");
    ProjectFolderStore::create(&manifest, &demo_project()).unwrap();
    let mut s = Session::new(Project::default(), None);
    s.replace(ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project, Some(manifest.display().to_string()), None);
    s.set_runner(Some(threads()));
    rarely(&mut s);
    let turn = || fold::turn(&openecraft_core::fsys::Native, &dir).unwrap();
    let held = turn();
    rename_page(&mut s, 0, "First");
    assert!(s.save_beside());
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    assert!(s.is_saving() && s.take_saved().is_none(), "the job waits, not the window");
    drop(held);
    s.finish_fold();
    assert_eq!((s.take_saved(), s.take_save_refused()), (Some(true), None));
    // Held longer than the job waits.
    let held = turn();
    assert!(s.save_beside());
    s.wait_folded();
    s.take_folded();
    assert_eq!((s.take_saved(), s.take_save_error()), (Some(false), None));
    assert!(s.take_save_refused().is_some_and(|why| !why.is_empty()) && s.take_save_refused().is_none());
    drop(held);
    assert!(s.dirty() && s.save_beside());
    s.finish_fold();
    assert_eq!((s.take_saved(), s.dirty()), (Some(true), false));
    drop(s);
    let read = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!(names(&read), ["First", "Second"]);
    let _ = std::fs::remove_dir_all(&dir);
}
