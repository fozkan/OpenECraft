use super::*;
use crate::engine::journal::Line;
use crate::engine::{ClientId, Origin};
use crate::fsys::Native;
use std::time::Instant;

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-local-{tag}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The key of the user of this program.
fn own_key() -> String {
    share::peer::device().unwrap().public()
}

/// How long [`answering`] waits for the requests of a test.
const ANSWERING: Duration = Duration::from_secs(60);

fn host(dir: &Path) -> Host {
    Host::start(crate::fsys::native(), dir, 3, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().expect("nobody hosts it")
}

/// Answers the requests of `host` on another thread by `answer`, until `n` are answered or
/// [`ANSWERING`] passed (the test then sees fewer).
fn answering(host: Host, n: usize, answer: impl Fn(&Request) -> Answer + Send + 'static) -> JoinHandle<(Host, Vec<Request>)> {
    std::thread::spawn(move || {
        let (mut seen, start) = (Vec::new(), Instant::now());
        while seen.len() < n && start.elapsed() < ANSWERING {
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
        _ => unreachable!("answered by the listener"),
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
    client.via = Via::Local { secret: share::wire::Secret::random().unwrap(), admission: None };
    assert!(matches!(client.fold(), Err(Failed::OtherKey(why)) if why.contains("key")));
    assert!(first.poll().is_empty(), "the host never sees it");
    // A program that speaks lines of JSON with the key (the protocol before) gets nothing either.
    let announced: Announcement = serde_json::from_slice(&std::fs::read(dir.join(SESSION_DIR).join(LOCAL_FILE)).unwrap()).unwrap();
    let mut plain = TcpStream::connect(("127.0.0.1", first.port())).unwrap();
    std::io::Write::write_all(&mut plain, format!("{{\"v\":1,\"key\":\"{}\",\"request\":\"fold\"}}\n", announced.key).as_bytes()).unwrap();
    drop(plain);
    std::thread::sleep(Duration::from_millis(50));
    assert!(first.poll().is_empty());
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
    let (a, b) = (Awaited::new(&client.awaited_name()), Awaited::new(&client.awaited_name()));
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
fn a_host_of_a_computer_with_no_name_is_never_taken_for_one_of_this_program() {
    let secret = share::wire::Secret::random().unwrap();
    let file = SessionFile { key: secret.to_text(), address: "10.0.0.7:40123".into(), device: own_key(), pid: std::process::id(), ..SessionFile::default() };
    // Neither computer knows its name: the same process number says nothing.
    assert_eq!(Client::on_share_at(&file, "", None).unwrap().host.pid, 0);
    let named = SessionFile { computer: "PC-1".into(), ..file };
    assert_eq!(Client::on_share_at(&named, "pc-1", None).unwrap().host.pid, std::process::id());
    assert_eq!(Client::on_share_at(&named, "pc-2", None).unwrap().host.pid, 0);
}

#[test]
fn a_guest_knows_a_host_of_its_own_program_where_the_computer_has_no_name() {
    let dir = folder("own-host");
    let first = host(&dir);
    let Ok(Join::Joined(client)) = Client::join_to_read(&Native, &dir) else { panic!("joins the host") };
    // As the session file of a share names it on a Mac: no computer, so no number of a program.
    let file = SessionFile { key: client.host.key.clone(), address: format!("127.0.0.1:{}", first.port()), device: own_key(), ..SessionFile::default() };
    let unnamed = Client::on_share_at(&file, "", None).unwrap();
    assert!(unnamed.host.pid == 0 && unnamed.is_of_this_program() && client.is_of_this_program());
    // Another program has another key, whatever number it names.
    let other = SessionFile { key: share::wire::Secret::random().unwrap().to_text(), pid: client.host.pid, computer: "PC-1".into(), ..file };
    assert!(!Client::on_share_at(&other, "pc-1", None).unwrap().is_of_this_program());
    drop(first);
    assert!(!unnamed.is_of_this_program(), "a host that went is none");
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_listener_serves_a_bounded_number_of_connections_at_once() {
    let dir = folder("flood");
    let first = host(&dir);
    // Connections that never send anything (a port scanner, a stuck program, another user of a
    // terminal server without the key).
    let flood: Vec<TcpStream> = (0..MAX_CONNECTIONS + 40).filter_map(|_| TcpStream::connect(("127.0.0.1", first.port())).ok()).collect();
    let start = Instant::now();
    while first.connections() < MAX_HANDSHAKES && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(first.connections(), MAX_HANDSHAKES, "one thread each, up to the bound of handshakes, also on this computer");
    // A program with the key still gets in: the oldest handshake past the grace gives way.
    std::thread::sleep(HANDSHAKE_GRACE);
    let serving = answering(first, 1, |_| Answer::Folded { seq: 0 });
    let Ok(Join::Joined(client)) = Client::join_to_read(&Native, &dir) else { panic!("joins the host") };
    assert_eq!(client.fold(), Ok(0));
    let (first, _) = serving.join().unwrap();
    drop(flood);
    let start = Instant::now();
    while first.connections() > 0 {
        assert!(start.elapsed() < Duration::from_secs(10), "the threads end with their connections");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(first);
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_debug_form_of_a_client_on_a_share_hides_the_key_of_its_host() {
    let secret = share::wire::Secret::random().unwrap();
    let file = SessionFile { key: secret.to_text(), address: "10.0.0.7:40123".into(), device: own_key(), computer: "PC-1".into(), ..SessionFile::default() };
    let client = Client::on_share_at(&file, "pc-2", None).unwrap();
    let shown = format!("{:?}", client.host);
    assert!(!shown.contains(&secret.to_text()) && shown.contains("40123"), "{shown}");
}

#[test]
fn a_program_that_listens_at_the_port_of_the_host_without_its_key_gets_nothing_and_is_not_believed() {
    let dir = folder("impostor");
    let first = host(&dir);
    let Ok(Join::Joined(client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    let key = serde_json::from_slice::<Announcement>(&std::fs::read(dir.join(SESSION_DIR).join(LOCAL_FILE)).unwrap()).unwrap().key;
    // Another user of the computer takes the port (the host is gone, or of another computer
    // whose lock a share shows): it reads what comes and answers as the host would.
    drop(first);
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, client.host.port)) else { return };
    let impostor = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut seen = vec![0u8; 4096];
        let n = std::io::Read::read(&mut stream, &mut seen).unwrap_or(0);
        _ = std::io::Write::write_all(&mut stream, b"{\"folded\":{\"seq\":99}}\n");
        _ = std::io::Write::write_all(&mut stream, &[0u8; 64]);
        seen.truncate(n);
        seen
    });
    assert!(client.fold().is_err(), "an answer that does not prove the key is not believed");
    let seen = impostor.join().unwrap();
    assert!(!seen.is_empty() && !seen.windows(key.len()).any(|w| w == key.as_bytes()), "the key never crosses the connection");
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_session_file_of_another_computer_is_not_joined_on_this_one() {
    let secret = share::wire::Secret::random().unwrap();
    let file = |computer: &str| Announcement { v: VERSION, port: 40123, key: secret.to_text(), device: own_key(), client: 3, session: "a1b2".into(), app: "editor".into(), pid: 7, computer: computer.into() };
    assert!(Client::local(file("PC-1"), "pc-1").is_ok());
    assert!(Client::local(file("PC-2"), "pc-1").is_err(), "its port is on that computer: this one would ask whoever listens at it here");
    assert!(Client::local(file(""), "pc-1").is_err());
    assert!(Client::local(file(""), "").is_ok(), "a computer without a name (macOS) joins its own hosts");
    // The session file of an older program: its key is not one of this version.
    assert!(Client::local(Announcement { key: "0123456789abcdef0123456789abcdef".into(), ..file("PC-1") }, "pc-1").is_err());
}

#[test]
fn connections_that_have_not_proved_the_key_take_a_bounded_share_of_the_listener() {
    let handshakes: Handshakes = Arc::default();
    let address = |n: u8| IpAddr::V4(Ipv4Addr::new(10, 0, 0, n));
    let cut: Arc<Mutex<Vec<(u8, usize)>>> = Arc::default();
    let t0 = std::time::SystemTime::now();
    let grace = HANDSHAKE_GRACE;
    let start = |handshakes: &Handshakes, n: u8, i: usize, at: Duration| {
        let cut = Arc::clone(&cut);
        Shaking::start(handshakes, address(n), t0 + at, HANDSHAKES_PER_ADDRESS, move || cut.lock().unwrap().push((n, i)))
    };
    let first: Vec<Shaking> = (0..HANDSHAKES_PER_ADDRESS).map(|i| start(&handshakes, 1, i, Duration::ZERO).unwrap()).collect();
    // A new one of an address that holds its share is closed at once while they are young.
    assert!(start(&handshakes, 1, 98, grace / 5).is_none());
    assert!(cut.lock().unwrap().is_empty());
    // Past the grace it cuts off that address's oldest.
    let newest = start(&handshakes, 1, 99, grace).unwrap();
    assert_eq!(*cut.lock().unwrap(), [(1, 0)], "one address holds no more, and the newest stays");
    let again = start(&handshakes, 1, 100, grace).unwrap();
    assert_eq!(cut.lock().unwrap()[1], (1, 1));
    // Those cut off count until their threads end: an address that reconnects ever so fast
    // holds no more than twice its share of the listener.
    assert!(start(&handshakes, 1, 101, grace * 10).is_none());
    drop(first);
    let last = start(&handshakes, 1, 102, grace * 10).unwrap();
    assert_eq!(cut.lock().unwrap()[2], (1, 99));
    drop((newest, again, last));
    assert!(handshakes.lock().unwrap().shaking.is_empty(), "a handshake that ended counts no more");

    // When all of them hold the rest, a new one cuts off the oldest of all past the grace.
    let all: Handshakes = Arc::default();
    cut.lock().unwrap().clear();
    let others: Vec<Shaking> = (1..=(MAX_HANDSHAKES / HANDSHAKES_PER_ADDRESS) as u8).flat_map(|n| (0..HANDSHAKES_PER_ADDRESS).map(move |i| (n, i))).map(|(n, i)| start(&all, n, i, Duration::ZERO).unwrap()).collect();
    assert!(start(&all, 200, 0, grace / 5).is_none(), "no young one is cut off");
    let guest = start(&all, 200, 1, grace).unwrap();
    assert_eq!(*cut.lock().unwrap(), [(1, 0)], "the slowest gives way to a guest, which is not refused");
    // An IPv6 network of 64 bits is one address.
    let v6 = |last: u16| IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 1, 0, 0, 0, last));
    let near: Vec<Shaking> = (1..=2).map(|last| Shaking::start(&all, v6(last), t0 + grace, HANDSHAKES_PER_ADDRESS, || {}).unwrap()).collect();
    assert!(Shaking::start(&all, v6(3), t0 + grace, HANDSHAKES_PER_ADDRESS, || {}).is_none());
    const { assert!(2 * MAX_HANDSHAKES < MAX_CONNECTIONS) };
    drop((others, guest, near));
    assert!(all.lock().unwrap().shaking.is_empty());
}

#[test]
fn a_handshake_is_not_cut_off_by_peers_of_other_addresses_that_reconnect_while_it_is_young() {
    let handshakes: Handshakes = Arc::default();
    let address = |n: u8| IpAddr::V4(Ipv4Addr::new(10, 0, 0, n));
    let t0 = std::time::SystemTime::now();
    let guest_cut = Arc::new(AtomicBool::new(false));
    let cutting = Arc::clone(&guest_cut);
    let guest = Shaking::start(&handshakes, address(200), t0, HANDSHAKES_PER_ADDRESS, move || cutting.store(true, Ordering::SeqCst)).unwrap();
    // Nine machines without the key, each reconnecting again and again within the grace.
    let mut flood = Vec::new();
    for round in 0..50 {
        let now = t0 + HANDSHAKE_GRACE * round / 50;
        flood.extend((1..=9).filter_map(|n| Shaking::start(&handshakes, address(n), now, HANDSHAKES_PER_ADDRESS, || {})));
    }
    assert!(!guest_cut.load(Ordering::SeqCst), "the guest's handshake is cut off by a flood");
    // One that takes longer than the grace gives way.
    flood.extend(Shaking::start(&handshakes, address(10), t0 + HANDSHAKE_GRACE, HANDSHAKES_PER_ADDRESS, || {}));
    assert!(guest_cut.load(Ordering::SeqCst));
    drop((guest, flood));
}

#[test]
fn a_program_of_this_computer_that_wrote_no_admission_cannot_change_the_project() {
    let dir = folder("admission");
    let first = host(&dir);
    let serving = answering(first, 2, |request| match request {
        Request::Apply(_) => Answer::Applied { seq: 1 },
        _ => Answer::Folded { seq: 0 },
    });
    let Ok(Join::Joined(admitted)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    let txn = Txn::new(ClientId(3), Origin::Cli, "rename", 7, Vec::new());
    // A user who may only read the folder reads the key of its session file too.
    let reader = Client::local((*admitted.host).clone(), &share::computer()).unwrap();
    assert!(matches!(reader.apply(&txn), Err(Failed::NotAdmitted(_))));
    assert_eq!(reader.fold(), Ok(0), "a fold writes only what the host journaled");
    assert_eq!(admitted.apply(&txn), Ok(1));
    let (first, seen) = serving.join().unwrap();
    assert_eq!(seen.iter().filter(|r| matches!(r, Request::Apply(_))).count(), 1, "the reader's transaction never reaches the host: {seen:?}");
    drop(first);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_commit_of_git_leaves_no_admission_in_the_folder() {
    let dir = folder("commit-admission");
    let first = host(&dir);
    let serving = answering(first, 2, |_| Answer::Folded { seq: 0 });
    for _ in 0..2 {
        assert_eq!(fold_before_commit(&Native, &dir), Ok(0), "the host folds");
    }
    let (first, seen) = serving.join().unwrap();
    assert_eq!(seen.len(), 2);
    let left = std::fs::read_dir(dir.join(SESSION_DIR).join(LOCAL_GUESTS)).map_or(0, |d| d.count());
    assert_eq!(left, 0, "a fold needs no admission");
    drop(first);
    _ = std::fs::remove_dir_all(dir);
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
        let host = Announcement { v: VERSION, port: 1, key: wire::Secret::random().unwrap().to_text(), device: own_key(), client: 3, session: "a1b2".into(), app: "editor".into(), pid: 1, computer: share::computer() };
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
}

#[test]
fn a_request_without_an_admission_is_read_no_further_than_a_short_one_and_an_address_holds_few_places() {
    let dir = folder("unadmitted");
    let first = host(&dir);
    let serving = answering(first, 1, |_| Answer::Applied { seq: 1 });
    let Ok(Join::Joined(client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    let Via::Local { secret, .. } = &client.via else { panic!("on this computer") };
    // Who holds only the key announces a long request: the host closes before it reads it.
    let mut sealed = wire::connect(TcpStream::connect(("127.0.0.1", client.host.port)).unwrap(), secret, &share::peer::device().unwrap()).unwrap();
    let body = vec![b' '; UNADMITTED + 1];
    sealed.send(&serde_json::to_vec(&Head { v: VERSION, len: body.len() as u64, ..Head::default() }).unwrap()).unwrap();
    assert!(matches!(heard(&mut sealed), Ok(Word::Go)));
    _ = sealed.send(&body);
    assert!(sealed.receive().map_or(true, |answer| answer.is_none()), "no answer: closed unread");
    // A guest that could write sends one as long, and a reader is told at once that it may not.
    let long = Txn::new(ClientId(3), Origin::Cli, &"x".repeat(UNADMITTED), 7, Vec::new());
    assert_eq!(client.apply(&long), Ok(1));
    let reader = Client::local((*client.host).clone(), &share::computer()).unwrap();
    assert!(matches!(reader.apply(&long), Err(Failed::NotAdmitted(_))));
    let (first, _) = serving.join().unwrap();
    drop(first);
    // On a share an address holds a bounded number of places once it proved the key.
    let proved: Proved = Arc::default();
    let at = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7));
    let places: Vec<Place> = (0..CONNECTIONS_PER_ADDRESS).map(|_| Place::take(&proved, at).unwrap()).collect();
    assert!(Place::take(&proved, at).is_none());
    assert!(Place::take(&proved, IpAddr::V4(Ipv4Addr::new(10, 0, 0, 8))).is_some(), "other addresses are not held up");
    drop(places);
    assert!(Place::take(&proved, at).is_some(), "a place is given back when its connection ends");
    _ = std::fs::remove_dir_all(dir);
}

/// A program of another user on this computer (a terminal server) that joins the host of `dir`.
fn another(dir: &Path, device: &Arc<share::peer::Device>, edit: bool) -> Client {
    let Ok(Join::Joined(client)) = Client::join_to_read(&Native, dir) else { panic!("joins the host") };
    let mut client = client.with_device(Arc::clone(device));
    if edit {
        client.admit(&Native);
    }
    client
}

fn device_of(user: &str) -> Arc<share::peer::Device> {
    Arc::new(share::peer::Device::generate(user, "PC-2").unwrap())
}

/// The request `client` begins with a fold: the code it shows and the request its host shows.
fn begins(client: &Client, approvals: &share::peer::Approvals) -> share::peer::JoinRequest {
    let Err(Failed::Waiting(code, _)) = client.fold() else { panic!("waits for the host's user") };
    let shown = approvals.pending(uuid::now_ms()).pop().unwrap();
    assert_eq!(shown.code, code, "the same code on both screens");
    assert_eq!(shown.peer, client.device().peer());
    shown
}

#[test]
fn another_user_waits_until_the_hosts_user_lets_it_in_once_for_the_role_it_opened_with() {
    use share::peer::Role;
    let dir = folder("approve");
    let first = host(&dir);
    let approvals = Arc::clone(&first.approvals);
    let serving = std::thread::spawn(move || {
        let (mut authors, start) = (Vec::new(), Instant::now());
        while authors.len() < 5 && start.elapsed() < ANSWERING {
            for incoming in first.poll() {
                authors.push(incoming.author.clone());
                let answer = if matches!(incoming.request, Request::Fold) { Answer::Folded { seq: 0 } } else { Answer::Applied { seq: 1 } };
                incoming.answer(answer);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        (first, authors)
    });
    let now = uuid::now_ms;
    let txn = Txn::new(ClientId(3), Origin::Cli, "edit", 7, Vec::new());
    // A program of the same user on this computer: nobody is asked.
    let Ok(Join::Joined(mut own)) = Client::join(&Native, &dir) else { panic!("joins the host") };
    own.author = "Ann".into();
    assert_eq!(own.apply(&txn), Ok(1));
    assert!(approvals.pending(now()).is_empty());
    // Another user of this computer waits, with the code both screens show, the same while it asks again.
    let bob_is = device_of("bob");
    let mut bob = another(&dir, &bob_is, false);
    bob.author = "Ann".into();
    let request = begins(&bob, &approvals);
    assert_eq!(request.role, Role::Reader);
    for _ in 0..3 {
        assert!(begins(&bob, &approvals).is(&request), "one request, one code, however many connections");
    }
    assert_eq!(approvals.pending(now()).len(), 1);
    assert_eq!(bob.host_peer().map(|p| p.key), Some(own_key()), "the guest learns who hosts");
    let (_, recognition, shown) = bob.host_seen().unwrap();
    assert_eq!((recognition, shown.as_str()), (share::peer::Recognition::New, request.code.as_str()));
    assert!(own.host_seen().is_none(), "a host of the same user is no one to check");
    assert!(approvals.approve(&request, now()));
    assert_eq!(bob.fold(), Ok(0));
    // A reader that turns editor is asked for again. Its change is longer than what a host reads
    // of a computer that is not let in: it is not sent before, and arrives after.
    bob.admit(&Native);
    let long = Txn::new(ClientId(3), Origin::Cli, &"x".repeat(2 * UNADMITTED), 7, Vec::new());
    assert!(matches!(bob.apply(&long), Err(Failed::Waiting(..))));
    let request = approvals.pending(now()).pop().unwrap();
    assert_eq!(request.role, Role::Editor);
    assert!(approvals.approve(&request, now()));
    assert_eq!(bob.apply(&long), Ok(1));
    // One opened to edit asks as an editor with its first request, and only once.
    let carol = another(&dir, &device_of("carol"), true);
    let request = begins(&carol, &approvals);
    assert_eq!(request.role, Role::Editor);
    assert!(approvals.approve(&request, now()));
    assert_eq!(carol.fold(), Ok(0));
    assert_eq!(carol.apply(&txn), Ok(1), "no second question at the first change");
    // Its admission shown over the connection of another key admits nothing, without asking.
    let mallory = bob.clone().with_device(device_of("bob"));
    assert!(matches!(mallory.apply(&txn), Err(Failed::NotAdmitted(_))));
    // One denied is kept out for a while.
    let eve = another(&dir, &device_of("eve"), true);
    assert!(approvals.deny(&begins(&eve, &approvals), now()));
    assert!(matches!(eve.apply(&txn), Err(Failed::Denied(_))));
    assert!(matches!(eve.fold(), Err(Failed::Denied(_))));
    let (first, authors) = serving.join().unwrap();
    // The line of another user names its proved key, whatever name it claims.
    let bobs = format!("Ann [{}]", &bob_is.public()[..16]);
    let carols = format!("carol [{}]", &carol.device().public()[..16]);
    assert_eq!(authors, ["Ann".to_string(), bobs.clone(), bobs, carols.clone(), carols], "only what was let in reached the host");
    drop(first);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_program_of_the_hosts_user_answers_the_requests_of_a_host_without_a_window_and_no_other_does() {
    let dir = folder("answers");
    let first = host(&dir);
    let approvals = Arc::clone(&first.approvals);
    let serving = answering(first, 2, |_| Answer::Folded { seq: 0 });
    let (bob, carol) = (another(&dir, &device_of("bob"), false), another(&dir, &device_of("carol"), false));
    let request = begins(&bob, &approvals);
    assert!(approvals.approve(&request, uuid::now_ms()));
    assert_eq!(bob.fold(), Ok(0));
    let request = begins(&carol, &approvals);
    // A guest that is let in neither sees nor answers the requests of others.
    assert!(matches!(bob.join_requests(), Err(Failed::Denied(_))));
    assert!(matches!(bob.answer_join(request.clone(), true), Err(Failed::Denied(_))));
    // The command line of the host's user does.
    let Ok(Join::Joined(own)) = Client::join_to_read(&Native, &dir) else { panic!("joins the host") };
    assert_eq!(own.join_requests().unwrap().iter().map(|r| &r.code).collect::<Vec<_>>(), [&request.code]);
    assert_eq!(own.answer_join(request.clone(), true), Ok(true));
    assert_eq!(own.answer_join(request, true), Ok(false), "it waits no more");
    assert_eq!(carol.fold(), Ok(0));
    drop(serving.join().unwrap());
    _ = std::fs::remove_dir_all(dir);
}

/// The head of a fold of a program that has no admission.
fn head_of_a_fold() -> Vec<u8> {
    serde_json::to_vec(&Head { v: VERSION, len: 6, ..Head::default() }).unwrap()
}

#[test]
fn a_guest_is_bound_to_its_number_before_it_learns_the_hosts() {
    let dir = folder("commits");
    let first = host(&dir);
    let eve = another(&dir, &device_of("eve"), false);
    let Via::Local { secret, .. } = &eve.via else { panic!("on this computer") };
    let connect = || {
        let mut sealed = wire::connect(TcpStream::connect(("127.0.0.1", first.port())).unwrap(), secret, eve.device()).unwrap();
        sealed.send(&head_of_a_fold()).unwrap();
        sealed
    };
    // It commits to one number, learns the host's and shows another, whose code it likes better.
    let (own, eves) = (own_key(), eve.device().public());
    let joining = share::peer::Joining { host: &own, guest: &eves, admission: None };
    let mut sealed = connect();
    assert!(matches!(heard(&mut sealed), Ok(Word::Commit)));
    sealed.send(&joining.commitment(&[1; 32])).unwrap();
    assert!(matches!(heard(&mut sealed), Ok(Word::Number(_))));
    sealed.send(&[2; 32]).unwrap();
    assert!(heard(&mut sealed).is_err(), "closed without an answer");
    assert!(first.approvals.pending(uuid::now_ms()).is_empty(), "the host's user is shown nothing");
    // It gets no other number for a while: each is one try at a code.
    let mut again = connect();
    assert!(matches!(heard(&mut again), Ok(Word::Done(Answer::Later))));
    drop(first);
    _ = std::fs::remove_dir_all(dir);
}

/// A program that answers at the address of a host as `device`, each connection by `answer`, until it says false.
fn fake_host(device: Arc<share::peer::Device>, secret: wire::Secret, answer: impl Fn(&mut wire::Sealed) -> bool + Send + 'static) -> (SessionFile, JoinHandle<()>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let file = SessionFile { key: secret.to_text(), device: device.public(), address: format!("127.0.0.1:{}", listener.local_addr().unwrap().port()), ..SessionFile::default() };
    let thread = std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Ok(mut sealed) = wire::accept(stream, &secret, &device) else { continue };
            if !answer(&mut sealed) {
                return;
            }
        }
    });
    (file, thread)
}

#[test]
fn a_guest_gives_a_host_few_numbers_in_a_minute() {
    // A program that has the guest make codes until one fits: it takes each number and asks for the next.
    let numbers = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&numbers);
    let (file, _) = fake_host(device_of("eve"), wire::Secret::random().unwrap(), move |sealed| {
        _ = sealed.receive();
        say(sealed, &Word::Commit).unwrap();
        if sealed.receive().is_ok_and(|commitment| commitment.is_some()) {
            say(sealed, &Word::Number("07".repeat(32))).unwrap();
            assert_eq!(sealed.receive().unwrap().map(|number| number.len()), Some(32));
            counted.fetch_add(1, Ordering::SeqCst);
            say(sealed, &Word::Done(Answer::Later)).unwrap();
        }
        true
    });
    // Each try is of a new client, as when the program reads the session file again and rejoins.
    let bob = device_of("bob");
    for _ in 0..share::peer::MAX_NUMBERS + 4 {
        let guest = Client::on_share_at(&file, "", None).unwrap().with_device(Arc::clone(&bob));
        assert!(matches!(guest.fold(), Err(Failed::Waiting(code, _)) if code.is_empty()), "a request that is not shown has no code");
    }
    assert_eq!(numbers.load(Ordering::SeqCst), share::peer::MAX_NUMBERS);
}

#[test]
fn each_connection_is_to_the_device_of_the_session_file() {
    // The host answers once; then a program that holds the same key of the session file has its port.
    let (ann, eve) = (device_of("ann"), device_of("eve"));
    let secret = wire::Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let file = SessionFile { key: secret.to_text(), device: ann.public(), address: format!("127.0.0.1:{}", listener.local_addr().unwrap().port()), ..SessionFile::default() };
    let hosting = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut sealed = wire::accept(stream, &secret, &ann).unwrap();
        sealed.receive().unwrap();
        say(&mut sealed, &Word::Go).unwrap();
        sealed.receive().unwrap();
        sealed.send(&serde_json::to_vec(&Answer::Folded { seq: 1 }).unwrap()).unwrap();
        let (stream, _) = listener.accept().unwrap();
        let mut sealed = wire::accept(stream, &secret, &eve).unwrap();
        sealed.receive().ok().flatten()
    });
    let guest = Client::on_share_at(&file, "", None).unwrap();
    assert_eq!(guest.fold(), Ok(1));
    assert!(matches!(guest.fold(), Err(Failed::OtherKey(_))), "checked again, not once");
    assert_eq!(hosting.join().unwrap(), None, "the other one gets not even the head of a request");
    // A session file without a device names no host.
    assert!(Client::on_share_at(&SessionFile { device: String::new(), ..file }, "", None).is_none());
}

#[test]
fn a_long_request_of_a_computer_that_is_not_let_in_is_answered_before_it_is_read() {
    let dir = folder("before-the-body");
    let first = host(&dir);
    let eve = another(&dir, &device_of("eve"), true);
    let Via::Local { secret, admission } = &eve.via else { panic!("on this computer") };
    let mut sealed = wire::connect(TcpStream::connect(("127.0.0.1", first.port())).unwrap(), secret, eve.device()).unwrap();
    // It may write to the folder and announces a change of 512 MB: it hears the answer first.
    let key = admission.as_ref().unwrap().token();
    sealed.send(&serde_json::to_vec(&Head { v: VERSION, len: 512 << 20, key, changes: true, ..Head::default() }).unwrap()).unwrap();
    assert!(matches!(heard(&mut sealed), Ok(Word::Commit)));
    // What it sends instead of its number is read no further than a number is long.
    sealed.send(&[0; 33]).unwrap();
    assert!(heard(&mut sealed).is_err(), "closed");
    assert!(first.poll().is_empty());
    drop(first);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_program_sends_nothing_to_a_host_the_keys_met_warn_of_until_its_user_confirms_it() {
    use share::peer::{Device, Recognition};
    let dir = folder("confirm");
    let first = host(&dir);
    let join = || {
        let Ok(Join::Joined(client)) = Client::join(&Native, &dir) else { panic!("joins the host") };
        client
    };
    let new_host = || Device::generate("alice", "PC-1").unwrap().peer();
    let warned = |host: &share::peer::Peer, code: &str| Some((host.clone(), Recognition::DoubleCheck { like: "alice (PC-1)".into() }, code.to_string()));
    // A program without a window is held too, and tells how to confirm: by the whole key.
    let (one, two, three) = (new_host(), new_host(), new_host());
    let client = join();
    let Err(Failed::Waiting(code, why)) = client.hold(warned(&one, "654 321")) else { panic!("held without a window") };
    assert_eq!(code, "654 321");
    assert!(why.contains(&format!("--confirm-host {}", one.key)) && why.contains("share_confirm_host") && why.contains("alice (PC-1)"), "{why}");
    assert!(!share::peer::confirm_host_key("654 321"), "a code of the moment confirms nobody");
    assert!(client.hold(warned(&one, "654 321")).is_err());
    assert!(share::peer::confirm_host_key(&one.key));
    assert_eq!(client.hold(warned(&one, "111 222")), Ok(()), "confirmed, whatever its code is now");
    assert!(client.hold(warned(&two, "654 321")).is_err(), "another host with the same names and the same code is not");
    let client = join().asking_to_confirm();
    assert_eq!(client.hold(Some((two.clone(), Recognition::New, "123 456".into()))), Ok(()), "a new host takes no click");
    let client = join().asking_to_confirm();
    let Err(Failed::Waiting(code, why)) = client.hold(warned(&three, "123 456")) else { panic!("held") };
    assert_eq!(code, "123 456");
    assert!(why.contains("as editor") && why.contains("123 456"), "{why}");
    assert!(matches!(client.hold(warned(&three, "")), Err(Failed::Waiting(_, why)) if why.contains(&three.key)), "without a code its key is compared");
    let Some(((shown, _, _), edits)) = client.host_to_confirm() else { panic!("waits for its user") };
    assert_eq!((shown, edits), (three.clone(), true));
    // The click is for the host that was shown.
    client.confirm_host(&two.key);
    assert!(client.host_to_confirm().is_some() && client.hold(warned(&three, "123 456")).is_err());
    client.confirm_host(&three.key);
    assert!(client.host_to_confirm().is_none());
    assert_eq!(client.hold(warned(&three, "123 456")), Ok(()), "confirmed once for the session");
    assert_eq!(join().hold(warned(&three, "123 456")), Ok(()), "and for the run");
    drop(first);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_editor_that_left_is_asked_for_again_but_not_for_a_new_connection_of_one_run() {
    use share::peer::Role;
    let dir = folder("rejoin");
    let first = host(&dir);
    let approvals = Arc::clone(&first.approvals);
    let serving = answering(first, 3, |_| Answer::Folded { seq: 0 });
    let device = device_of("bob");
    let join = |edit: bool| another(&dir, &device, edit);
    let approve = |client: &Client| {
        let request = begins(client, &approvals);
        assert_eq!(request.role, Role::Editor);
        assert!(approvals.approve(&request, uuid::now_ms()));
        assert_eq!(client.fold(), Ok(0));
    };
    let admissions = || std::fs::read_dir(dir.join(SESSION_DIR).join(LOCAL_GUESTS)).unwrap().count();
    let (stay, window) = (share::Stay::new(&dir), share::Stay::new(&dir));
    approve(&join(true));
    let again = join(true);
    assert_eq!(again.fold(), Ok(0), "a new connection of the same run");
    // Its admission shown by another key of the same names is none.
    let mallory = again.clone().with_device(device_of("bob"));
    assert!(matches!(mallory.fold(), Err(Failed::Waiting(..))), "not let in");
    let request = approvals.pending(uuid::now_ms()).pop().unwrap();
    assert_eq!(request.role, Role::Reader);
    assert!(approvals.deny(&request, uuid::now_ms()));
    // One window of two closes: the other goes on. With the last one the admission ends.
    drop(window);
    assert_eq!(admissions(), 1);
    drop(stay);
    assert_eq!(admissions(), 0);
    approve(&join(true));
    assert!(matches!(join(false).fold(), Err(Failed::Waiting(..))), "an approved editor is no remembered reader");
    let (first, _) = serving.join().unwrap();
    drop(first);
    // The same program hosts the folder again: the run it let in goes on without a question.
    let again = host(&dir);
    again.approvals().take_editors(&approvals);
    let serving = answering(again, 1, |_| Answer::Folded { seq: 0 });
    assert_eq!(join(true).fold(), Ok(0), "a new connection to the host that came back");
    let (again, _) = serving.join().unwrap();
    drop(again);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_host_that_did_not_take_the_request_gives_no_answer_to_it_and_is_not_met() {
    use share::peer::MAX_NUMBERS;
    let txn = Txn::new(ClientId(3), Origin::Cli, "edit", 7, Vec::new());
    let false_ones = || [Answer::Folded { seq: 5 }, Answer::Applied { seq: 6 }, Answer::Since { epoch: 1, txns: vec![(7, Txn::new(ClientId(3), Origin::Cli, "forged", 7, Vec::new()))] }, Answer::Gap { epoch: 1, floor: 0 }];
    // At once, or in the place of the host's number.
    for begins in [false, true] {
        let answers = Mutex::new(false_ones().to_vec());
        let (file, _) = fake_host(device_of("eve"), wire::Secret::random().unwrap(), move |sealed| {
            _ = sealed.receive();
            if begins {
                say(sealed, &Word::Commit).unwrap();
                _ = sealed.receive();
            }
            let answer = answers.lock().unwrap().remove(0);
            say(sealed, &Word::Done(answer)).unwrap();
            true
        });
        const { assert!(MAX_NUMBERS > 4) };
        let guest = Client::on_share_at(&file, "", None).unwrap().with_device(device_of("bob"));
        assert!(matches!(guest.fold(), Err(Failed::Unanswered(_))));
        assert!(matches!(guest.apply(&txn), Err(Failed::Unanswered(_))));
        assert!(matches!(guest.since(0, 1), Err(Failed::Unanswered(_))));
        assert!(matches!(guest.since(0, 1), Err(Failed::Unanswered(_))));
        assert_eq!(*guest.peers.recorded.lock().unwrap(), None, "its key is not among those met");
    }
    // What a host may say before: none of it lets the guest in. Taken, it is met.
    let words = Mutex::new(vec![Word::Go, Word::Done(Answer::NotAdmitted), Word::Done(Answer::Denied), Word::Done(Answer::Refused("older".into()))]);
    let (file, _) = fake_host(device_of("ann"), wire::Secret::random().unwrap(), move |sealed| {
        _ = sealed.receive();
        let word = words.lock().unwrap().pop().unwrap();
        say(sealed, &word).unwrap();
        if matches!(word, Word::Go) {
            _ = sealed.receive();
            sealed.send(&serde_json::to_vec(&Answer::Folded { seq: 5 }).unwrap()).unwrap();
        }
        true
    });
    let guest = Client::on_share_at(&file, "", None).unwrap().with_device(device_of("bob"));
    assert!(matches!(guest.fold(), Err(Failed::Refused(_))));
    assert!(matches!(guest.fold(), Err(Failed::Denied(_))));
    assert!(matches!(guest.fold(), Err(Failed::NotAdmitted(_))));
    assert_eq!(*guest.peers.recorded.lock().unwrap(), None);
    assert_eq!(guest.fold(), Ok(5));
    assert_eq!(*guest.peers.recorded.lock().unwrap(), Some(file.device));
}

#[test]
fn a_host_that_closes_the_connection_before_its_first_word_is_busy_not_gone() {
    let connections = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&connections);
    // After the handshake (its address has its places taken), also once it read the head.
    let (file, _) = fake_host(device_of("ann"), wire::Secret::random().unwrap(), move |sealed| {
        let n = counted.fetch_add(1, Ordering::SeqCst);
        if n % 2 == 1 {
            _ = sealed.receive();
        }
        if n >= 5 {
            _ = say(sealed, &Word::Done(Answer::Refused("taken".into())));
        }
        true
    });
    let guest = Client::on_share_at(&file, "", None).unwrap().with_device(device_of("bob"));
    assert!(matches!(guest.fold(), Err(Failed::Refused(why)) if why.contains("taken")));
    assert_eq!(connections.load(Ordering::SeqCst), 6);
}

#[test]
fn a_change_that_comes_or_waits_after_the_stay_of_its_editor_ended_is_not_done() {
    let dir = folder("ended-stay");
    let first = host(&dir);
    let approvals = Arc::clone(&first.approvals);
    let bob = another(&dir, &device_of("bob"), true);
    let request = begins(&bob, &approvals);
    assert!(approvals.approve(&request, uuid::now_ms()));
    let Via::Local { secret, admission } = &bob.via else { panic!("on this computer") };
    let key = admission.as_ref().unwrap().token();
    let body = serde_json::to_vec(&Request::Apply(Txn::new(ClientId(3), Origin::Cli, "edit", 7, Vec::new()))).unwrap();
    // The host lets the change come before it reads it.
    let let_through = || {
        let mut sealed = wire::connect(TcpStream::connect(("127.0.0.1", first.port())).unwrap(), secret, bob.device()).unwrap();
        sealed.send(&serde_json::to_vec(&Head { v: VERSION, len: body.len() as u64, key: key.clone(), changes: true, ..Head::default() }).unwrap()).unwrap();
        assert!(matches!(heard(&mut sealed), Ok(Word::Go)));
        sealed
    };
    let arrived = || {
        let start = Instant::now();
        loop {
            if let Some(incoming) = first.poll().pop() {
                return incoming;
            }
            assert!(start.elapsed() < ANSWERING, "passed on");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let answer = |sealed: &mut wire::Sealed| serde_json::from_slice::<Answer>(&sealed.receive().unwrap().unwrap()).unwrap();
    // One waits for the busy host, the body of another is under way, one more is taken in time.
    let (mut taken, mut waiting, mut coming) = (let_through(), let_through(), let_through());
    taken.send(&body).unwrap();
    let in_time = arrived();
    assert!(in_time.reply.take(), "an editor that is let in");
    in_time.answer(Answer::Applied { seq: 1 });
    assert_eq!(answer(&mut taken), Answer::Applied { seq: 1 });
    waiting.send(&body).unwrap();
    let waits = arrived();
    assert!(approvals.end_editor(&approvals.editors(uuid::now_ms())[0], uuid::now_ms()));
    coming.send(&body).unwrap();
    for (incoming, sealed) in [(waits, &mut waiting), (arrived(), &mut coming)] {
        assert!(!incoming.reply.take(), "the host does nothing of it");
        assert_eq!(answer(sealed), Answer::Denied);
    }
    drop(first);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_change_whose_admission_went_while_it_came_is_not_passed_on() {
    let dir = folder("ended-admission");
    let guests = dir.join(SESSION_DIR).join(LOCAL_GUESTS);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let secret = wire::Secret::random().unwrap();
    let mut admit = Admit::at(Arc::new(Native), guests.clone());
    admit.ttl = Duration::ZERO;
    let guard = Guard::Lock { fs: Arc::new(Native), file: dir.join(SESSION_DIR).join(LOCAL_FILE), guests: guests.clone(), lock: None };
    let first = Host::listening(listener, Listening::new(secret.clone(), admit, false, &dir).unwrap(), guard, 0, Arc::new(|| {}), ANSWERING).unwrap();
    // A program of the same user: nobody is asked, only its admission counts.
    let device = share::peer::device().unwrap();
    let admission = share::Admission::of(&Native, &guests, &device).unwrap();
    let body = serde_json::to_vec(&Request::Apply(Txn::new(ClientId(3), Origin::Cli, "edit", 7, Vec::new()))).unwrap();
    let mut sealed = wire::connect(TcpStream::connect(("127.0.0.1", port)).unwrap(), &secret, &device).unwrap();
    sealed.send(&serde_json::to_vec(&Head { v: VERSION, len: body.len() as u64, key: admission.token(), changes: true, ..Head::default() }).unwrap()).unwrap();
    assert!(matches!(heard(&mut sealed), Ok(Word::Go)));
    std::fs::remove_file(guests.join(admission.token())).unwrap();
    sealed.send(&body).unwrap();
    sealed.stream().set_read_timeout(Some(ANSWERING / 2)).unwrap();
    assert_eq!(serde_json::from_slice::<Answer>(&sealed.receive().unwrap().unwrap()).unwrap(), Answer::NotAdmitted);
    assert!(first.poll().is_empty());
    drop(first);
    _ = std::fs::remove_dir_all(dir);
}
