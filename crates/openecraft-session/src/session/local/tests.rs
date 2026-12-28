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
            _ => unreachable!("answered by the listener"),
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

/// The program that made it has the plugins too, and answers it.
#[test]
fn a_transaction_of_another_program_is_not_for_the_handlers_of_the_host_to_answer() {
    let (_dir, manifest) = project_folder("told-only");
    let mut s = open_folder(&manifest);
    let cause = openecraft_core::engine::Cause { plugin: "describer".into(), seq: 1, depth: 1 };
    let txn = Txn { cause: Some(cause.clone()), ..rename_page(&s.prj, &s.prj.pages[0].name, "From the command line") };
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn)) else { panic!("applied") };
    let last = &s.history.log().entries().last().unwrap().txn;
    assert_eq!((last.told_only, last.cause.as_ref()), (true, Some(&cause)));
    s.edit(Origin::Editor, "rename", |p| p.info.name = "Here".into());
    let last = &s.history.log().entries().last().unwrap().txn;
    assert_eq!((last.told_only, last.cause.as_ref()), (false, None));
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
fn a_fold_another_program_asks_for_holds_the_change_to_a_file_changed_elsewhere() {
    let (_dir, manifest) = project_folder("fold-foreign");
    let mut s = open_folder(&manifest);
    s.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Edited".into());
    let mut theirs = ProjectFolder::open(&manifest).unwrap().peek().unwrap().project;
    theirs.pages[0].description = "Theirs".into();
    let name = format!("pages/{}.json", theirs.pages[0].id);
    std::fs::write(manifest.parent().unwrap().join(&name), &openecraft_core::storage::split(&theirs).unwrap()[&name]).unwrap();
    let Answer::Folded { seq } = ask(&mut s, Request::Fold) else { panic!("folded") };
    assert!(seq >= 1, "the number of the line the files hold");
    let page = ProjectFolder::open(&manifest).unwrap().peek().unwrap().project.pages[0].clone();
    assert_eq!((page.name.as_str(), page.description.as_str()), ("Edited", "Theirs"));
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

type Held = Arc<std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

/// A runner whose jobs wait until [`run`].
fn held() -> (Runner, Held) {
    let jobs = Held::default();
    let later = jobs.clone();
    (Runner::new(move |work| later.lock().unwrap().push(work), || {}), jobs)
}

fn run(jobs: &Held) {
    let jobs = std::mem::take(&mut *jobs.lock().unwrap());
    jobs.into_iter().for_each(|job| job());
}

/// The window waits neither for the disk nor for the share: the guests hear of a step, and get their answers, once the
/// job beside it is done, in the order they were given.
#[test]
fn the_guests_hear_of_the_steps_of_the_host_beside_the_window_and_in_their_order() {
    let (_dir, manifest) = project_folder("told-beside");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let (runner, jobs) = held();
    first.set_runner(Some(runner));
    let name = second.prj.pages[1].name.clone();
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "From the first".into());
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    second.serve_clients(true);
    serve_host_until(&mut first, "From the second");
    for _ in 0..20 {
        second.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(second.dirty() && second.prj.pages[1].name == name, "not told before its line is on the disk");
    assert!(!first.to_guests.is_over());
    run(&jobs);
    serve_until(&mut [&mut second], |s| s[0].prj.pages[1].name == "From the first" && !s[0].dirty());
    assert!(first.to_guests.is_over());
    assert_eq!(second.prj.pages[0].name, "From the second");
    // A host that goes tells what waits first.
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "The last one".into());
    first.to_guests.finish();
    serve_until(&mut [&mut second], |s| s[0].prj.pages[1].name == "The last one");
    first.set_runner(None);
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
    s.replay_lines(&[Line::at(1, 0, "", &txn, 0)], &|_| true);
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
    s.replay_lines(&[Line::at(1, 0, "", &txn, 0)], &|_| true);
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
    s.replay_lines(&[Line::at(1, 0, "", &txn, 0)], &|_| true);
    assert_eq!(ids(&s), [c, b, a]);
}

/// The project of a folder opened as on a network share, with the guests on 127.0.0.1.
fn open_on_share(manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.set_share(Some(share::Options::loopback()));
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s.set_fold_times(FoldTimes { idle: std::time::Duration::from_secs(3600), longest: std::time::Duration::from_secs(3600) });
    s
}

#[test]
fn a_second_editor_on_a_share_follows_the_host_over_the_network_and_takes_over_when_it_closes() {
    use openecraft_core::store::lease;
    let (_dir, manifest) = project_folder("share");
    let dir = manifest.parent().unwrap().to_path_buf();
    let mut first = open_on_share(&manifest);
    let mut second = open_on_share(&manifest);
    assert!(first.is_host() && first.host.as_ref().is_some_and(local::Host::on_share) && first.lease.is_some());
    assert!(second.follows_host() && second.journal.is_none(), "one journal per folder");
    assert!(!local::is_hosted(&openecraft_core::fsys::Native, &dir), "the lease, not the lock of the operating system");
    assert_eq!(lease::numbers(&openecraft_core::fsys::Native, &dir).unwrap(), [1]);
    // The guest's edit goes to the host over the network; the host's comes back.
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the second".into());
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "From the second" && !s[1].dirty());
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "From the first".into());
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[0].name == "From the first");
    let host_session = first.journal.as_ref().unwrap().session().to_string();
    // The host flushes its own lines before it publishes them while it saw a guest ask lately.
    first.journal.as_mut().unwrap().flush().unwrap();
    let sessions = journal_sessions(&manifest);
    assert!(sessions.len() == 2 && sessions.iter().all(|s| *s == host_session), "only the host journals: {sessions:?}");
    // The host closes: it folds and hands the lease over, and the guest takes over at once.
    drop(first);
    assert_eq!(stored_page_name(&manifest), "From the first");
    serve_until(&mut [&mut second], |s| s[0].is_host());
    assert_eq!(lease::numbers(&openecraft_core::fsys::Native, &dir).unwrap().last(), Some(&2));
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "After the close".into());
    second.fold_now();
    assert_eq!(stored_page_name(&manifest), "After the close", "the new host writes the folder, staged in its fence");
    assert!(dir.join(lease::SAVE_DIR).join("2").is_dir());
}

#[test]
fn a_guest_keeps_its_admission_and_a_host_its_editors_until_they_leave_the_folder() {
    use share::peer::Device;
    let (_dir, manifest) = project_folder("share-stay");
    let session_dir = manifest.parent().unwrap().join(local::SESSION_DIR);
    let mut first = open_on_share(&manifest);
    let mut second = open_on_share(&manifest);
    let admissions = |n: u64| std::fs::read_dir(session_dir.join(format!("guests-{n}"))).map_or(0, |files| files.count());
    assert!(second.follows_host() && admissions(1) == 1);
    follow_first(&mut first, &mut second);
    second.attach_store();
    assert!(second.follows_host() && admissions(1) == 1, "saved to its folder: the same admission");
    drop(second);
    let third = open_on_share(&manifest);
    assert!(third.follows_host() && admissions(1) == 2, "closed and opened again: a new one, which the host is asked for");
    drop(third);
    // An editor of another user, let in by the host's user.
    let file = openecraft_core::store::lease::current(&openecraft_core::fsys::Native, manifest.parent().unwrap()).unwrap().unwrap().1.unwrap();
    assert_eq!(file.device, share::peer::device().unwrap().public());
    let local::Join::Joined(bob) = local::Client::join_to_read(&openecraft_core::fsys::Native, manifest.parent().unwrap()).unwrap() else { panic!("joins") };
    let mut bob = bob.with_device(Arc::new(Device::generate("bob", "PC-2").unwrap()));
    bob.admit(&openecraft_core::fsys::Native);
    // Answered by the listener, so the session needs no turn.
    let let_in = |bob: &local::Client| !matches!(bob.since(0, 0), Err(local::Failed::Waiting(..)));
    assert!(!let_in(&bob));
    let request = first.join_requests().pop().unwrap();
    assert!(first.approve_join(&request) && !first.approve_join(&request) && !first.deny_join(&request));
    assert!(let_in(&bob) && first.editors().len() == 1);
    // The host's user ends its stay.
    let editor = first.editors().pop().unwrap();
    first.end_editor(&editor);
    assert!(first.editors().is_empty() && matches!(bob.since(0, 0), Err(local::Failed::Denied(_))));
}

#[test]
fn a_host_on_a_share_that_another_program_took_over_confirms_nothing() {
    use openecraft_core::store::lease::{self, Claim, SessionFile, Times};
    let (_dir, manifest) = project_folder("share-lost");
    let dir = manifest.parent().unwrap().to_path_buf();
    let mut first = open_on_share(&manifest);
    let name = first.prj.pages[0].name.clone();
    // Another computer took over after the lease (its clock says the heartbeat is old).
    let later = openecraft_core::uuid::now_ms() + 10 * 60_000;
    let Claim::Host(_taken) = lease::claim(openecraft_core::fsys::native(), &dir, SessionFile::default(), later, Times::default()).unwrap() else { panic!("takes over") };
    // No answer: the guest hears none and takes its transaction to the new host.
    assert_eq!(first.apply_for_client(rename_page(&first.prj, &name, "Too late"), ""), None);
    assert_eq!(first.prj.pages[0].name, name, "nothing applied");
    assert!(first.lease_lost() && first.host.as_ref().is_some_and(local::Host::lost));
}

/// [`open_on_share`] with the clock `clock` (milliseconds): another computer, or one that sleeps.
fn open_on_share_with(manifest: &Path, clock: impl Fn() -> u64 + Send + Sync + 'static) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.set_share(Some(share::Options::loopback()));
    s.set_clock(clock);
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s.set_fold_times(FoldTimes { idle: std::time::Duration::from_secs(3600), longest: std::time::Duration::from_secs(3600) });
    s
}

/// Ten minutes ahead of the system's clock: a computer that takes the folder over after the lease.
fn after_the_lease() -> u64 {
    openecraft_core::uuid::now_ms() + 10 * 60_000
}

#[test]
fn a_host_on_a_share_that_lost_the_lease_sends_its_guest_on_to_the_new_host() {
    let (_dir, manifest) = project_folder("share-moved");
    let mut first = open_on_share(&manifest);
    let mut guest = open_on_share(&manifest);
    assert!(guest.follows_host());
    // The first computer slept past the lease, and another one took the folder over.
    let mut third = open_on_share_with(&manifest, after_the_lease);
    assert!(third.is_host());
    // The first has not noticed yet: it gets the guest's edit, answers nothing and closes its
    // listener; the guest takes the edit to the new host instead of throwing it away.
    guest.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Sent on".into());
    serve_until(&mut [&mut first, &mut guest, &mut third], |s| s[2].prj.pages[0].name == "Sent on" && !s[1].dirty() && s[1].follows_host());
    assert_eq!(guest.prj.pages[0].name, "Sent on", "not refused and taken back");
    assert!(!first.is_host() && first.follows_host(), "the old host follows the new one");
    serve_until(&mut [&mut first, &mut guest, &mut third], |s| s[0].prj.pages[0].name == "Sent on");
}

#[test]
fn a_host_on_a_share_whose_lease_check_fails_for_a_moment_makes_its_guests_read_the_files_again() {
    let (_dir, manifest) = project_folder("share-hiccup");
    let dir = manifest.parent().unwrap().to_path_buf();
    let mut first = open_on_share(&manifest);
    let mut second = open_on_share(&manifest);
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Seen".into());
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[0].name == "Seen");
    // The share fails for a moment: the folder of the sessions cannot be listed.
    let sessions = dir.join(openecraft_core::store::local::SESSION_DIR);
    let away = dir.join("sessions-away");
    std::fs::rename(&sessions, &away).unwrap();
    std::fs::write(&sessions, b"").unwrap();
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "During the hiccup".into());
    std::fs::remove_file(&sessions).unwrap();
    std::fs::rename(&away, &sessions).unwrap();
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "After it".into());
    // The guest gets the step in the middle too: it reads the files again.
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[0].name == "After it" && s[1].prj.pages[1].name == "During the hiccup");
}

#[test]
fn a_host_on_a_share_that_lost_the_lease_sends_its_later_steps_to_the_new_host_and_leaves_none_to_replay() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let (_dir, manifest) = project_folder("share-late");
    let dir = manifest.parent().unwrap().to_path_buf();
    let time = std::sync::Arc::new(AtomicU64::new(openecraft_core::uuid::now_ms()));
    let clock = std::sync::Arc::clone(&time);
    let mut first = open_on_share_with(&manifest, move || clock.load(Ordering::SeqCst));
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Before the sleep".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    // While the first sleeps another computer takes the folder over and replays its lines.
    let mut third = open_on_share_with(&manifest, after_the_lease);
    assert!(third.is_host());
    assert_eq!(third.prj.pages[0].name, "Before the sleep", "the lines of the host asleep are replayed");
    // The first wakes and edits before its heartbeat notices.
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "After the wake".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    time.store(openecraft_core::uuid::now_ms() + 60_000, Ordering::SeqCst);
    serve_until(&mut [&mut first, &mut third], |s| s[0].follows_host() && s[1].prj.pages[1].name == "After the wake");
    assert!(first.journal.is_none(), "it journals no more");
    third.fold_now();
    drop(first);
    drop(third);
    let pending = replay::pending(&openecraft_core::fsys::Native, &dir).unwrap();
    assert!(pending.is_empty() && !pending.has_live(), "the line written after the takeover is never replayed");
    assert_eq!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project.pages[1].name, "After the wake");
}

/// A host on a share that slept past the lease and wrote a step after the wake, the program that
/// took its folder over meanwhile, and the session of the journal of the first.
fn taken_over_in_the_sleep(manifest: &Path) -> (Session, Session, String) {
    let mut first = open_on_share(manifest);
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Before the sleep".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    let third = open_on_share_with(manifest, after_the_lease);
    assert!(third.is_host() && third.prj.pages[0].name == "Before the sleep");
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "After the wake".into());
    let session = first.journal.as_ref().unwrap().session().to_string();
    (first, third, session)
}

#[test]
fn a_host_on_a_share_that_lost_the_lease_and_closes_before_it_noticed_writes_nothing_and_sends_its_last_steps() {
    let (_dir, manifest) = project_folder("share-closed-late");
    let before = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    let (first, mut third, _) = taken_over_in_the_sleep(&manifest);
    drop(first);
    let files = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!((&files.pages[0].name, &files.pages[1].name), (&before.pages[0].name, &before.pages[1].name), "the new host alone writes the files");
    serve_until(&mut [&mut third], |s| s[0].prj.pages[1].name == "After the wake");
}

#[test]
fn a_host_on_a_share_that_follows_the_new_one_folds_nothing_when_it_closes() {
    let (_dir, manifest) = project_folder("share-follows");
    let before = stored_page_name(&manifest);
    let (mut first, mut third, _) = taken_over_in_the_sleep(&manifest);
    first.leave_lost_host(ANNOUNCE_TRIES);
    assert!(first.follows_host() && first.unfolded_since.is_some());
    assert!(!first.fold_committed());
    drop(first);
    assert_eq!(stored_page_name(&manifest), before);
    serve_until(&mut [&mut third], |s| s[0].prj.pages[1].name == "After the wake");
}

#[test]
fn discarding_on_a_share_another_program_took_over_takes_none_of_its_lines() {
    let (_dir, manifest) = project_folder("share-discard-late");
    let (mut first, mut third, session) = taken_over_in_the_sleep(&manifest);
    let name = third.prj.pages[1].name.clone();
    first.discard_unfolded();
    drop(first);
    assert!(journal_sessions(&manifest).contains(&session), "the new host has not folded what it read there");
    for _ in 0..20 {
        third.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!((third.prj.pages[0].name.as_str(), &third.prj.pages[1].name), ("Before the sleep", &name), "the discarded step is not sent");
}

#[test]
fn a_folder_on_a_share_that_cannot_be_read_is_not_asked_for_again_and_again() {
    let (dir, manifest) = project_folder("share-unreadable");
    let mut s = open_on_share(&manifest);
    assert!(s.is_host());
    let missing = dir.join("gone").join(manifest.file_name().unwrap());
    let start = std::time::Instant::now();
    assert!(matches!(s.host_or_join(&missing, Vec::new(), ANNOUNCE_TRIES), Found::Unhosted));
    assert!(start.elapsed() < std::time::Duration::from_secs(2), "asked again: {:?}", start.elapsed());
}

#[test]
fn a_folder_on_a_share_that_can_be_neither_hosted_nor_joined_is_not_written_until_it_can() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let (_dir, manifest) = project_folder("share-unhosted");
    let dir = manifest.parent().unwrap().to_path_buf();
    let before = stored_page_name(&manifest);
    // The share fails for a moment: the folder of the sessions cannot be listed.
    let sessions = dir.join(openecraft_core::store::local::SESSION_DIR);
    _ = std::fs::remove_dir_all(&sessions);
    std::fs::write(&sessions, b"").unwrap();
    let time = std::sync::Arc::new(AtomicU64::new(openecraft_core::uuid::now_ms()));
    let clock = std::sync::Arc::clone(&time);
    let mut s = open_on_share_with(&manifest, move || clock.load(Ordering::SeqCst));
    assert!(!s.is_host() && !s.follows_host());
    s.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Held back".into());
    s.fold_now();
    assert_eq!(stored_page_name(&manifest), before, "no lease fences a write: nothing is written");
    assert!(s.journal.is_none() && s.take_save_error().is_some());
    // The share is back: it hosts and writes what it held back.
    std::fs::remove_file(&sessions).unwrap();
    time.fetch_add(60_000, Ordering::SeqCst);
    s.serve_clients(true);
    assert!(s.is_host() && s.lease.is_some());
    s.fold_now();
    assert_eq!(stored_page_name(&manifest), "Held back");
}

#[test]
fn a_new_host_on_a_share_that_cannot_record_how_far_it_read_does_not_host_and_the_old_host_sends_its_steps() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let (_dir, manifest) = project_folder("share-uncut");
    let dir = manifest.parent().unwrap().to_path_buf();
    let time = std::sync::Arc::new(AtomicU64::new(openecraft_core::uuid::now_ms()));
    let clock = std::sync::Arc::clone(&time);
    let mut first = open_on_share_with(&manifest, move || clock.load(Ordering::SeqCst));
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Before the sleep".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    let journal = first.journal.as_ref().unwrap();
    // While the first sleeps another computer takes the folder over but cannot record how far
    // it read the first one's journal.
    let cut = dir.join(openecraft_core::store::journal::DIR).join(openecraft_core::store::journal::cut_name(journal.client(), journal.session()).unwrap());
    std::fs::create_dir_all(&cut).unwrap();
    let mut third = open_on_share_with(&manifest, after_the_lease);
    assert!(!third.is_host() && !third.follows_host(), "it does not host what it could not take over");
    std::fs::remove_dir(&cut).unwrap();
    // The first wakes and edits before its heartbeat notices.
    first.edit(Origin::Editor, "rename", |p| p.pages[1].name = "After the wake".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    // It wakes as late as the other computer.
    time.store(after_the_lease(), Ordering::SeqCst);
    serve_until(&mut [&mut first, &mut third], |s| {
        s.iter().all(|s| s.prj.pages[0].name == "Before the sleep" && s.prj.pages[1].name == "After the wake") && s.iter().any(|s| s.is_host()) && s.iter().any(|s| s.follows_host())
    });
}

#[test]
fn a_host_on_a_share_that_cannot_check_its_lease_for_a_moment_does_not_refuse_the_guests_transaction() {
    let (_dir, manifest) = project_folder("share-io");
    let dir = manifest.parent().unwrap().to_path_buf();
    let mut first = open_on_share(&manifest);
    let name = first.prj.pages[0].name.clone();
    let sessions = dir.join(openecraft_core::store::local::SESSION_DIR);
    let away = dir.join("sessions-away");
    std::fs::rename(&sessions, &away).unwrap();
    std::fs::write(&sessions, b"").unwrap();
    // No answer: the guest sends it again instead of taking its step back.
    assert_eq!(first.apply_for_client(rename_page(&first.prj, &name, "Sent again"), ""), None);
    assert_eq!(first.prj.pages[0].name, name, "nothing applied");
    std::fs::remove_file(&sessions).unwrap();
    std::fs::rename(&away, &sessions).unwrap();
    assert!(matches!(first.apply_for_client(rename_page(&first.prj, &name, "Sent again"), ""), Some(Answer::Applied { .. })));
}

/// The page `id` named `name`.
fn named_page(id: u64, name: &str) -> openecraft_core::model::Page {
    let mut page = openecraft_core::model::Page::default();
    page.id = id;
    page.name = name.into();
    page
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
    use openecraft_core::model::SymbolInst;
    let dir = std::env::temp_dir().join(format!("openecraft-session-local-discard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &Project::default()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = open_folder(&manifest);
    s.prj.test_edit().pages[0].symbols.push(SymbolInst { id: 900_001, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    s.commit(true);
    let name = s.prj.pages[0].name.clone();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn)) else { panic!("applied") };
    s.edit(Origin::Editor, "rename", |p| p.info.name = "Discarded".into());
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
                    _ => unreachable!("answered by the listener"),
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

/// The lines the host had to fold when the guest opened the folder are the host's to fold.
#[test]
fn a_guest_asked_to_fold_writes_no_file_and_sees_the_fold_of_the_host() {
    let (_dir, manifest) = project_folder("guest-folds");
    let mut first = open_folder(&manifest);
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Not folded yet".into());
    first.journal.as_mut().unwrap().flush().unwrap();
    let mut second = open_folder(&manifest);
    assert!(second.follows_host() && second.unfolded_since.is_some());
    assert!(!second.fold_committed());
    assert_ne!(stored_page_name(&manifest), "Not folded yet");
    follow_first(&mut first, &mut second);

    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Of the guest".into());
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[0].name == "Of the guest" && !s[1].dirty());
    let (before, lacks) = second.written();
    assert!(lacks, "the host has the edit, the files do not");
    first.fold_now();
    let (after, lacks) = second.written();
    assert!(after != before && !lacks);
}

#[test]
fn a_step_the_host_took_without_an_answer_is_known_when_it_is_sent_again_and_those_behind_it_stay() {
    let (_dir, manifest) = project_folder("sent-again");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let steps = |s: &Session| s.history.log().entries().len();
    let before = steps(&first);
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Taken".into());
    let start = std::time::Instant::now();
    while first.prj.pages[0].name != "Taken" {
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
        first.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // The host goes on from there; its answer never reached the guest, which made a step meanwhile.
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "The host's".into());
    let mut joined = second.guest.take().unwrap();
    let taken = joined.unconfirmed[0].clone();
    joined.settle();
    second.edit(Origin::Editor, "rename", |p| p.pages[1].name = "Behind it".into());
    let behind = second.history.log().entries().last().map(|e| (e.seq, step_txn(e))).unwrap();
    joined.unconfirmed = vec![taken, behind];
    joined.mine.clear();
    joined.held.clear();
    joined.waiting = vec![Event::Gone(String::new())];
    second.guest = Some(joined);
    let names = |s: &Session| [s.prj.pages[0].name.clone(), s.prj.pages[1].name.clone()];
    serve_until(&mut [&mut first, &mut second], |s| s.iter().all(|s| names(s) == ["The host's", "Behind it"]) && !s[1].dirty());
    assert!(second.follows_host() && second.refused.is_empty());
    assert_eq!(steps(&first), before + 3, "each step once");
}

#[test]
fn a_host_on_a_share_answers_the_same_transaction_again_without_a_second_step() {
    let (_dir, manifest) = project_folder("share-known");
    let mut first = open_on_share(&manifest);
    let name = first.prj.pages[0].name.clone();
    let sent = named(rename_page(&first.prj, &name, "Once"));
    let Some(Answer::Applied { seq }) = first.apply_for_client(sent.clone(), "") else { panic!("applied") };
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Since".into());
    assert_eq!(first.apply_for_client(sent.clone(), ""), Some(Answer::AppliedBefore { seq }));
    assert_eq!(first.prj.pages[0].name, "Since");
    // The undo of the step is a step of its own.
    first.undo();
    first.undo();
    assert_eq!(first.prj.pages[0].name, name);
    let entries = first.history.log().entries().iter().filter(|e| e.txn.command == "rename_page").map(|e| step_txn(e).sent).collect::<Vec<_>>();
    assert_eq!(entries, [sent.sent.as_str(), ""]);
    // The program that takes over replayed the line and knows it too.
    first.journal.as_mut().unwrap().flush().unwrap();
    let mut third = open_on_share_with(&manifest, after_the_lease);
    assert!(third.is_host());
    assert_eq!(third.apply_for_client(sent.clone(), ""), Some(Answer::AppliedBefore { seq }));
}

#[test]
fn a_host_on_a_share_that_wakes_does_not_send_what_it_folded_before_the_takeover() {
    let (_dir, manifest) = project_folder("share-folded");
    let mut first = open_on_share(&manifest);
    let name = first.prj.pages[0].name.clone();
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Folded".into());
    first.fold_now();
    assert_eq!(stored_page_name(&manifest), "Folded");
    // Another computer takes the folder over and sets the value back.
    let mut third = open_on_share_with(&manifest, after_the_lease);
    assert!(third.is_host());
    third.edit(Origin::Editor, "rename", |p| p.pages[0].name = name.clone());
    first.leave_lost_host(ANNOUNCE_TRIES);
    assert!(first.guest.as_ref().is_some_and(|joined| joined.unconfirmed.is_empty()), "nothing to send again");
    serve_until(&mut [&mut first, &mut third], |s| s[0].prj.pages[0].name == name);
    assert_eq!(third.prj.pages[0].name, name);
}

#[test]
fn a_step_kept_while_the_share_failed_is_sent_to_the_next_host_that_did_not_read_it() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let (_dir, manifest) = project_folder("share-kept");
    let dir = manifest.parent().unwrap().to_path_buf();
    let sessions = dir.join(openecraft_core::store::local::SESSION_DIR);
    _ = std::fs::remove_dir_all(&sessions);
    std::fs::write(&sessions, b"").unwrap();
    let time = std::sync::Arc::new(AtomicU64::new(openecraft_core::uuid::now_ms()));
    let clock = std::sync::Arc::clone(&time);
    let mut first = open_on_share_with(&manifest, move || clock.load(Ordering::SeqCst));
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Kept".into());
    std::fs::remove_file(&sessions).unwrap();
    time.fetch_add(60_000, Ordering::SeqCst);
    first.serve_clients(true);
    assert!(first.is_host());
    // Another computer read its journal just before that line.
    let journal = first.journal.as_mut().unwrap();
    journal.flush().unwrap();
    journal::write_cut(&openecraft_core::fsys::Native, &dir, journal.client(), journal.session(), journal.seq() - 1).unwrap();
    let mut third = open_on_share_with(&manifest, after_the_lease);
    assert!(third.is_host() && third.prj.pages[0].name != "Kept");
    first.leave_lost_host(ANNOUNCE_TRIES);
    serve_until(&mut [&mut first, &mut third], |s| s[1].prj.pages[0].name == "Kept" && !s[0].dirty());
}

/// The folder of a Save as beside the window can be neither hosted nor joined when the project moves there, then another
/// program hosts it.
#[test]
fn the_edits_made_during_a_save_as_reach_the_program_that_hosts_the_new_folder_first() {
    let (dir, manifest) = project_folder("share-save-as");
    let mut first = open_on_share(&manifest);
    first.set_runner(Some(openecraft_jobs::Runner::new(|work| drop(std::thread::spawn(work)), || {})));
    let copy = dir.join("copy").join("copy.oecproj");
    // The project does not move yet.
    first.serving = true;
    assert!(first.save_as_beside(copy.to_str().unwrap()));
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Meanwhile".into());
    first.commit(true);
    first.wait_folded();
    let sessions = copy.with_file_name(openecraft_core::store::local::SESSION_DIR);
    _ = std::fs::remove_dir_all(&sessions);
    std::fs::write(&sessions, b"").unwrap();
    first.serving = false;
    assert!(first.finish_save_as());
    assert!(matches!(first.take_saved_as(), Some(Ok(_))) && first.unhosted.is_some());
    std::fs::remove_file(&sessions).unwrap();
    let mut third = open_on_share(&copy);
    assert!(third.is_host() && third.prj.pages[0].name != "Meanwhile");
    first.unhosted.as_mut().unwrap().at = 0;
    serve_until(&mut [&mut first, &mut third], |s| s[0].follows_host() && s[1].prj.pages[0].name == "Meanwhile");
}

/// A step that sets the pages whole, the first one renamed to `name`: its line does not hold them.
fn rename_whole(prj: &Project, name: &str) -> Txn {
    use openecraft_core::engine::FieldValue;
    let mut pages = prj.pages.clone();
    pages[0].name = name.into();
    let op = TypedOp::set_field(FieldValue::pages(prj.pages.clone()), FieldValue::pages(pages));
    assert!(op.is_whole_objects());
    named(Txn::new(ClientId(u64::from(prj.client)), Origin::Editor, "rename", 0, vec![Op::Typed(op)]))
}

#[test]
fn a_transaction_whose_line_lacks_its_values_is_applied_by_the_new_host_when_it_is_sent_again() {
    let (_dir, manifest) = project_folder("share-whole");
    let mut first = open_on_share(&manifest);
    let txn = rename_whole(&first.prj, "Whole");
    // The answer never reaches the guest, and the host goes before its fold.
    assert!(matches!(first.apply_for_client(txn.clone(), ""), Some(Answer::Applied { .. })));
    let mut third = open_on_share_with(&manifest, after_the_lease);
    assert!(third.is_host() && third.prj.pages[0].name != "Whole", "the replay does not have it");
    assert!(matches!(third.apply_for_client(txn.clone(), ""), Some(Answer::Applied { .. })));
    assert_eq!(third.prj.pages[0].name, "Whole");
    assert!(matches!(third.apply_for_client(txn, ""), Some(Answer::AppliedBefore { .. })), "it has it now");
}

#[test]
fn a_guest_that_takes_over_keeps_its_step_whose_line_lacks_its_values() {
    let (_dir, manifest) = project_folder("whole-kept");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    first.fold_now();
    let txn = rename_whole(&first.prj, "Whole");
    second.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Whole".into());
    // The host goes after its line and before its fold.
    let journal = first.journal.as_mut().unwrap();
    journal.record(&txn).unwrap();
    journal.flush().unwrap();
    kill(first);
    assert_ne!(stored_page_name(&manifest), "Whole");
    let mut joined = second.guest.take().unwrap();
    joined.settle();
    joined.unconfirmed = vec![(second.history.log().entries().last().unwrap().seq, txn)];
    (joined.mine, joined.held, joined.waiting) = (Default::default(), Default::default(), vec![Event::Gone(String::new())]);
    joined.recent.clear();
    second.guest = Some(joined);
    serve_until(&mut [&mut second], |s| s[0].is_host());
    assert_eq!(second.prj.pages[0].name, "Whole");
    second.fold_now();
    assert_eq!(stored_page_name(&manifest), "Whole");
}

#[cfg(windows)]
#[test]
fn the_user_is_told_which_segment_keeps_the_project_on_the_share_from_being_hosted() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_dir, manifest) = project_folder("share-segment-held");
    let dir = manifest.parent().unwrap().join(journal::DIR);
    std::fs::create_dir_all(&dir).unwrap();
    let segment = dir.join("9-2026-12-03-a1b2.jsonl");
    std::fs::write(&segment, "").unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&segment).unwrap();
    let mut s = open_on_share(&manifest);
    assert!(!s.is_host());
    assert!(s.replay_notes.iter().any(|n| n.contains("9-2026-12-03-a1b2.jsonl")), "{:?}", s.replay_notes);
    drop(held);
    s.unhosted.as_mut().unwrap().at = 0;
    assert!(s.retry_hosting() && s.is_host());
}

/// The first two pages renamed by the guest `second` in one step, the first then by the host's user Ann.
fn renamed_over_the_guest(tag: &str) -> (PathBuf, Session, Session, (String, String)) {
    let (_dir, manifest) = project_folder(tag);
    let mut first = open_folder(&manifest);
    first.writer.author = "Ann".into();
    first.journal.as_mut().unwrap().set_author("Ann");
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let names = (second.prj.pages[0].name.clone(), second.prj.pages[1].name.clone());
    second.edit(Origin::Editor, "rename", |p| {
        p.pages[0].name = "Mine 1".into();
        p.pages[1].name = "Mine 2".into();
    });
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[1].name == "Mine 2" && !s[1].dirty());
    first.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Theirs".into());
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages[0].name == "Theirs");
    (manifest, first, second, names)
}

#[test]
fn the_undo_of_a_guest_over_a_change_of_the_host_is_refused_naming_its_user() {
    let (_, mut first, mut second, names) = renamed_over_the_guest("undo-named");
    second.undo();
    let refused = std::mem::take(&mut second.refused).join("\n");
    assert!(refused.contains("Not undone: Ann (") && refused.contains("Undo the rest"), "{refused}");
    assert_eq!((second.prj.pages[0].name.as_str(), second.prj.pages[1].name.as_str()), ("Theirs", "Mine 2"));
    second.undo_rest();
    second.commit(true);
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages[1].name == names.1 && !s[1].dirty());
    assert_eq!((first.prj.pages[0].name.as_str(), second.prj.pages[0].name.as_str()), ("Theirs", "Theirs"));
    assert!(second.refused.is_empty(), "{:?}", second.refused);
}

#[test]
fn the_undo_of_a_guest_stays_refused_when_it_takes_the_folder_over() {
    let (_, first, mut second, _) = renamed_over_the_guest("undo-takeover");
    kill(first);
    serve_until(&mut [&mut second], |s| s[0].is_host());
    second.undo();
    let refused = std::mem::take(&mut second.refused).join("\n");
    assert!(refused.contains("Ann"), "{refused}");
    assert!(second.can_undo_rest());
}

#[test]
fn an_undo_over_the_step_of_another_computer_is_refused_after_a_restart_and_a_sync() {
    use openecraft_core::store::journal_history;
    let (_dir, manifest) = project_folder("undo-restart");
    let mut s = open_folder(&manifest);
    s.edit(Origin::Editor, "rename", |p| {
        p.pages[0].name = "Mine 1".into();
        p.pages[1].name = "Mine 2".into();
    });
    s.fold();
    let seq = s.journal.as_ref().unwrap().seq();
    let own = s.prj.client;
    drop(s);
    // Another computer opened the folder, changed the first page and closed it.
    let stored = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    let line = Line::at(seq + 1, own + 1, "c3d4", &rename_page(&stored, "Mine 1", "Theirs"), 1_796_256_300_000).by("Bob");
    let mut theirs = stored.clone();
    theirs.pages.iter_mut().take(1).for_each(|p| p.name = "Theirs".into());
    let folder = ProjectFolder::open(&manifest).unwrap();
    folder.load().unwrap();
    folder.save(&theirs).unwrap();
    journal_history::keep(&openecraft_core::fsys::Native, manifest.parent().unwrap(), &[line]).unwrap();
    let mut s = open_folder(&manifest);
    assert_eq!(s.prj.pages[0].name, "Theirs");
    // A sync clears the writes the opening read: the refusal stays.
    s.sync(|p| Project { client: p.client, ..p.clone() });
    s.undo();
    let refused = std::mem::take(&mut s.refused).join("\n");
    assert!(refused.contains("Bob (2026-12-03 00:05 UTC)"), "{refused}");
    s.undo_rest();
    assert_eq!(s.prj.pages[0].name, "Theirs");
    assert_ne!(s.prj.pages[1].name, "Mine 2");
}

#[test]
fn the_undo_of_a_guests_page_in_a_new_location_goes_on_after_the_host_added_another_location() {
    let (_dir, manifest) = project_folder("undo-location");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    follow_first(&mut first, &mut second);
    let add = |s: &mut Session, name: &str, location: &str| {
        s.edit(Origin::Editor, "add_page", |p| {
            let id = p.new_id();
            let mut page = named_page(id, name);
            page.location = location.into();
            p.pages.push(page);
            p.sync_structure_ids();
        });
    };
    let has = |s: &Session, location: &str| s.prj.structures.segments.iter().any(|x| x.identifier == location);
    add(&mut second, "Mine", "NEW1");
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.pages.iter().any(|p| p.name == "Mine") && !s[1].dirty());
    assert!(has(&first, "NEW1"));
    add(&mut first, "Theirs", "NEW2");
    serve_until(&mut [&mut first, &mut second], |s| s[1].prj.pages.iter().any(|p| p.name == "Theirs"));
    second.undo();
    assert!(second.refused.is_empty(), "{:?}", second.refused);
    assert!(!second.prj.pages.iter().any(|p| p.name == "Mine") && second.prj.pages.iter().any(|p| p.name == "Theirs"));
    assert!(!has(&second, "NEW1") && has(&second, "NEW2"));
}

#[test]
fn a_collected_file_of_the_guest_reaches_the_host_with_its_link() {
    let (_dir, manifest) = project_folder("collected");
    let mut first = open_folder(&manifest);
    let mut second = open_folder(&manifest);
    second.edit(Origin::Editor, "add_text", |p| p.pages[0].texts.push(openecraft_core::model::TextItem { id: 900_001, text: "See".into(), link: "docs/a.pdf".into(), ..Default::default() }));
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let command = plugins.command("embed_referenced_files").unwrap().clone();
    let file = openecraft_core::document::Document::new("a.pdf", b"%PDF");
    let args = serde_json::json!({ "contents": [{ "link": "docs/a.pdf", "name": file.name, "data": file.data.as_str() }] });
    second.run_command(&plugins, &command, Origin::Editor, args.as_object().unwrap()).unwrap();
    let link = |s: &Session| s.prj.pages[0].texts.last().unwrap().link.clone();
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.collected_files.len() == 1 && !s[1].dirty());
    assert_eq!((link(&first).as_str(), first.prj.collected_files[0].bytes().unwrap()), ("document:a.pdf", b"%PDF".to_vec()));
    second.undo();
    serve_until(&mut [&mut first, &mut second], |s| s[0].prj.collected_files.is_empty() && !s[1].dirty());
    assert_eq!(link(&first), "docs/a.pdf");
}
