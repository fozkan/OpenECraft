use super::*;
use openecraft_core::engine::{Origin, PropRef, Value};
use openecraft_core::sample::demo_project;
use openecraft_core::store::ProjectFolder;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// A session on the demo project in a project folder of its own, removed at the end.
struct Open {
    top: PathBuf,
    manifest: PathBuf,
    clock: Arc<AtomicU64>,
    s: Session,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.s.replace(Project::default(), None, None);
        let _ = std::fs::remove_dir_all(&self.top);
    }
}

fn session(manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.replace(files(manifest), Some(manifest.display().to_string()), None);
    s
}

fn open(tag: &str) -> Open {
    let top = std::env::temp_dir().join(format!("openecraft-session-switch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    ProjectFolder::create(&top.join("plant"), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(top.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = session(&manifest);
    let clock = Arc::new(AtomicU64::new(1_796_306_709_120));
    let read = clock.clone();
    s.set_clock(move || read.load(Ordering::Relaxed));
    Open { top, manifest, clock, s }
}

/// The project of the files, not counted as seen by this process.
fn files(manifest: &Path) -> Project {
    ProjectFolder::open(manifest).unwrap().peek().unwrap().project
}

fn rename(s: &mut Session, page: usize, name: &str) {
    let op = TypedOp::set(&s.prj, s.prj.pages[page].id, PropRef::PageName, Value::Text(name.into())).unwrap();
    s.edit_ops(Origin::Editor, "rename_page", vec![Op::Typed(op)]).unwrap();
}

impl Open {
    /// Puts the files of another branch in place as git does, with a history of its own.
    fn git_puts(&self, edit: impl FnOnce(&mut Project)) {
        let dir = self.manifest.parent().unwrap();
        let before = files(&self.manifest);
        let mut theirs = before.clone();
        edit(&mut theirs);
        let (old, new) = (openecraft_core::storage::split(&before).unwrap(), openecraft_core::storage::split(&theirs).unwrap());
        for name in old.keys().filter(|name| !new.contains_key(*name)) {
            let _ = std::fs::remove_file(dir.join(name));
        }
        for (name, content) in new.iter().filter(|(name, content)| name.starts_with("pages/") && old.get(*name) != Some(content)) {
            std::fs::write(dir.join(name), content).unwrap();
        }
        let _ = std::fs::remove_dir_all(dir.join("history"));
    }

    /// A frame of the editor a minute later: every fold is due.
    fn frame(&mut self) -> bool {
        self.clock.fetch_add(60_000, Ordering::Relaxed);
        let taken = self.s.take_switched();
        self.s.commit(true);
        self.s.serve_clients(true);
        taken
    }

    /// The files git has of the project.
    fn tree(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let (mut found, mut todo) = (BTreeMap::new(), vec![self.manifest.parent().unwrap().to_path_buf()]);
        while let Some(dir) = todo.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                match entry.path().is_dir() {
                    true if ["journal", ".cache", ".save", ".session"].iter().any(|own| entry.file_name() == **own) => {}
                    true => todo.push(entry.path()),
                    false if entry.file_name() == "backup.oecz" || entry.file_name() == ".lock" => {}
                    false => _ = found.insert(entry.path(), std::fs::read(entry.path()).unwrap()),
                }
            }
        }
        found
    }
}

/// The other branch is shown as the project opened again: no step, cache or fold of the one before reaches it.
#[test]
fn a_switch_shows_the_other_project_and_writes_nothing_of_the_one_before() {
    let mut o = open("shows");
    rename(&mut o.s, 0, "Old branch");
    let at = o.s.prj.pages[1].id;
    o.s.page = 1;
    let hold = o.s.hold_for_switch().unwrap();
    assert_eq!(files(&o.manifest).pages[0].name, "Old branch", "written before the switch");
    o.git_puts(|p| {
        p.pages[0].name = "New branch".into();
        p.pages.swap(1, 2);
    });
    let theirs = o.tree();
    hold.switched();
    assert!(!o.frame(), "the job is not over");
    drop(hold);
    // Whatever asks for a fold before the switch is taken writes nothing.
    o.s.fold_now();
    o.s.serve_clients(true);
    o.s.suspend();
    assert!(o.s.files_held() && !o.s.fold_committed() && o.s.poll_library().is_none() && o.tree() == theirs);
    assert!(o.frame() && !o.s.files_held() && !o.s.has_switched());
    assert_eq!((o.s.prj.pages[0].name.as_str(), o.s.prj.pages[o.s.page].id), ("New branch", at), "on the page shown before");
    assert!(!o.s.dirty() && !o.s.can_undo() && o.s.replay_conflicts().is_empty() && o.s.take_notes().is_empty());
    o.s.undo();
    o.frame();
    o.s.fold_now();
    assert!(o.tree() == theirs && o.s.prj.pages[0].name == "New branch");
    // The next edit goes into the files of the branch, and the next open has both, also through the open cache.
    rename(&mut o.s, 1, "Mine");
    o.s.fold_now();
    o.s.close_cache();
    let again = ProjectFolder::open(&o.manifest).unwrap().load().unwrap().project;
    assert_eq!((again.pages[0].name.as_str(), again.pages[1].name.as_str()), ("New branch", "Mine"));
}

#[test]
fn edits_made_during_a_switch_are_made_again_on_the_other_branch() {
    let mut o = open("during");
    let hold = o.s.hold_for_switch().unwrap();
    rename(&mut o.s, 0, "Mine");
    rename(&mut o.s, 1, "Mine too");
    o.git_puts(|p| {
        p.pages[1].name = "Theirs".into();
        p.pages[2].name = "Theirs".into();
    });
    hold.switched();
    drop(hold);
    assert!(o.frame());
    let names = |p: &Project| p.pages.iter().take(3).map(|pg| pg.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&o.s.prj), ["Mine", "Theirs", "Theirs"]);
    assert_eq!(o.s.replay_conflicts().len(), 1, "what both changed is asked about");
    assert!(o.s.hold_for_switch().is_err_and(|e| e.contains("decide them first")));
    o.s.fold_now();
    assert_eq!(names(&files(&o.manifest)), ["Mine", "Theirs", "Theirs"]);
    o.s.take_replayed(&[0]).unwrap();
    assert_eq!(o.s.prj.pages[1].name, "Mine too", "nothing is lost");
    drop(o.s.hold_for_switch().unwrap());
}

/// The editor ends before it shows the other branch: the next open has the files with the edits of the journal.
#[test]
fn a_session_that_ends_after_a_switch_writes_nothing() {
    let mut o = open("ends");
    let hold = o.s.hold_for_switch().unwrap();
    rename(&mut o.s, 0, "Mine");
    o.git_puts(|p| p.pages[1].name = "Theirs".into());
    let theirs = o.tree();
    hold.switched();
    drop(hold);
    o.s.replace(Project::default(), None, None);
    assert!(o.tree() == theirs);
    o.s = session(&o.manifest);
    assert_eq!((o.s.prj.pages[0].name.as_str(), o.s.prj.pages[1].name.as_str()), ("Mine", "Theirs"));
}

#[test]
fn a_switch_that_was_not_made_keeps_the_undo_steps() {
    let mut o = open("not-made");
    rename(&mut o.s, 0, "Step");
    let hold = o.s.hold_for_switch().unwrap();
    assert!(o.s.hold_for_switch().is_err() && o.s.held_text().contains("switches the branch"));
    drop(hold);
    assert!(!o.frame() && !o.s.files_held() && !o.s.dirty());
    o.s.undo();
    assert_ne!(o.s.prj.pages[0].name, "Step");
}

#[test]
fn files_that_cannot_be_read_are_not_written_and_tried_again() {
    let mut o = open("unread");
    let hold = o.s.hold_for_switch().unwrap();
    o.git_puts(|p| p.pages[0].name = "New branch".into());
    let index = o.manifest.parent().unwrap().join("project.json");
    let content = std::fs::read(&index).unwrap();
    std::fs::write(&index, "{").unwrap();
    hold.switched();
    drop(hold);
    assert!(!o.frame() && o.s.files_held() && o.s.take_save_error().is_some());
    rename(&mut o.s, 1, "Mine");
    o.s.fold_now();
    assert!(!o.s.take_switched(), "not before the wait is over");
    assert_eq!(std::fs::read(&index).unwrap(), b"{");
    std::fs::write(&index, content).unwrap();
    assert!(o.frame());
    assert_eq!((o.s.prj.pages[0].name.as_str(), o.s.prj.pages[1].name.as_str()), ("New branch", "Mine"));
}

/// The steps of another program that follows this window are of the branch before.
#[test]
fn a_program_that_follows_refuses_the_switch() {
    let mut o = open("guest");
    let mut guest = session(&o.manifest);
    assert!(guest.follows_host() && guest.hold_for_switch().is_err_and(|e| e.contains("switch the branch there")));
    for _ in 0..200 {
        guest.serve_clients(true);
        o.s.serve_clients(true);
        if o.s.host.as_ref().unwrap().has_guests() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(o.s.hold_for_switch().is_err_and(|e| e.contains("close the project there")));
}
