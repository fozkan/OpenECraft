use super::*;
use crate::engine::journal::Line;
use crate::engine::{ClientId, Origin};
use crate::fsys::Native;

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-local-{tag}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn host(dir: &Path) -> Host {
    Host::start(crate::fsys::native(), dir, 3, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().expect("nobody hosts it")
}

/// Answers the requests of `host` on another thread by `answer`, until `n` are answered.
fn answering(host: Host, n: usize, answer: impl Fn(&Request) -> Answer + Send + 'static) -> JoinHandle<(Host, Vec<Request>)> {
    std::thread::spawn(move || {
        let mut seen = Vec::new();
        while seen.len() < n {
            for incoming in host.poll() {
                let a = answer(&incoming.request);
                seen.push(incoming.request.clone());
                incoming.answer(a);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        (host, seen)
    })
}

#[test]
fn the_first_program_hosts_and_the_next_joins_it() {
    let dir = folder("join");
    assert!(matches!(Client::join(&Native, &dir), Ok(Join::Alone)), "nobody hosts it yet");
    let first = host(&dir);
    assert!(is_hosted(&Native, &dir));
    assert!(Host::start(crate::fsys::native(), &dir, 4, "c3d4", 0, "editor", Arc::new(|| {})).unwrap().is_none(), "a second program does not host");
    let Ok(Join::Joined(client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    assert_eq!((client.host.port, client.host.client, client.host.session.as_str()), (first.port(), 3, "a1b2"));
    let txn = Txn::new(ClientId(3), Origin::Cli, "rename_page", 7, Vec::new());
    let serving = answering(first, 3, |r| match r {
        Request::Fold => Answer::Folded { seq: 41 },
        Request::Apply(t) if t.command == "rename_page" => Answer::Applied { seq: 42 },
        Request::Apply(_) => Answer::Refused("stale".into()),
        Request::Since { .. } => unreachable!("answered by the listener"),
    });
    assert_eq!(client.fold(), Ok(41));
    assert_eq!(client.apply(&txn), Ok(42));
    let other = Txn { command: "other".into(), ..txn.clone() };
    assert!(client.apply(&other).unwrap_err().to_string().contains("stale"));
    let (first, seen) = serving.join().unwrap();
    assert_eq!(seen, [Request::Fold, Request::Apply(txn), Request::Apply(other)], "the transaction arrives as it was sent");
    drop(first);
    assert!(!is_hosted(&Native, &dir) && !dir.join(SESSION_DIR).join(LOCAL_FILE).exists(), "the lock and the session file go with the host");
    assert!(matches!(Client::join(&Native, &dir), Ok(Join::Alone)));
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_request_without_the_key_is_refused() {
    let dir = folder("key");
    let first = host(&dir);
    let Ok(Join::Joined(mut client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    client.host.key = "guessed".into();
    assert!(matches!(client.fold(), Err(Failed::Refused(why)) if why.contains("key")));
    assert!(first.poll().is_empty(), "the host never sees it");
    drop(first);
    // A host that is gone does not answer.
    assert!(matches!(client.fold(), Err(Failed::Unanswered(_))));
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_commit_waits_for_the_fold_of_the_host_and_is_refused_while_transactions_wait() {
    let dir = folder("commit");
    assert_eq!(fold_before_commit(&Native, &dir), Ok(0), "no journal: nothing waits");
    // A program killed before its fold left a line.
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, Vec::new());
    std::fs::create_dir_all(dir.join(journal::DIR)).unwrap();
    std::fs::write(dir.join(journal::DIR).join("1-2026-12-03-dead.jsonl"), Line::at(5, 1, "dead", &txn, 0).to_json()).unwrap();
    let refused = fold_before_commit(&Native, &dir).unwrap_err();
    assert!(refused.contains("ended before"), "{refused}");
    // A host folds on request: the journal holds nothing after its fold.
    let first = host(&dir);
    let folder = dir.clone();
    let serving = answering(first, 1, move |_| {
        journal::write_seq(&Native, &folder, 5).unwrap();
        std::fs::remove_file(folder.join(journal::DIR).join("1-2026-12-03-dead.jsonl")).unwrap();
        Answer::Folded { seq: 5 }
    });
    assert_eq!(fold_before_commit(&Native, &dir), Ok(5));
    let (first, _) = serving.join().unwrap();
    // A host that does not answer while a line waits: refused with why.
    std::fs::write(dir.join(journal::DIR).join("1-2026-12-03-dead.jsonl"), Line::at(6, 1, "dead", &txn, 0).to_json()).unwrap();
    let serving = answering(first, 1, |_| Answer::Refused("disk full".into()));
    let refused = fold_before_commit(&Native, &dir).unwrap_err();
    assert!(refused.contains("disk full"), "{refused}");
    drop(serving.join().unwrap());
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_request_not_taken_in_time_is_withdrawn_and_one_taken_is_answered_however_long_it_takes() {
    let dir = folder("withdrawn");
    let wait = Duration::from_millis(200);
    let first = Host::start_waiting(crate::fsys::native(), &dir, 3, "a1b2", 0, "editor", Arc::new(|| {}), wait).unwrap().unwrap();
    let Ok(Join::Joined(client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    // Nobody takes it: the client hears that the host does not answer, and the host must not do it.
    assert!(matches!(client.fold(), Err(Failed::Unanswered(_))));
    let late = first.poll();
    assert_eq!(late.len(), 1);
    assert!(late[0].reply.withdrawn() && !late[0].reply.take(), "withdrawn: never done");
    drop(late);
    // Taken in time and answered after the wait: the client gets the answer.
    let txn = Txn::new(ClientId(3), Origin::Cli, "rename_page", 7, Vec::new());
    let serving = std::thread::spawn(move || loop {
        if let Some(incoming) = first.poll().pop() {
            assert!(incoming.reply.take());
            std::thread::sleep(wait * 3);
            assert!(!incoming.reply.withdrawn());
            incoming.answer(Answer::Applied { seq: 9 });
            return first;
        }
        std::thread::sleep(Duration::from_millis(5));
    });
    assert_eq!(client.apply(&txn), Ok(9));
    drop(serving.join().unwrap());
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_host_counts_the_requests_of_guests_of_this_program_it_has_not_answered() {
    let dir = folder("awaited");
    let first = host(&dir);
    let Ok(Join::Joined(client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    assert_eq!(PROGRAM.get(), Some(&client.host.pid));
    assert_eq!(first.awaited(), 0);
    let (a, b) = (Awaited::new(&client.host.key), Awaited::new(&client.host.key));
    let elsewhere = Awaited::new("another host");
    assert_eq!(first.awaited(), 2);
    drop(a);
    assert_eq!(first.awaited(), 1);
    drop((b, elsewhere));
    assert_eq!(first.awaited(), 0);
    drop(first);
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_drawing_of_a_page_deleted_at_the_host_is_kept_for_the_undo() {
    use crate::store::{ProjectFolderStore, ProjectStore};
    let dir = folder("deleted-page");
    let manifest = dir.join("Plant.oecproj");
    // A page with a drawing of its own, so that it has a graphics file to remove.
    let mut drawn = crate::sample::demo_project();
    let id = drawn.new_id();
    drawn.pages[0].graphics_mut().shapes_mut().push(crate::model::Shape { id, ..Default::default() });
    ProjectFolderStore::create(&manifest, &drawn).unwrap();
    let prj = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    let index = prj.pages.iter().position(|pg| pg.graphics_on_disk().is_some() && pg.id == drawn.pages[0].id).unwrap();
    let page = prj.pages[index].clone();
    assert!(page.graphics_if_loaded().is_none());
    let delete = TypedOp::Delete { at: crate::engine::Place { parent: crate::engine::PROJECT, index }, object: Object::Page(Box::new(page.clone())) };
    let first = host(&dir);
    let Ok(Join::Joined(client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    let files = [format!("{}.json", page.id), format!("{}.graphics.json", page.id)].map(|name| dir.join("pages").join(name));
    let serving = answering(first, 1, move |_| {
        files.iter().for_each(|f| std::fs::remove_file(f).unwrap());
        Answer::Applied { seq: 1 }
    });
    assert_eq!(client.apply(&Txn::new(ClientId(3), Origin::Mcp, "delete_page", 7, vec![Op::Typed(delete)])), Ok(1));
    drop(serving.join().unwrap());
    assert!(page.graphics_if_loaded().is_some(), "shared with the undo step");
    assert!(serde_json::to_string(&page).is_ok(), "the undo can send it");
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_program_waits_for_the_session_file_of_a_host_that_starts_just_now() {
    let dir = folder("starting");
    let held = Native.try_hold(&dir.join(LOCK_FILE)).unwrap().expect("nobody hosts it");
    assert!(Client::join(&Native, &dir).is_err(), "locked, but its file is not written yet");
    let late = dir.clone();
    let writing = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        let host = Announcement { v: VERSION, port: 1, key: "k".into(), client: 3, session: "a1b2".into(), app: "editor".into(), pid: 1 };
        Native.create_dir_all(&late.join(SESSION_DIR)).unwrap();
        Native.write_atomic(&late.join(SESSION_DIR).join(LOCAL_FILE), &serde_json::to_vec(&host).unwrap()).unwrap();
    });
    let Ok(Join::Joined(client)) = Client::join_waiting(&Native, &dir) else { panic!("joins the host") };
    assert_eq!(client.host.session, "a1b2");
    writing.join().unwrap();
    // The host was killed and left its file: the next one has a file of its own.
    drop(held);
    let next = host(&dir);
    let Ok(Join::Joined(client)) = Client::join_waiting(&Native, &dir) else { panic!("joins the host") };
    assert_eq!(client.host.port, next.port());
    drop(next);
    _ = std::fs::remove_dir_all(dir);
}
