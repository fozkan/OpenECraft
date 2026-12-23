//! Programs on one computer that open the same project folder (plan 3.26 PR 5,
//! `docs/architecture/collaboration.md`, "Several programs on one computer"): the first
//! holds [`LOCK_FILE`] with the lock of the operating system and is the host ([`Host`]): it
//! listens on 127.0.0.1 and names its port and a key in [`SESSION_DIR`]`/`[`LOCAL_FILE`].
//! A program that opens the folder next joins it as a client ([`Client::join`]): it asks
//! the host to fold its journal before it reads the files ([`Request::Fold`]), and sends
//! its transactions to the host ([`Request::Apply`]), which puts them in order, applies
//! them to its project and writes them to its journal: one journal per folder. The
//! pre-commit hook of git asks the same fold ([`fold_before_commit`]).
//!
//! A request is one line of JSON with the key of the host, its answer one line back.
//! The listener only passes the requests on ([`Host::poll`]): the program that owns the
//! project answers them on its own thread, so a request waits while the program is busy; one
//! the program does not take in time ([`Reply::take`]) is withdrawn and never done.
//! Not in the browser: it has no sockets (its tabs meet through a channel of the browser).
//!
//! A program that stays (a second editor) follows the host ([`guest::Guest`]): the host
//! publishes every transaction it journaled ([`Host::publish`]), on the disk before a guest
//! sees it, and the listener answers [`Request::Since`] itself, waiting a moment for the
//! next one. When the host goes, a guest takes over: it hosts the folder, replays what the
//! old host's journal holds and journals the transactions the old host never confirmed.

use super::{journal, replay};
use crate::engine::{Object, Op, Txn, TypedOp};
use crate::fsys::{FileSystem, Fs};
use crate::uuid;
use openecraft_i18n::{io_error, tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

pub mod guest;

/// The file the host holds locked, in the project folder.
pub const LOCK_FILE: &str = ".lock";
/// The folder of the session files in the project folder.
pub const SESSION_DIR: &str = ".session";
/// The session file of a host on this computer, in [`SESSION_DIR`].
pub const LOCAL_FILE: &str = "local.json";
/// The version of the requests and answers.
pub const VERSION: u32 = 1;

/// How long a client waits for the host to connect.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a request waits for the host to take it ([`Reply::take`]): the host answers on
/// its own thread and may be busy. Not taken by then, it is withdrawn and never done.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a client waits for an answer: a request the host took is answered after its
/// work (a fold of its journal), however long the wait for it was.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(600);
/// How often and how long apart a client looks for the session file of a host that starts
/// just now ([`Client::join_waiting`]).
const JOIN_TRIES: u32 = 50;
const JOIN_PAUSE: Duration = Duration::from_millis(20);
/// How often a host tries again to take the lock, and how long apart: a program that only
/// asks whether the folder is hosted ([`is_hosted`]) keeps it from the host for a moment.
const HOLD_TRIES: u32 = 3;
const HOLD_PAUSE: Duration = Duration::from_millis(1);
/// The longest request (a transaction that sets whole fields).
const MAX_REQUEST: u64 = 512 << 20;
/// How long the listener waits for a transaction to publish before it answers [`Request::Since`] with none.
const SINCE_WAIT: Duration = Duration::from_secs(1);
/// How long after its last [`Request::Since`] a guest counts as following ([`Host::has_guests`]).
const GUEST_SEEN: Duration = Duration::from_secs(5);
/// The transactions the host keeps for its guests; a guest further behind reads the files again.
const KEPT: usize = 4096;

/// Called by the listener for every request: the owner of the host answers it on its thread (a repaint).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The content of the session file of a host ([`LOCAL_FILE`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Announcement {
    pub v: u32,
    pub port: u16,
    /// A request without it is refused: only who can read the folder joins.
    pub key: String,
    /// The client number and the editing session of the host's journal.
    pub client: u16,
    pub session: String,
    /// The program (`editor`).
    pub app: String,
    /// The number of the program that hosts ([`program_number`]; not the ID of its process:
    /// std has no process in the browser).
    pub pid: u32,
}

/// The number of this program in the session files of its hosts, drawn once from the file
/// system.
static PROGRAM: OnceLock<u32> = OnceLock::new();

fn program_number(fs: &dyn FileSystem) -> u32 {
    *PROGRAM.get_or_init(|| fs.nonce() as u32)
}

/// What a client asks the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// Fold the journal into the files now (before a client reads them, before a commit of git).
    Fold,
    /// Apply this transaction of the client as the next one of the project and journal it.
    Apply(Txn),
    /// The transactions the host journaled after the number `after` in its `epoch`
    /// ([`Host::publish`]); answered by the listener, which waits a moment for one.
    Since { after: u64, epoch: u64 },
}

/// The host's answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The files hold every transaction up to this number.
    Folded { seq: u64 },
    /// The transaction is applied and in the journal (on the disk) under this number.
    Applied { seq: u64 },
    /// Not done, and why (a value changed by the host meanwhile, a fold that failed), in the host's language.
    Refused(String),
    /// The transactions after the number asked, in order, each on the disk already.
    Since { epoch: u64, txns: Vec<(u64, Txn)> },
    /// The host cannot give the transactions asked (another epoch, kept no longer, a change of
    /// whole fields): the guest reads the files after a fold, and goes on after `floor` in `epoch`.
    Gap { epoch: u64, floor: u64 },
}

/// The transactions a host published for its guests ([`Host::publish`]).
struct Published {
    /// Raised when the host cannot give a transaction as ops: guests of an older epoch read the files again.
    epoch: u64,
    /// The guests read the files for the transactions up to this number.
    floor: u64,
    txns: VecDeque<(u64, Txn)>,
    /// The last [`Request::Since`] of a guest.
    seen: Option<SystemTime>,
    /// The clock of the host: that of its file system (std has none in the browser).
    fs: Fs,
}

type Shared = Arc<(Mutex<Published>, Condvar)>;

/// Answers [`Request::Since`] from what the host published, waiting up to `wait` for a transaction after `after`.
fn since(shared: &Shared, after: u64, epoch: u64, wait: Duration) -> Answer {
    let (lock, published) = &**shared;
    let Ok(mut p) = lock.lock() else { return Answer::Refused(String::new()) };
    let now = p.fs.now();
    p.seen = Some(now);
    let deadline = now + wait;
    loop {
        if p.epoch != epoch || after < p.floor {
            return Answer::Gap { epoch: p.epoch, floor: p.floor };
        }
        let txns: Vec<(u64, Txn)> = p.txns.iter().filter(|(seq, _)| *seq > after).cloned().collect();
        let left = deadline.duration_since(p.fs.now()).unwrap_or_default();
        if !txns.is_empty() || left.is_zero() {
            return Answer::Since { epoch, txns };
        }
        p = match published.wait_timeout(p, left) {
            Ok((p, _)) => p,
            Err(_) => return Answer::Refused(String::new()),
        };
    }
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    v: u32,
    key: String,
    /// Who made the transaction, for its line in the journal ([`Client::author`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    author: String,
    request: Request,
}

/// A request of a client, waiting for its answer.
pub struct Incoming {
    pub request: Request,
    /// The author the client names; empty: that of the host.
    pub author: String,
    pub reply: Reply,
}

impl Incoming {
    pub fn answer(self, answer: Answer) {
        self.reply.answer(answer);
    }
}

/// Where the answer to a request goes; dropped without one, the client hears that the host does not answer.
pub struct Reply {
    tx: Sender<Answer>,
    state: Arc<AtomicU8>,
}

/// The states of a request: waiting for the host, taken by it, withdrawn by the listener.
const WAITING: u8 = 0;
const TAKEN: u8 = 1;
const WITHDRAWN: u8 = 2;

impl Reply {
    /// Takes the request before it is done; false when it waited too long and was withdrawn
    /// (the client heard that the host does not answer): it must not be done then.
    pub fn take(&self) -> bool {
        match self.state.compare_exchange(WAITING, TAKEN, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => true,
            Err(state) => state == TAKEN,
        }
    }

    /// Whether the request was withdrawn ([`Reply::take`]).
    pub fn withdrawn(&self) -> bool {
        self.state.load(Ordering::SeqCst) == WITHDRAWN
    }

    pub fn answer(self, answer: Answer) {
        _ = self.tx.send(answer);
    }
}

/// The requests guests of this program sent to a host of this program that it has not
/// answered yet, by the key of the host ([`Awaited`]).
static AWAITED: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

/// A request of a guest to a host of the same program (a folder open in two of its
/// windows), from when it is sent until it is answered or dropped: the guest no longer
/// waits for it when it closes, so the host answers it before it closes ([`Host::awaited`]).
pub struct Awaited {
    key: String,
}

impl Awaited {
    pub fn new(key: &str) -> Awaited {
        if let Ok(mut awaited) = AWAITED.lock() {
            *awaited.entry(key.to_string()).or_default() += 1;
        }
        Awaited { key: key.to_string() }
    }
}

impl Drop for Awaited {
    fn drop(&mut self) {
        let Ok(mut awaited) = AWAITED.lock() else { return };
        if let Some(n) = awaited.get_mut(&self.key) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                awaited.remove(&self.key);
            }
        }
    }
}

/// The host of a project folder on this computer: holds [`LOCK_FILE`], listens on
/// 127.0.0.1 and has its session file; all go with it.
pub struct Host {
    incoming: Receiver<Incoming>,
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    fs: Fs,
    file: PathBuf,
    lock: Option<Box<dyn Send>>,
    published: Shared,
    key: String,
}

impl Host {
    /// Hosts the project folder `project_dir` for the journal of `client` and `session`,
    /// whose last line has the number `seq`; none when another program hosts it (holds
    /// [`LOCK_FILE`]). `wake` is called for every request but [`Request::Since`].
    pub fn start(fs: Fs, project_dir: &Path, client: u16, session: &str, seq: u64, app: &str, wake: Wake) -> io::Result<Option<Host>> {
        Host::start_waiting(fs, project_dir, client, session, seq, app, wake, ANSWER_TIMEOUT)
    }

    /// [`Host::start`] where a request not taken within `wait` is withdrawn.
    #[allow(clippy::too_many_arguments)]
    fn start_waiting(fs: Fs, project_dir: &Path, client: u16, session: &str, seq: u64, app: &str, wake: Wake, wait: Duration) -> io::Result<Option<Host>> {
        if !fs.stat(project_dir)?.is_dir {
            return Err(io::Error::new(io::ErrorKind::NotADirectory, project_dir.display().to_string()));
        }
        let mut lock = fs.try_hold(&project_dir.join(LOCK_FILE))?;
        for _ in 0..HOLD_TRIES {
            if lock.is_some() {
                break;
            }
            std::thread::sleep(HOLD_PAUSE);
            lock = fs.try_hold(&project_dir.join(LOCK_FILE))?;
        }
        let Some(lock) = lock else { return Ok(None) };
        let file = project_dir.join(SESSION_DIR).join(LOCAL_FILE);
        // Left by a host that was killed: a client must not take it for the file of this one.
        _ = fs.remove_file(&file);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let key = format!("{:016x}{:016x}", uuid::random(), uuid::random());
        let announced = Announcement { v: VERSION, port, key: key.clone(), client, session: session.to_string(), app: app.to_string(), pid: program_number(&*fs) };
        fs.create_dir_all(&project_dir.join(SESSION_DIR))?;
        fs.write_atomic(&file, &serde_json::to_vec_pretty(&announced).map_err(io::Error::other)?)?;
        let (tx, incoming) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let published: Shared = Arc::new((Mutex::new(Published { epoch: 1, floor: seq, txns: VecDeque::new(), seen: None, fs: fs.clone() }), Condvar::new()));
        let shared = Arc::clone(&published);
        let listening = key.clone();
        let thread = std::thread::Builder::new().name("local-host".into()).spawn(move || listen(&listener, &listening, &tx, &wake, &stopped, &shared, wait))?;
        Ok(Some(Host { incoming, port, stop, thread: Some(thread), fs, file, lock: Some(lock), published, key }))
    }

    /// The requests that arrived, oldest first.
    pub fn poll(&self) -> Vec<Incoming> {
        self.incoming.try_iter().collect()
    }

    /// Gives the guests the transaction `txn` the journal holds under `seq`, on the disk
    /// already. One that sets whole fields, whose values the journal does not hold, makes
    /// them read the files again ([`Host::reset`]).
    pub fn publish(&self, seq: u64, txn: &Txn) {
        if txn.ops.iter().any(|op| !matches!(op, Op::Typed(t) if !t.is_whole_objects())) {
            return self.reset(seq);
        }
        self.change(|p| {
            p.txns.push_back((seq, txn.clone()));
            while p.txns.len() > KEPT {
                if let Some((dropped, _)) = p.txns.pop_front() {
                    p.floor = dropped;
                }
            }
        });
    }

    /// The guests read the files again for what the host has up to `seq` (a change the
    /// journal holds no values of, a line it could not take, a replay).
    pub fn reset(&self, seq: u64) {
        self.change(|p| {
            p.epoch += 1;
            p.floor = seq;
            p.txns.clear();
        });
    }

    fn change(&self, f: impl FnOnce(&mut Published)) {
        let (lock, published) = &*self.published;
        if let Ok(mut p) = lock.lock() {
            f(&mut p);
        }
        published.notify_all();
    }

    /// Whether a guest follows the host now: its transactions then reach the disk before it
    /// publishes them, since the guests act on them.
    pub fn has_guests(&self) -> bool {
        self.published.0.lock().is_ok_and(|p| p.seen.is_some_and(|at| !p.fs.now().duration_since(at).is_ok_and(|since| since >= GUEST_SEEN)))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The requests guests of this program sent that the host has not answered yet ([`Awaited`]).
    pub fn awaited(&self) -> usize {
        AWAITED.lock().map_or(0, |awaited| awaited.get(&self.key).copied().unwrap_or(0))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the listener from its wait for a connection.
        _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), CONNECT_TIMEOUT);
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
        _ = self.fs.remove_file(&self.file);
        drop(self.lock.take());
    }
}

/// The listener: one thread per connection, each passing its requests on.
fn listen(listener: &TcpListener, key: &str, tx: &Sender<Incoming>, wake: &Wake, stop: &AtomicBool, published: &Shared, wait: Duration) {
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else { continue };
        let (key, tx, wake, published) = (key.to_string(), tx.clone(), Arc::clone(wake), Arc::clone(published));
        _ = std::thread::Builder::new().name("local-client".into()).spawn(move || serve(stream, &key, &tx, &wake, &published, wait));
    }
}

/// Answers the requests of one connection, a line each, until it closes.
fn serve(stream: TcpStream, key: &str, tx: &Sender<Incoming>, wake: &Wake, published: &Shared, wait: Duration) {
    let Ok(mut out) = stream.try_clone() else { return };
    let mut lines = BufReader::new(stream.take(MAX_REQUEST));
    loop {
        let mut line = String::new();
        match lines.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let answer = match serde_json::from_str::<Envelope>(&line) {
            Ok(e) if e.key != key => Answer::Refused(tr("The request does not carry the key of the session file").to_string()),
            Ok(e) if e.v > VERSION => Answer::Refused(tr_fmt!("The request is of version {}, newer than this program reads ({})", e.v, VERSION)),
            Ok(Envelope { request: Request::Since { after, epoch }, .. }) => since(published, after, epoch, SINCE_WAIT),
            Ok(e) => {
                let (reply, answered) = mpsc::channel();
                let state = Arc::new(AtomicU8::new(WAITING));
                if tx.send(Incoming { request: e.request, author: e.author, reply: Reply { tx: reply, state: Arc::clone(&state) } }).is_err() {
                    return;
                }
                wake();
                match answered.recv_timeout(wait) {
                    Ok(answer) => answer,
                    // Not taken in time: withdrawn, so that the host never does what the client heard it did not.
                    Err(RecvTimeoutError::Timeout) if state.compare_exchange(WAITING, WITHDRAWN, Ordering::SeqCst, Ordering::SeqCst).is_ok() => return,
                    // Taken: answered after its work.
                    Err(RecvTimeoutError::Timeout) => match answered.recv() {
                        Ok(answer) => answer,
                        Err(_) => return,
                    },
                    // The host went without an answer.
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            Err(e) => Answer::Refused(e.to_string()),
        };
        let Ok(mut bytes) = serde_json::to_vec(&answer) else { return };
        bytes.push(b'\n');
        if out.write_all(&bytes).and_then(|()| out.flush()).is_err() {
            return;
        }
    }
}

/// Whether a program on this computer hosts the project folder `project_dir` now.
pub fn is_hosted(fs: &dyn FileSystem, project_dir: &Path) -> bool {
    fs.is_held(&project_dir.join(LOCK_FILE))
}

/// What a program finds that opens a project folder.
pub enum Join {
    /// No program hosts it: this one works alone.
    Alone,
    /// A program hosts it: the requests go to it.
    Joined(Client),
}

/// A program that joined the host of a project folder.
#[derive(Clone)]
pub struct Client {
    pub host: Announcement,
    /// Who the lines of the transactions sent name as their author; empty: the author of the host.
    pub author: String,
}

impl Client {
    /// Joins the host of the project folder `project_dir`, if a program hosts it; an error
    /// when one does but its session file cannot be read (the program cannot join then).
    pub fn join(fs: &dyn FileSystem, project_dir: &Path) -> Result<Join, String> {
        if !is_hosted(fs, project_dir) {
            return Ok(Join::Alone);
        }
        let file = project_dir.join(SESSION_DIR).join(LOCAL_FILE);
        let host = fs.read(&file).map_err(|e| io_error(&e)).and_then(|bytes| serde_json::from_slice::<Announcement>(&bytes).map_err(|e| e.to_string()));
        match host {
            Ok(host) => Ok(Join::Joined(Client { host, author: String::new() })),
            Err(e) => Err(tr_fmt!("Another program has the project open, but its session file cannot be read: {}", e)),
        }
    }

    /// [`Client::join`] that waits a moment for the session file: a host that starts just now
    /// holds the lock before it wrote the file, and one that ends removed it already.
    pub fn join_waiting(fs: &dyn FileSystem, project_dir: &Path) -> Result<Join, String> {
        for _ in 0..JOIN_TRIES {
            if let Ok(found) = Client::join(fs, project_dir) {
                return Ok(found);
            }
            std::thread::sleep(JOIN_PAUSE);
        }
        Client::join(fs, project_dir)
    }

    /// Asks the host to fold its journal into the files; the last folded number.
    pub fn fold(&self) -> Result<u64, Failed> {
        match self.ask(Request::Fold)? {
            Answer::Folded { seq } => Ok(seq),
            other => Err(refused(other)),
        }
    }

    /// Sends `txn` to the host, which applies and journals it; its number there. The drawings of
    /// deleted pages are loaded first: the host removes their files, and an undo here needs them.
    pub fn apply(&self, txn: &Txn) -> Result<u64, Failed> {
        for op in &txn.ops {
            if let Op::Typed(TypedOp::Delete { object: Object::Page(page), .. }) = op {
                page.graphics();
            }
        }
        match self.ask(Request::Apply(txn.clone()))? {
            Answer::Applied { seq } => Ok(seq),
            other => Err(refused(other)),
        }
    }

    /// The transactions the host journaled after `after` in `epoch`: [`Answer::Since`] or [`Answer::Gap`].
    pub fn since(&self, after: u64, epoch: u64) -> Result<Answer, Failed> {
        match self.ask(Request::Since { after, epoch })? {
            Answer::Refused(why) => Err(refused(Answer::Refused(why))),
            answer @ (Answer::Since { .. } | Answer::Gap { .. }) => Ok(answer),
            other => Err(refused(other)),
        }
    }

    fn ask(&self, request: Request) -> Result<Answer, Failed> {
        let no_answer = |e: io::Error| Failed::Unanswered(tr_fmt!("The program that has the project open does not answer ({}): {}", self.host.app, io_error(&e)));
        let mut stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.host.port)), CONNECT_TIMEOUT).map_err(no_answer)?;
        stream.set_read_timeout(Some(CLIENT_TIMEOUT)).map_err(no_answer)?;
        let mut bytes = serde_json::to_vec(&Envelope { v: VERSION, key: self.host.key.clone(), author: self.author.clone(), request }).map_err(|e| Failed::Refused(e.to_string()))?;
        bytes.push(b'\n');
        stream.write_all(&bytes).and_then(|()| stream.flush()).map_err(no_answer)?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).map_err(no_answer)?;
        if line.is_empty() {
            return Err(no_answer(io::Error::from(io::ErrorKind::UnexpectedEof)));
        }
        serde_json::from_str(&line).map_err(|e| no_answer(io::Error::new(io::ErrorKind::InvalidData, e)))
    }
}

/// Why a request of a [`Client`] failed, in the language of the moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Failed {
    /// The host did not answer: it did not take the request in time (withdrawn, not done), or it
    /// cannot be reached; only when it took the request and went before the answer may it have done it.
    Unanswered(String),
    /// The host answered that it did not do it.
    Refused(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failed::Unanswered(why) | Failed::Refused(why) => f.write_str(why),
        }
    }
}

fn refused(answer: Answer) -> Failed {
    Failed::Refused(match answer {
        Answer::Refused(why) => tr_fmt!("The program that has the project open refused: {}", why),
        _ => tr("The program that has the project open gave an answer that does not fit the request").to_string(),
    })
}

/// Before a commit of git (the pre-commit hook): asks the program that hosts the project
/// folder `project_dir` to fold its journal, then checks that no transaction of the
/// journal waits for a fold. The number of the last folded transaction; an error, which
/// refuses the commit, when transactions wait (no program answered, or one that has the
/// folder open without hosting it has some).
pub fn fold_before_commit(fs: &dyn FileSystem, project_dir: &Path) -> Result<u64, String> {
    let asked = match Client::join_waiting(fs, project_dir) {
        Ok(Join::Joined(host)) => host.fold().map(Some).map_err(|e| e.to_string()),
        Ok(Join::Alone) => Ok(None),
        Err(e) => Err(e),
    };
    let pending = replay::pending(fs, project_dir).map_err(|e| tr_fmt!("The operation journal cannot be read: {}", io_error(&e)))?;
    if pending.is_empty() && !pending.has_live() {
        return match asked {
            Ok(Some(seq)) => Ok(seq),
            _ => journal::folded_seq(fs, project_dir).map_err(|e| io_error(&e)),
        };
    }
    let why = match asked {
        Err(e) => e,
        Ok(_) if pending.has_live() => tr("Another program that has the project open has changes that are not in the files yet").to_string(),
        Ok(_) => tr("The operation journal holds changes of a program that ended before they reached the files").to_string(),
    };
    Err(tr_fmt!("The commit is refused: {}. Close the program or open the project once in the editor or the command line, then commit again", why))
}

#[cfg(test)]
mod tests;
