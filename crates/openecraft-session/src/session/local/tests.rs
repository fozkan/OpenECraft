use super::*;
use crate::session::FoldTimes;
use openecraft_core::engine::object::{PropRef, Value};
use openecraft_core::engine::{ClientId, Op, Origin, Txn, TypedOp, PROJECT};
use openecraft_core::model::Project;
use openecraft_core::fsys::FileSystem;
use openecraft_core::sample::demo_project;
use openecraft_core::store::local::{Answer, Client, Join, Request};
use openecraft_core::store::{layout, ProjectFolder};
use std::path::PathBuf;

fn project_folder(tag: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-session-local-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    (dir, manifest)
}

/// The project of a folder with the fold times of the editor (the files wait for a fold).
fn open_folder(manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s.set_fold_times(FoldTimes { idle: std::time::Duration::from_secs(3600), longest: std::time::Duration::from_secs(3600) });
    s
}

fn stored_page_name(manifest: &Path) -> String {
    ProjectFolder::open(manifest).unwrap().load().unwrap().project.pages[0].name.clone()
}

fn rename_page(prj: &Project, before: &str, after: &str) -> Txn {
    let op = TypedOp::SetProp { object: prj.pages[0].id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(before.into()), after: Value::Text(after.into()) };
    Txn::new(ClientId(u64::from(prj.client)), Origin::Cli, "rename_page", 0, vec![Op::Typed(op)])
}

/// Sends `request` from another thread, as another program would, and answers it in this one.
fn ask(s: &mut Session, request: Request) -> Answer {
    let dir = PathBuf::from(s.stored_at.as_deref().unwrap().parent().unwrap());
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        match request {
            Request::Fold => client.fold().map(|seq| Answer::Folded { seq }),
            Request::Apply(txn) => client.apply(&txn).map(|seq| Answer::Applied { seq }),
            Request::Since { after, epoch } => client.since(after, epoch),
        }
        .unwrap_or_else(|e| Answer::Refused(e.to_string()))
    });
    while !asking.is_finished() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    asking.join().unwrap()
}

#[test]
fn a_transaction_of_another_program_is_a_step_and_a_line_of_the_hosts_journal() {
    let (_dir, manifest) = project_folder("apply");
    let mut s = open_folder(&manifest);
    assert!(s.is_host());
    let name = s.prj.pages[0].name.clone();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let Answer::Applied { seq } = ask(&mut s, Request::Apply(txn.clone())) else { panic!("applied") };
    assert_eq!(s.prj.pages[0].name, "From the command line", "the editor shows it at once");
    let segments = openecraft_core::store::journal::segments(&openecraft_core::fsys::Native, manifest.parent().unwrap()).unwrap();
    let lines: Vec<_> = segments.segments.iter().flat_map(|s| &s.lines).collect();
    assert!(lines.len() == 1 && lines[0].seq == seq && lines[0].command == "rename_page", "one journal, on the disk before the answer: {lines:?}");
    assert_eq!(stored_page_name(&manifest), name, "the files wait for the fold");
    // The same transaction again: its old value is gone, refused whole.
    let Answer::Refused(why) = ask(&mut s, Request::Apply(txn)) else { panic!("refused") };
    assert!(!why.is_empty());
    // It is a step of the editor's history like its own.
    s.undo();
    assert_eq!(s.prj.pages[0].name, name);
}

/// Lines of the host and of a run share the journal and the client number: an undo of the run
/// takes back the run's step after a reopen too, not the last one of the host.
#[test]
fn an_undo_of_another_program_leaves_the_hosts_steps_undoable_after_a_reopen() {
    let (_dir, manifest) = project_folder("undo-reopened");
    let mut s = open_folder(&manifest);
    let (page, name, creator) = (s.prj.pages[0].name.clone(), s.prj.info.name.clone(), s.prj.info.creator.clone());
    s.edit(Origin::Editor, "rename", |p| p.info.name = "First".into());
    let txn = rename_page(&s.prj, &page, "From the command line");
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn.clone())) else { panic!("applied") };
    s.edit(Origin::Editor, "rename", |p| p.info.creator = "Second".into());
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(Txn { command: "undo".into(), ..txn.inverse() })) else { panic!("applied") };
    drop(s);
    let mut s = open_folder(&manifest);
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.info.creator.as_str()), (page.as_str(), "Second"));
    s.undo();
    assert_eq!((s.prj.info.name.as_str(), s.prj.info.creator.as_str()), ("First", creator.as_str()));
    s.undo();
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.info.name.as_str()), (page.as_str(), name.as_str()));
}

#[test]
fn another_program_reads_the_files_after_the_fold_it_asked_for() {
    let (_dir, manifest) = project_folder("fold");
    let mut s = open_folder(&manifest);
    let name = s.prj.pages[0].name.clone();
    s.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Edited".into());
    assert_eq!(stored_page_name(&manifest), name);
    let Answer::Folded { seq } = ask(&mut s, Request::Fold) else { panic!("folded") };
    assert!(seq >= 1);
    assert_eq!(stored_page_name(&manifest), "Edited");
}

#[test]
fn requests_wait_while_an_edit_is_open() {
    let (_dir, manifest) = project_folder("busy");
    let mut s = open_folder(&manifest);
    let dir = manifest.parent().unwrap().to_path_buf();
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        client.fold()
    });
    let start = std::time::Instant::now();
    while s.requests.is_empty() && start.elapsed() < std::time::Duration::from_secs(10) {
        s.serve_clients(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(s.requests.len(), 1, "kept for the end of the edit");
    while !asking.is_finished() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(asking.join().unwrap().is_ok());
}

#[test]
fn a_second_session_on_the_folder_does_not_host_and_the_first_hosts_until_it_closes() {
    let (_dir, manifest) = project_folder("second");
    let first = open_folder(&manifest);
    let second = open_folder(&manifest);
    assert!(first.is_host() && !second.is_host());
    let dir = manifest.parent().unwrap();
    drop(first);
    assert!(!openecraft_core::store::local::is_hosted(&openecraft_core::fsys::Native, dir));
    drop(second);
}

#[test]
fn the_window_going_to_the_background_folds() {
    let (_dir, manifest) = project_folder("suspend");
    let mut s = open_folder(&manifest);
    s.window_focused(true);
    s.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Before the switch".into());
    s.window_focused(true);
    assert_ne!(stored_page_name(&manifest), "Before the switch");
    s.window_focused(false);
    assert_eq!(stored_page_name(&manifest), "Before the switch", "folded when the focus went");
    assert!(!s.dirty());
}

#[test]
fn an_edit_still_open_makes_the_transaction_of_another_program_wait_then_it_is_a_step_of_its_own() {
    let (_dir, manifest) = project_folder("before");
    let mut s = open_folder(&manifest);
    let name = s.prj.pages[0].name.clone();
    // Served from `logic` before the frame committed the user's edit: its ops are open, so the request waits.
    s.prj.test_edit().info.name = "Typed here".into();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let dir = PathBuf::from(s.stored_at.as_deref().unwrap().parent().unwrap());
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        client.apply(&txn).map(|seq| Answer::Applied { seq }).unwrap_or_else(|e| Answer::Refused(e.to_string()))
    });
    while !s.has_requests() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!s.serve_clients(true), "waits while the edit is open");
    assert_eq!(s.prj.pages[0].name, name);
    // The frame commits the edit; then the transaction is a step of its own.
    s.commit(true);
    while !asking.is_finished() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let Answer::Applied { .. } = asking.join().unwrap() else { panic!("applied") };
    s.undo();
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.info.name.as_str()), (name.as_str(), "Typed here"), "the step of the other program alone is taken back");
}

/// Serves `sessions` in turn, as the programs that have them open would, until `done` holds (at most 30 s).
fn serve_until(sessions: &mut [&mut Session], done: impl Fn(&[&mut Session]) -> bool) {
    let start = std::time::Instant::now();
    while !done(sessions) {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "waited in vain: {:?}", sessions.iter().map(|s| (s.prj.pages[0].name.clone(), s.dirty(), s.guest.as_ref().map(|j| (j.unconfirmed.len(), j.received)))).collect::<Vec<_>>());
        for s in sessions.iter_mut() {
            s.serve_clients(true);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The sessions of the lines journaled in the folder of `manifest`, by number: those of the
/// journal and those a fold moved to the history (the guest's first reload asks the host to
/// fold, which may come after the guest's first edit).
fn journal_sessions(manifest: &Path) -> Vec<String> {
    let (fs, dir) = (&openecraft_core::fsys::Native, manifest.parent().unwrap());
    let segments = openecraft_core::store::journal::segments(fs, dir).unwrap();
    let history = openecraft_core::store::journal_history::read(fs, dir);
    let journaled = segments.segments.iter().flat_map(|s| &s.lines).chain(history.iter().flat_map(|s| &s.lines));
    let lines: std::collections::BTreeSet<(u64, String)> = journaled.map(|l| (l.seq, l.session.clone())).collect();
    lines.into_iter().map(|(_, session)| session).collect()
}

/// Ends `s` as a lost power would: no fold, the lock of its journal let go.
fn kill(mut s: Session) {
    if let Some(journal) = &mut s.journal {
        journal.release_live();
    }
    s.host = None;
    s.stored = None;
}

#[test]
fn a_second_editor_follows_the_host_instead_of_journaling_beside_it() {
    let (_dir, manifest) = project_folder("guest");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    assert!(first.is_host() && second.follows_host() && !second.is_host());
    assert!(second.journal.is_none(), "one journal per folder");
    // The guest's edit goes to the host, which shows it, makes it a step and journals it.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "From the second" && !s[1].dirty());
    // The host's edit reaches the guest as a change no undo takes back.
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the first".into());
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[0].name == "From the first");
    let host_session = first.journal.as_ref().unwrap().session().to_string();
    // The host flushes its own lines before it publishes them only while it saw the guest ask lately.
    first.journal.as_mut().unwrap().flush().unwrap();
    let sessions = journal_sessions(&manifest);
    assert!(sessions.len() == 2 && sessions.iter().all(|s| *s == host_session), "only the host journals: {sessions:?}");
    second.undo();
    assert_eq!(second.prj.pages[0].name, "From the first", "the guest's undo does not take back the host's change");
}

#[test]
fn the_guest_takes_over_when_the_host_closes() {
    let (_dir, manifest) = project_folder("takeover");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Before the close".into());
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "Before the close" && !s[1].dirty());
    drop(first);
    assert_eq!(stored_page_name(&manifest), "Before the close", "the host folds on close");
    serve_until(&mut [&mut second], |s| s[0].is_host());
    assert!(!second.follows_host() && second.journal.is_some());
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "After the close".into());
    second.fold_now();
    assert_eq!(stored_page_name(&manifest), "After the close", "the new host writes the folder");
    // A program that opens the folder now follows the new host.
    let third = open_folder(&manifest);
    assert!(third.follows_host());
}

#[test]
fn a_takeover_after_the_host_lost_power_keeps_the_guests_transactions() {
    let (_dir, manifest) = project_folder("power");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    let dir = manifest.parent().unwrap().to_path_buf();
    // A change of the host the guest received: on the disk before the guest saw it.
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Seen by the guest".into());
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[0].name == "Seen by the guest");
    let seen = first.journal.as_ref().unwrap().seq();
    // The guest's change the host never confirmed: it loses power first.
    second.edit(Origin::Editor, "rename", |p| p.pages[1].name = "Never confirmed".into());
    std::thread::sleep(std::time::Duration::from_millis(100));
    let host_session = first.journal.as_ref().unwrap().session().to_string();
    kill(first);
    // The share lost the lines the old host wrote last.
    for entry in std::fs::read_dir(dir.join(openecraft_core::store::journal::DIR)).unwrap().flatten() {
        if entry.file_name().to_string_lossy().contains(&host_session) {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    serve_until(&mut [&mut second], |s| s[0].is_host());
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), ("Seen by the guest", "Never confirmed"));
    let journal = second.journal.as_ref().unwrap();
    assert!(journal.seq() > seen, "the new host numbers its lines after every number the guest saw: {} after {seen}", journal.seq());
    second.fold_now();
    let stored = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!((stored.pages[0].name.as_str(), stored.pages[1].name.as_str()), ("Seen by the guest", "Never confirmed"));
}

/// Serves the host `first` until it shows `name` on the first page, leaving the guest alone.
fn serve_host_until(first: &mut Session, name: &str) {
    let start = std::time::Instant::now();
    while first.prj.pages[0].name != name {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "the host never applied {name}");
        first.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn the_guests_own_transaction_published_with_a_change_of_the_host_stays_its_undo_step() {
    let (_dir, manifest) = project_folder("echo");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let name = second.prj.pages[0].name.clone();
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    second.serve_clients(true);
    serve_host_until(&mut first, "From the second");
    // The host renames another page at about the same time: both come back to the guest together.
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "From the first".into());
    std::thread::sleep(std::time::Duration::from_millis(300));
    serve_until(&mut [&mut second], |s| s[0].prj.pages[1].name == "From the first" && !s[0].dirty());
    assert_eq!(second.prj.pages[0].name, "From the second");
    second.undo();
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), (name.as_str(), "From the first"), "the guest's undo takes back its own rename, not the host's");
    // The frame commits the undo: it goes to the host.
    second.commit(true);
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == name && !s[1].dirty());
}

#[test]
fn the_echo_of_a_step_the_guest_took_back_meanwhile_does_not_come_back() {
    let (_dir, manifest) = project_folder("undone");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let name = second.prj.pages[0].name.clone();
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    second.serve_clients(true);
    serve_host_until(&mut first, "From the second");
    // The confirmation and the echo wait for the guest, which takes its step back first.
    std::thread::sleep(std::time::Duration::from_millis(300));
    second.undo();
    second.serve_clients(true);
    assert_eq!(second.prj.pages[0].name, name, "the echo of the step taken back is not applied again");
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == name && !s[1].dirty());
    assert_eq!(second.prj.pages[0].name, name);
}

#[test]
fn a_guest_follows_a_new_host_that_has_not_written_its_session_file_yet() {
    let (_dir, manifest) = project_folder("announce");
    let first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    assert!(second.follows_host());
    let dir = manifest.parent().unwrap().to_path_buf();
    drop(first);
    // Another program took the lock and has not written its session file yet.
    let lock = openecraft_core::fsys::Native.try_hold(&dir.join(openecraft_core::store::local::LOCK_FILE)).unwrap().expect("the lock is free");
    assert!(!dir.join(openecraft_core::store::local::SESSION_DIR).join(openecraft_core::store::local::LOCAL_FILE).exists());
    let releasing = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        drop(lock);
    });
    serve_until(&mut [&mut second], |s| !s[0].follows_host() && s[0].journal.is_some());
    releasing.join().unwrap();
    assert!(second.is_host(), "it waits for the other program instead of writing the folder beside it");
}

/// Lets the guest `second` read the files and follow the host's transactions before the test begins.
fn follow_first(first: &mut Session, second: &mut Session) {
    first.edit(Origin::Editor, "rename", |p| p.pages[2].name = "Followed".into());
    serve_until(&mut [first, second], |s| s[1].prj.pages[2].name == "Followed");
}

#[test]
fn closing_a_guest_whose_host_is_in_the_same_program_neither_waits_for_it_nor_loses_its_edit() {
    let (_dir, manifest) = project_folder("inprocess");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    assert!(second.follows_host());
    // Sent to the host, which answers on this thread: the window is closed before it does.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Closed at once".into());
    let start = std::time::Instant::now();
    drop(second);
    assert!(start.elapsed() < std::time::Duration::from_secs(5), "the close waited {:?} for the thread that closes", start.elapsed());
    serve_until(&mut [&mut first], |s| s[0].prj.pages[0].name == "Closed at once");
    first.fold_now();
    assert_eq!(stored_page_name(&manifest), "Closed at once");
}

#[test]
fn a_session_file_a_crash_left_is_replaced_by_the_next_program_which_hosts_and_replays() {
    let (_dir, manifest) = project_folder("stale");
    let dir = manifest.parent().unwrap().to_path_buf();
    let file = dir.join(local::SESSION_DIR).join(local::LOCAL_FILE);
    let mut first = open_folder(&manifest);
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Before the crash".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    let stale = std::fs::read(&file).unwrap();
    kill(first);
    // The crash left the session file: its port and key lead nowhere, and the lock is free.
    std::fs::write(&file, &stale).unwrap();
    assert!(matches!(Client::join(&openecraft_core::fsys::Native, &dir), Ok(Join::Alone)), "nobody to join");
    assert_ne!(stored_page_name(&manifest), "Before the crash");
    let second = open_folder(&manifest);
    assert!(second.is_host() && !second.follows_host());
    assert_eq!(second.prj.pages[0].name, "Before the crash", "the journal of the crashed program is replayed");
    assert_ne!(std::fs::read(&file).unwrap(), stale, "the session file is the new host's");
    let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the new host") };
    assert_eq!(client.host.port, second.host.as_ref().unwrap().port());
    let third = open_folder(&manifest);
    assert!(third.follows_host());
}

#[test]
fn a_session_knows_the_folder_it_writes() {
    let (dir, manifest) = project_folder("knows");
    let s = open_folder(&manifest);
    assert!(s.has_folder_of(&manifest));
    // The same folder by another path.
    let other = manifest.parent().unwrap().join("..").join("plant").join(manifest.file_name().unwrap());
    assert!(s.has_folder_of(&other));
    let (_elsewhere, foreign) = project_folder("knows-other");
    assert!(!s.has_folder_of(&foreign));
    assert!(!Session::new(Project::default(), None).has_folder_of(&manifest));
    drop(s);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_host_that_closes_right_after_a_guest_of_the_same_program_takes_its_last_edit() {
    let (_dir, manifest) = project_folder("bothclose");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    // Both windows close in one frame (the program quits): the guest first, the host with no frame between.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Quit at once".into());
    drop(second);
    drop(first);
    assert_eq!(stored_page_name(&manifest), "Quit at once");
}

/// The guest `second` of `first` renames the first page and closes; `first` takes the request
/// and holds it (an edit is open), as a window does while the user types in a field.
fn guest_closes_with_a_held_rename(first: &mut Session, second: Session, name: &str) {
    let mut second = second;
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = name.into());
    drop(second);
    let start = std::time::Instant::now();
    while first.requests.is_empty() && start.elapsed() < std::time::Duration::from_secs(10) {
        first.serve_clients(false);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(first.requests.len(), 1, "held for the end of the edit");
}

#[test]
fn a_host_that_opens_another_project_takes_the_last_edit_of_a_closed_guest_first() {
    let (_dir, manifest) = project_folder("replaced");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    guest_closes_with_a_held_rename(&mut first, second, "Before the next project");
    // File > Open, Close project, a recent project: the session holds another project.
    first.replace(Project::default(), None, None);
    assert!(!first.is_host());
    assert_eq!(stored_page_name(&manifest), "Before the next project");
}

#[test]
fn a_host_saved_as_another_folder_takes_the_last_edit_of_a_closed_guest_first() {
    let (dir, manifest) = project_folder("savedas");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    guest_closes_with_a_held_rename(&mut first, second, "Before Save as");
    // Save as: the files of the new folder are written, then the session takes it.
    ProjectFolder::create(&dir.join("copy"), &first.prj).unwrap();
    let copy = std::fs::read_dir(dir.join("copy")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    first.file_name = Some(copy.display().to_string());
    first.attach_store();
    assert_eq!(stored_page_name(&manifest), "Before Save as", "the folder the guest edited has it");
    assert_eq!(first.prj.pages[0].name, "Before Save as");
    first.fold_now();
    assert_eq!(stored_page_name(&copy), "Before Save as", "the new folder gets what the session shows");
}

#[test]
fn an_edit_of_the_guest_before_its_first_read_of_the_files_stays_its_undo_step() {
    let (_dir, manifest) = project_folder("early");
    let mut first = open_folder(&manifest);
    // A change of the host the files do not hold yet.
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "From the first".into());
    let mut second = open_folder(&manifest);
    assert!(second.follows_host());
    let name = second.prj.pages[0].name.clone();
    // The user edits at once, before the guest read the files after the host's fold.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "From the second" && s[1].prj.pages[1].name == "From the first" && !s[1].dirty());
    assert_eq!(second.prj.pages[0].name, "From the second");
    assert!(second.can_undo(), "the guest's own step is still in its history");
    second.undo();
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), (name.as_str(), "From the first"), "the guest's undo takes back its own rename, not the host's");
    second.commit(true);
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == name && !s[1].dirty());
}

#[test]
fn a_step_of_the_guest_the_host_refused_is_gone_after_the_files_are_read_again() {
    let (_dir, manifest) = project_folder("refused");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let name = second.prj.pages[1].name.clone();
    second.edit(Origin::Editor, "rename", |p| p.pages[1].name = "Kept".into());
    second.serve_clients(true);
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[1].name == "Kept" && !s[1].dirty());
    // Both rename the first page: the host first, so it refuses the guest's.
    refused_and_read_again(&mut first, &mut second, "From the first");
    assert!(!second.refused.is_empty(), "the refusal is told");
    assert_eq!(first.prj.pages[0].name, "From the first");
    second.undo();
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), ("From the first", name.as_str()), "the undo takes back the guest's step before the refused one");
}

#[test]
fn a_takeover_leaves_the_guests_earlier_step_on_a_property_undoable() {
    let (_dir, manifest) = project_folder("takeover-undo");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let name = second.prj.pages[0].name.clone();
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Confirmed".into());
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "Confirmed" && !s[1].dirty());
    // A step on the same page and its undo, both sent: the host loses power before it answers.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Never confirmed".into());
    second.undo();
    second.commit(true);
    std::thread::sleep(std::time::Duration::from_millis(100));
    kill(first);
    serve_until(&mut [&mut second], |s| s[0].is_host());
    assert_eq!(second.prj.pages[0].name, "Confirmed");
    assert!(second.can_undo(), "the guest's own replayed steps leave its step before them");
    second.undo();
    assert_eq!(second.prj.pages[0].name, name);
}

#[test]
fn a_change_of_the_host_before_the_guests_first_read_on_the_property_the_guest_edits_stays() {
    let (_dir, manifest) = project_folder("early-same");
    let mut first = open_folder(&manifest);
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the first".into());
    let mut second = open_folder(&manifest);
    assert!(second.follows_host());
    // Made on the files the host did not fold yet: refused.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[0].name == "From the first" && !s[1].dirty() && !s[1].refused.is_empty());
    second.undo();
    assert_eq!(second.prj.pages[0].name, "From the first", "no undo of the guest takes back the host's change");
    assert_eq!(first.prj.pages[0].name, "From the first");
}

#[test]
fn a_step_the_guest_took_back_before_its_first_read_can_be_redone_after_it() {
    let (_dir, manifest) = project_folder("early-redo");
    let mut first = open_folder(&manifest);
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "From the first".into());
    let mut second = open_folder(&manifest);
    let name = second.prj.pages[0].name.clone();
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    second.undo();
    second.commit(true);
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[1].name == "From the first" && !s[1].dirty() && s[0].prj.pages[0].name == name);
    assert!(second.history.can_redo(), "the step taken back is still to redo");
    second.redo();
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), ("From the second", "From the first"));
    second.commit(true);
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "From the second" && !s[1].dirty());
}

/// The host renames the first page and the guest after it (refused, the files are read
/// again), then the third page (sent after the refused step: dropped). Waits until the guest
/// read the files: its third page is back.
fn refused_and_read_again(first: &mut Session, second: &mut Session, host: &str) {
    let third = second.prj.pages[2].name.clone();
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = host.into());
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    second.edit(Origin::Editor, "rename", |p| p.pages[2].name = "Dropped".into());
    serve_until(&mut [first, second], |s| s[1].prj.pages[0].name == host && s[1].prj.pages[2].name == third && !s[1].dirty());
}

#[test]
fn a_step_of_the_guest_between_two_reads_of_the_files_stays_its_undo_step() {
    let (_dir, manifest) = project_folder("tworeads");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let name = second.prj.pages[1].name.clone();
    refused_and_read_again(&mut first, &mut second, "First read");
    // Confirmed, then a second read of the files that may come before its echo or after it.
    second.edit(Origin::Editor, "rename", |p| p.pages[1].name = "Between".into());
    refused_and_read_again(&mut first, &mut second, "Second read");
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[1].name == "Between");
    for _ in 0..20 {
        first.serve_clients(true);
        second.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), ("Second read", "Between"));
    second.undo();
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), ("Second read", name.as_str()), "the undo takes back the step between, once");
    second.commit(true);
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[1].name == name && !s[1].dirty());
}

#[test]
fn a_reorder_of_others_is_not_taken_back_by_the_undo_of_the_sessions_reorder() {
    let mut s = Session::new(demo_project(), None);
    let at = s.prj.pages.iter().position(|p| p.symbols.len() >= 3).unwrap();
    let page = s.prj.pages[at].id;
    let ids = |s: &Session| s.prj.pages[at].symbols.iter().take(3).map(|x| x.id).collect::<Vec<_>>();
    let [a, b, c] = ids(&s)[..] else { panic!("three symbols") };
    s.edit_ops(Origin::Editor, "reorder", vec![Op::Typed(TypedOp::Reorder { object: c, parent: page, from: 2, to: 0 })]).unwrap();
    // Another program puts it second.
    let txn = Txn::new(ClientId(9), Origin::Cli, "reorder", 0, vec![Op::Typed(TypedOp::Reorder { object: c, parent: page, from: 0, to: 1 })]);
    s.replay_lines(&[Line::at(1, 0, "", &txn, 0)]);
    assert_eq!(ids(&s), [a, c, b]);
    s.undo();
    assert_eq!(ids(&s), [a, c, b], "the undo does not take the other program's place back");
}

#[test]
fn a_takeover_leaves_the_guests_unconfirmed_steps_on_other_objects_to_undo_and_redo() {
    let (_dir, manifest) = project_folder("takeover-redo");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let names = |s: &Session| (s.prj.pages[0].name.clone(), s.prj.pages[1].name.clone());
    let before = names(&second);
    // Two steps on two pages and the undo of the second, all sent: the host loses power before it answers.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "First".into());
    second.edit(Origin::Editor, "rename", |p| p.pages[1].name = "Second".into());
    second.undo();
    second.commit(true);
    std::thread::sleep(std::time::Duration::from_millis(100));
    kill(first);
    serve_until(&mut [&mut second], |s| s[0].is_host());
    assert_eq!(names(&second), ("First".to_string(), before.1.clone()));
    second.redo();
    assert_eq!(names(&second), ("First".to_string(), "Second".to_string()), "the step taken back is still to redo");
    second.undo();
    second.undo();
    assert_eq!(names(&second), before, "the first step is still to undo");
}

#[test]
fn a_page_another_program_created_past_the_end_of_an_undo_state_is_not_taken_back_by_the_undo() {
    let mut s = Session::new(demo_project(), None);
    s.edit(Origin::Editor, "add page", |p| {
        let id = p.new_id();
        p.pages.push(named_page(id, "Mine"));
    });
    // Another program appends a page after it.
    let n = s.prj.pages.len();
    let page = named_page(9_000_001, "Theirs");
    let txn = Txn::new(ClientId(9), Origin::Cli, "add page", 0, vec![Op::Typed(TypedOp::Create { at: openecraft_core::engine::object::Place { parent: PROJECT, index: n }, object: openecraft_core::engine::object::Object::Page(Box::new(page)) })]);
    s.replay_lines(&[Line::at(1, 0, "", &txn, 0)]);
    assert!(s.prj.pages.iter().any(|p| p.name == "Theirs"));
    s.undo();
    assert!(!s.prj.pages.iter().any(|p| p.name == "Mine"), "the undo takes back the session's page");
    assert!(s.prj.pages.iter().any(|p| p.name == "Theirs"), "the undo does not take back the other program's page");
}

#[test]
fn a_change_of_others_that_meets_another_place_puts_it_before_the_next_op_of_its_line() {
    let mut s = Session::new(demo_project(), None);
    let at = s.prj.pages.iter().position(|p| p.symbols.len() >= 3).unwrap();
    let page = s.prj.pages[at].id;
    let ids = |s: &Session| s.prj.pages[at].symbols.iter().take(3).map(|x| x.id).collect::<Vec<_>>();
    let [a, b, c] = ids(&s)[..] else { panic!("three symbols") };
    s.edit_ops(Origin::Editor, "reorder", vec![Op::Typed(TypedOp::Reorder { object: c, parent: page, from: 2, to: 1 })]).unwrap();
    // Another program made c, b, a of a, b, c.
    let ops = vec![Op::Typed(TypedOp::Reorder { object: c, parent: page, from: 2, to: 0 }), Op::Typed(TypedOp::Reorder { object: b, parent: page, from: 2, to: 1 })];
    let txn = Txn::new(ClientId(9), Origin::Cli, "reorder", 0, ops);
    s.replay_lines(&[Line::at(1, 0, "", &txn, 0)]);
    assert_eq!(ids(&s), [c, b, a]);
}

/// The page `id` named `name`.
fn named_page(id: u64, name: &str) -> openecraft_core::model::Page {
    let mut page = openecraft_core::model::Page::default();
    page.id = id;
    page.name = name.into();
    page
}

/// A project folder of the file format 8 whose open project came to need the newest one: its
/// fold waits for the user's answer, after Cancel in the question.
fn held_folder(tag: &str) -> (PathBuf, Session) {
    use openecraft_core::model::SymbolInst;
    let dir = std::env::temp_dir().join(format!("openecraft-session-local-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &Project::default()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = open_folder(&manifest);
    s.prj.test_edit().pages[0].symbols.extend([false, true].map(|auxiliary| SymbolInst { id: 900_001 + u64::from(auxiliary), sym: "coil".into(), tag: "-K1".into(), auxiliary, ..Default::default() }));
    s.commit(true);
    s.fold_committed();
    assert!(s.take_raise() && s.raise.held && s.is_host());
    (manifest, s)
}

#[test]
fn a_fold_that_waits_for_the_answer_about_the_format_is_refused_to_another_program_and_asks_nothing() {
    let (_manifest, mut s) = held_folder("held");
    let Answer::Refused(_) = ask(&mut s, Request::Fold) else { panic!("the files lack the edit") };
    assert!(!s.take_raise(), "asked once, not by the request of another program");
    s.window_focused(true);
    s.window_focused(false);
    assert!(!s.take_raise() && s.raise.held, "nor when the window loses the focus");
    s.fold_now();
    assert!(s.take_raise(), "Save asks again");
}

/// The folder read beside the window for File > Open of the open project, while a step of
/// another program came and was folded.
#[test]
fn the_same_folder_opened_again_has_the_steps_folded_while_it_was_read() {
    let (_dir, manifest) = project_folder("reopened");
    let mut s = open_folder(&manifest);
    let read = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    let txn = rename_page(&s.prj, &s.prj.pages[0].name, "From the command line");
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn)) else { panic!("applied") };
    let Answer::Folded { .. } = ask(&mut s, Request::Fold) else { panic!("folded") };
    s.replace(read, Some(manifest.display().to_string()), None);
    assert_eq!(s.prj.pages[0].name, "From the command line");
    s.edit(Origin::Editor, "rename", |p| p.info.name = "Later".into());
    drop(s);
    assert_eq!(stored_page_name(&manifest), "From the command line");
}

#[test]
fn discarded_changes_go_but_the_steps_of_other_programs_stay() {
    let (manifest, mut s) = held_folder("discard");
    let name = s.prj.pages[0].name.clone();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn)) else { panic!("applied") };
    s.edit(Origin::Editor, "rename", |p| p.info.name = "Discarded".into());
    s.fold_committed();
    assert!(s.raise.held);
    s.discard_unfolded();
    let Answer::Refused(_) = ask(&mut s, Request::Fold) else { panic!("the files lack the changes") };
    drop(s);
    let s = open_folder(&manifest);
    assert_eq!(s.prj.pages[0].name, "From the command line", "confirmed to the other program");
    assert!(s.prj.pages[0].symbols.is_empty() && s.prj.info.name != "Discarded");
}

/// A guest deletes a page whose drawing it never loaded, and the host, in another program, removes
/// the files of the page: its undo still has the drawing and sends it.
#[test]
fn the_undo_of_a_page_a_guest_deleted_has_its_drawing() {
    use openecraft_core::engine::object::Object;
    use openecraft_core::model::page_graphics::GraphicsSource;
    // A folder whose first page has a drawing, so that the page has a graphics file to remove.
    let dir = std::env::temp_dir().join(format!("openecraft-session-local-guest-deletes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut drawn = demo_project();
    let shape = drawn.new_id();
    drawn.pages[0].graphics_mut().shapes_mut().push(openecraft_core::model::Shape { id: shape, ..Default::default() });
    ProjectFolder::create(&dir.join("plant"), &drawn).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let _dir = dir;
    let dir = manifest.parent().unwrap().to_path_buf();
    // No session: one of this process would load the drawing itself before it removes the file.
    let host = local::Host::start(openecraft_core::fsys::native(), &dir, 9, "a1b2", 5, "editor", Arc::new(|| {})).unwrap().unwrap();
    let mut s = open_folder(&manifest);
    let index = s.prj.pages.iter().position(|pg| pg.graphics_on_disk().is_some() && pg.has_graphics()).unwrap();
    let id = s.prj.pages[index].id;
    let files = [format!("{id}.json"), format!("{id}.graphics.json")].map(|name| dir.join("pages").join(name));
    assert!(files[1].is_file());
    let mut taken: Vec<Txn> = Vec::new();
    let mut serve = |s: &mut Session, done: fn(&Session, &[Txn]) -> bool| {
        let start = std::time::Instant::now();
        while !done(s, &taken) {
            assert!(start.elapsed() < std::time::Duration::from_secs(30), "waited in vain: {} taken", taken.len());
            for incoming in host.poll() {
                let answer = match &incoming.request {
                    Request::Fold => Answer::Folded { seq: 5 },
                    Request::Apply(txn) => {
                        files.iter().for_each(|f| _ = std::fs::remove_file(f));
                        taken.push(txn.clone());
                        Answer::Applied { seq: 5 + taken.len() as u64 }
                    }
                    Request::Since { .. } => unreachable!("answered by the listener"),
                };
                incoming.answer(answer);
            }
            s.serve_clients(true);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    // The files read after the first fold of the host.
    serve(&mut s, |s, _| s.guest.as_ref().is_some_and(|g| g.received == 5));
    assert!(s.prj.pages[index].graphics_if_loaded().is_none());
    s.edit(Origin::Editor, "delete_page", |p| _ = p.pages.remove(index));
    serve(&mut s, |s, taken| taken.len() == 1 && !s.dirty());
    s.undo();
    assert_eq!(s.prj.pages[index].id, id);
    // As `refresh` drops the drawings of the pages not shown lately.
    let of: Arc<dyn GraphicsSource> = s.drawings.clone().unwrap();
    s.prj.unload_graphics(&of, |_| false);
    assert!(s.prj.pages[index].graphics_if_loaded().is_some(), "its file is gone: it stays loaded");
    s.commit(true);
    serve(&mut s, |_, taken| taken.len() == 2);
    let back = taken[1].ops.iter().find_map(|op| match op {
        Op::Typed(TypedOp::Create { object: Object::Page(page), .. }) => Some(page),
        _ => None,
    });
    assert!(back.is_some_and(|page| page.id == id && !page.graphics().is_empty()), "sent with its drawing");
    drop(s);
    drop(host);
}

#[test]
fn changes_discarded_after_a_takeover_go_but_those_the_old_host_left_stay() {
    let (_dir, manifest) = project_folder("takeover-discard");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the old host".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    // No fold is due after the takeover.
    second.set_clock(|| 0);
    // While it follows the host nothing is discarded: the host has its steps.
    second.discard_unfolded();
    assert!(!second.discarded);
    kill(first);
    serve_until(&mut [&mut second], |s| s[0].is_host());
    let name = second.prj.pages[1].name.clone();
    second.edit(Origin::Editor, "rename", |p| p.pages[1].name = "Discarded".into());
    second.discard_unfolded();
    drop(second);
    let s = open_folder(&manifest);
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.pages[1].name.as_str()), ("From the old host", name.as_str()));
}

/// The names of page 0 and page 1 as the files hold them.
fn stored_names(manifest: &Path) -> [String; 2] {
    let prj = openecraft_core::store::ProjectFolder::open(manifest).unwrap().load().unwrap().project;
    [prj.pages[0].name.clone(), prj.pages[1].name.clone()]
}

#[test]
fn a_takeover_keeps_the_last_edit_the_host_folded_and_the_guest_never_heard_of() {
    let (_dir, manifest) = project_folder("unheard");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    // The guest hears nothing any more: the program of the host ends before it answers.
    let mut joined = second.guest.take().unwrap();
    joined.guest.end();
    std::thread::sleep(std::time::Duration::from_millis(1200));
    joined.waiting.clear();
    _ = joined.guest.events();
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "The last of the host".into());
    drop(first);
    assert_eq!(stored_names(&manifest)[1], "The last of the host");
    joined.waiting.push(Event::Gone(String::new()));
    second.guest = Some(joined);
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Of the guest".into());
    serve_until(&mut [&mut second], |s| s[0].is_host());
    second.fold_now();
    assert_eq!(stored_names(&manifest), ["Of the guest", "The last of the host"], "the new host does not write its older state over the files");
}

#[test]
fn a_step_the_host_journaled_before_it_died_without_an_answer_is_one_line_and_one_step() {
    let (_dir, manifest) = project_folder("unanswered");
    let name = stored_page_name(&manifest);
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Taken".into());
    // The host takes the step and journals it; its answer never arrives.
    let start = std::time::Instant::now();
    while first.prj.pages[0].name != "Taken" {
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
        first.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    first.journal.as_mut().unwrap().flush().unwrap();
    let mut joined = second.guest.take().unwrap();
    let step = joined.unconfirmed[0].clone();
    kill(first);
    joined.settle();
    (joined.unconfirmed, joined.own) = (vec![step], 0);
    joined.mine.clear();
    joined.held.clear();
    joined.waiting.push(Event::Gone(String::new()));
    second.guest = Some(joined);
    serve_until(&mut [&mut second], |s| s[0].is_host());
    second.fold_now();
    let lines = |manifest: &Path| journal_sessions(manifest).len();
    assert_eq!((stored_page_name(&manifest).as_str(), lines(&manifest)), ("Taken", 2), "journaled once");
    second.undo();
    assert_eq!(second.prj.pages[0].name, name, "still the step of this session");
    second.redo();
    drop(second);
    // The history rebuilt after a reopen has the step once too.
    let mut again = open_folder(&manifest);
    again.undo();
    assert_eq!(again.prj.pages[0].name, name);
}

#[test]
fn a_guest_that_closes_while_a_silent_program_holds_the_folder_leaves_its_steps_for_the_next_open() {
    let (_dir, manifest) = project_folder("close-silent");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    drop(first);
    let fs = openecraft_core::fsys::native();
    let lock = fs.try_hold(&manifest.parent().unwrap().join(local::LOCK_FILE)).unwrap().unwrap();
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Left behind".into());
    second.guest.as_mut().unwrap().guest.set_other_program();
    drop(second);
    assert_ne!(stored_page_name(&manifest), "Left behind", "the files are the other program's");
    drop(lock);
    let mut next = open_folder(&manifest);
    assert_eq!(next.prj.pages[0].name, "Left behind");
    next.fold_now();
    assert_eq!(stored_page_name(&manifest), "Left behind");
}

/// Retags a symbol and gives its device a description, as one step.
fn retag(p: &mut Project) {
    let symbol = p.pages.iter_mut().flat_map(|pg| &mut pg.symbols).find(|s| s.tag.starts_with("-K")).unwrap();
    symbol.tag = "-K901".into();
    p.devices.entry("-K901".into()).or_default().description = "Taken".into();
}

#[test]
fn a_step_on_a_device_the_host_journaled_reads_as_the_step_sent() {
    let before = demo_project();
    let mut after = before.clone();
    retag(&mut after);
    after.normalize();
    let ops: Vec<Op> = engine::diff(&before, &after).into_iter().map(Op::Typed).collect();
    assert!(!ops.is_empty());
    let txn = Txn::new(ClientId(1), Origin::Editor, "retag", 5, ops);
    let read = |txn: &Txn| serde_json::from_str::<Line>(&Line::at(7, 1, "a1b2", txn, 9).to_json()).unwrap();
    assert!(is_line_of(&read(&txn), &txn));
    let other = Txn { ops: txn.ops[1..].to_vec(), ..txn.clone() };
    assert!(!is_line_of(&read(&other), &txn));
}

#[test]
fn a_guest_that_opened_while_the_host_had_lines_to_fold_writes_no_file_when_it_closes() {
    let (_dir, manifest) = project_folder("close-beside");
    let mut first = open_folder(&manifest);
    first.edit(Origin::Editor, "rename", |p| p.info.name = "Not folded yet".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Of the guest".into());
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "Of the guest" && !s[1].dirty());
    second.guest.as_mut().unwrap().guest.set_other_program();
    drop(second);
    assert_ne!(stored_page_name(&manifest), "Of the guest", "the host has the step and folds it");
    first.fold_now();
    assert_eq!(stored_page_name(&manifest), "Of the guest");
}

#[test]
fn a_guest_that_closes_after_its_host_was_killed_keeps_what_the_host_never_took() {
    let (_dir, manifest) = project_folder("close-orphan");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    kill(first);
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Typed after the kill".into());
    // Another program's host: the guest waits for nothing it answers on this thread.
    second.guest.as_mut().unwrap().guest.end();
    second.guest.as_mut().unwrap().guest.set_other_program();
    drop(second);
    assert_eq!(stored_page_name(&manifest), "Typed after the kill");
}

#[test]
fn a_takeover_writes_nothing_while_a_program_holds_the_folder_that_does_not_say_where_it_listens() {
    let (_dir, manifest) = project_folder("silent");
    let dir = manifest.parent().unwrap();
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    drop(first);
    // Another program took the lock and has not written its session file.
    let fs = openecraft_core::fsys::native();
    let lock = fs.try_hold(&dir.join(local::LOCK_FILE)).unwrap().unwrap();
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Meanwhile".into());
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_millis(1500) {
        second.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(second.follows_host() && second.journal.is_none() && second.dirty());
    second.fold_now();
    assert_ne!(stored_page_name(&manifest), "Meanwhile", "the files are the other program's");
    drop(lock);
    serve_until(&mut [&mut second], |s| s[0].is_host());
    second.fold_now();
    assert_eq!(stored_page_name(&manifest), "Meanwhile", "nothing is lost");
}

#[test]
fn of_two_guests_of_a_killed_host_one_hosts_and_the_edits_of_both_stay() {
    let (_dir, manifest) = project_folder("two-guests");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    let mut third = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    first.edit(Origin::Editor, "rename", |p| p.info.name = "Of the host".into());
    serve_until(&mut [&mut first, &mut second, &mut third], |s| s[1..].iter().all(|s| s.prj.info.name == "Of the host"));
    kill(first);
    // Both had an edit on the way when the host died.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Of the second".into());
    third.edit(Origin::Editor, "rename", |p| p.pages[1].name = "Of the third".into());
    let both = |s: &Session| s.prj.pages[0].name == "Of the second" && s.prj.pages[1].name == "Of the third";
    serve_until(&mut [&mut second, &mut third], |s| s.iter().all(|s| both(s) && !s.follows_host() || both(s) && s.guest.as_ref().is_some_and(|j| j.unconfirmed.is_empty())));
    assert!(second.is_host() != third.is_host() && second.follows_host() != third.follows_host());
    let host = if second.is_host() { &mut second } else { &mut third };
    host.fold_now();
    assert_eq!(stored_names(&manifest), ["Of the second", "Of the third"]);
    assert_eq!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project.info.name, "Of the host");
}

#[test]
fn a_request_that_waits_for_the_end_of_an_edit_is_not_done_in_the_project_opened_next() {
    let (_dir, manifest) = project_folder("next");
    let mut s = open_folder(&manifest);
    let name = s.prj.pages[0].name.clone();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let dir = manifest.parent().unwrap().to_path_buf();
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        client.apply(&txn)
    });
    let start = std::time::Instant::now();
    while !s.has_requests() && start.elapsed() < std::time::Duration::from_secs(10) {
        s.serve_clients(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.has_requests(), "kept for the end of the edit");
    // The same pages in a project that is no folder: the transaction would fit.
    s.replace(demo_project(), None, None);
    assert!(!s.has_requests() && !s.serve_clients(true));
    assert_eq!(s.prj.pages[0].name, name);
    assert!(asking.join().unwrap().is_err(), "the other program hears that it is not done");
}
