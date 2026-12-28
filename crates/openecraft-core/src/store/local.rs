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
//! A request is a message of JSON with its length and admission ([`Head`]), on which the host says
//! whether it takes it ([`Word`]), then the request itself, its answer one message back, all sealed on a connection
//! on which client and host proved the key of the session file to each other ([`wire`]): the
//! key never crosses the connection, and a program that listens at the port without it gets
//! nothing (another user of the computer, a host of another computer whose lock a share shows).
//! A transaction also carries the admission the client wrote into the folder ([`LOCAL_GUESTS`],
//! [`share::Admission`]): who may only read the folder reads the key too, and only follows.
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
//!
//! A folder on a network share is hosted the same way under the lease of [`super::share`]
//! instead of the lock: the host listens on the network, and the requests and answers go
//! sealed with the key of its session file ([`super::share::wire`]).

use super::lease::{self, Held, LeaseError, SessionFile, Times};
use super::share::{self, wire};
use super::{journal, replay};
use crate::engine::{Object, Op, Txn, TypedOp};
use crate::fsys::{self, FileSystem, Fs};
use crate::uuid;
use share::Admit;
use openecraft_i18n::{io_error, tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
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
pub(crate) const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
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
/// How long the listener waits for a transaction to publish before it answers [`Request::Since`] with none.
const SINCE_WAIT: Duration = Duration::from_secs(1);
/// How long after its last [`Request::Since`] a guest counts as following ([`Host::has_guests`]).
const GUEST_SEEN: Duration = Duration::from_secs(5);
/// The transactions the host keeps for its guests; a guest further behind reads the files again.
const KEPT: usize = 4096;
/// The connections the listener serves at once (two per guest: its sends and its follower);
/// one more is closed at once, before its handshake, so that a flood of them on the network
/// does not start a thread each.
pub(crate) const MAX_CONNECTIONS: usize = 64;
/// The connections of one address of the network (an IPv6 network of 64 bits counts as one)
/// that have not proved the key of a share yet ([`Listening::network`]): a new one of an
/// address that has as many cuts off its oldest past [`HANDSHAKE_GRACE`], else it is closed at
/// once. With those cut off whose thread has not ended yet, an address holds at most twice as
/// many places of [`MAX_CONNECTIONS`], however fast it reconnects.
pub(crate) const HANDSHAKES_PER_ADDRESS: usize = 2;
/// The connections of one address of the network that proved the key of a share, served at once
/// (two per guest, its sends and its follower): enough for the 16 guests of a terminal server, and
/// half of [`MAX_CONNECTIONS`], so that a holder of the key that opens more leaves the others
/// room; the next ones are closed after the handshake and tried again ([`Busy`]).
pub(crate) const CONNECTIONS_PER_ADDRESS: usize = 32;
/// The connections of all addresses that have not proved the key of a share yet: well below
/// [`MAX_CONNECTIONS`], so that the guests that proved it always find room (twice as many with
/// those cut off whose thread has not ended yet). A new one when there are as many cuts off the
/// oldest past [`HANDSHAKE_GRACE`] instead of being refused: slow handshakes of machines without
/// the key ([`wire::HANDSHAKE`]) do not keep a guest out, whose handshake takes a moment.
pub(crate) const MAX_HANDSHAKES: usize = 16;
/// How long a handshake of a share is never cut off for a newer one: far longer than the two
/// round trips of a guest on a network, so that peers that reconnect fast cut no guest off once
/// its handshake began. A new one when all are younger is closed at once.
pub(crate) const HANDSHAKE_GRACE: Duration = Duration::from_millis(500);
/// How often a client tries a connection that the host closed before its first word ([`Busy`]),
/// and about how long it waits before the first new try, doubled each up to the longest: some
/// 4 seconds in all, in which the 16 guests of a terminal server that connect at once all come
/// through [`HANDSHAKES_PER_ADDRESS`].
const BUSY_TRIES: u32 = 12;
const BUSY_BACKOFF: Duration = Duration::from_millis(50);
const BUSY_LONGEST: Duration = Duration::from_millis(500);
/// The folder of the admissions of the programs that join a host of this computer
/// ([`share::Admission`]), in [`SESSION_DIR`]; emptied by every host that starts.
pub const LOCAL_GUESTS: &str = "guests-local";

/// Called by the listener for every request: the owner of the host answers it on its thread (a repaint).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The content of the session file of a host ([`LOCAL_FILE`]).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Announcement {
    pub v: u32,
    pub port: u16,
    /// The key client and host prove to each other ([`wire`]): only who can read the folder joins.
    pub key: String,
    /// The public device key of the host's user on its computer (hexadecimal;
    /// [`share::peer::Device`]): a client talks to nobody else at the port.
    pub device: String,
    /// The client number and the editing session of the host's journal.
    pub client: u16,
    pub session: String,
    /// The program (`editor`).
    pub app: String,
    /// The number of the program that hosts ([`program_number`]; not the ID of its process:
    /// std has no process in the browser).
    pub pid: u32,
    /// The computer of the host ([`share::computer`]): its port is on that computer only. A
    /// share shows the lock of a program of another computer too.
    #[serde(default)]
    pub computer: String,
}

impl std::fmt::Debug for Announcement {
    /// Without the key: it lets whoever reads it into the host, and a log is read by more than the folder.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let key = if self.key.is_empty() { "" } else { "<hidden>" };
        f.debug_struct("Announcement")
            .field("v", &self.v)
            .field("port", &self.port)
            .field("key", &key)
            .field("device", &self.device)
            .field("client", &self.client)
            .field("session", &self.session)
            .field("app", &self.app)
            .field("pid", &self.pid)
            .field("computer", &self.computer)
            .finish()
    }
}

/// The number of this program in the session files of its hosts, drawn once from the file
/// system.
static PROGRAM: OnceLock<u32> = OnceLock::new();

/// The hosts of this program that run now, by the name of their key ([`wire::Secret::name`]): a guest
/// knows by it a host that is a session of the same program, also on a computer that does not know
/// its name ([`share::computer`]).
static HOSTS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(crate) fn program_number(fs: &dyn FileSystem) -> u32 {
    *PROGRAM.get_or_init(|| fs.nonce() as u32)
}

/// What a client asks the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // One at a time, written out at once.
pub enum Request {
    /// Fold the journal into the files now (before a client reads them, before a commit of git).
    Fold,
    /// Apply this transaction of the client as the next one of the project and journal it.
    Apply(Txn),
    /// The transactions the host journaled after the number `after` in its `epoch`
    /// ([`Host::publish`]); answered by the listener, which waits a moment for one.
    Since { after: u64, epoch: u64 },
    /// The requests to join that wait for the host's user; for a program of that user alone (the
    /// command line beside a host without a window), answered by the listener.
    Joins,
    /// Approves or denies exactly this request, as [`Request::Joins`] gave it.
    AnswerJoin { request: Box<share::peer::JoinRequest>, approve: bool },
}

/// The host's answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The files hold every transaction up to this number.
    Folded { seq: u64 },
    /// The transaction is applied and in the journal (on the disk) under this number.
    Applied { seq: u64 },
    /// The transaction was applied before, under this number: the client sent it again since it heard no answer
    /// ([`Txn::sent`]). Nothing was done now, and its values may have changed since.
    AppliedBefore { seq: u64 },
    /// Not done, and why (a value changed by the host meanwhile, a fold that failed), in the host's language.
    Refused(String),
    /// The transactions after the number asked, in order, each on the disk already.
    Since { epoch: u64, txns: Vec<(u64, Txn)> },
    /// The host cannot give the transactions asked (another epoch, kept no longer, a change of
    /// whole fields): the guest reads the files after a fold, and goes on after `floor` in `epoch`.
    Gap { epoch: u64, floor: u64 },
    /// Not done yet: the request to join is shown to the host's user, who lets the computer in or
    /// not ([`share::peer::Approvals`]); the guest asks again. Both sides made its code themselves.
    Waiting,
    /// Not done yet: the request to join is not shown to the host's user now (another one waits); the guest asks again.
    Later,
    /// The requests of [`Request::Joins`].
    Joins(Vec<share::peer::JoinRequest>),
    /// Whether the request of [`Request::AnswerJoin`] still waited and was answered.
    Answered(bool),
    /// Not done: the host's user did not let the computer in, for this; it may ask again later.
    Denied,
    /// Not done: the request changes the project and does not carry the admission of a program
    /// that could write to the folder ([`share::Admission`]); the program may follow the host.
    NotAdmitted,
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

/// Tells the guests of a host what is on the disk by now, from any thread ([`Host::teller`]).
#[derive(Clone)]
pub struct Teller {
    published: Shared,
    /// None on this computer: its host needs no lease.
    lease: Option<share::Checker>,
}

impl Teller {
    /// Gives the guests the transaction `txn` the journal holds under `seq`, on the disk
    /// already. One that sets whole fields, whose values the journal does not hold, makes
    /// them read the files again ([`Teller::reset`]).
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

    /// Whether the host may confirm a transaction now, on the disk already: always on this
    /// computer; on a share while it holds the lease ([`share::Hosting::confirm`]), so that a
    /// host that woke after a takeover confirms nothing the new host does not replay.
    pub fn confirm(&self) -> Result<(), LeaseError> {
        self.lease.as_ref().map_or(Ok(()), share::Checker::confirm)
    }
}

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

/// What a request starts with: its version, the length of the message of the request, which is
/// sent once the host takes it ([`Word`]), and the admission of the client ([`share::Admission`]).
#[derive(Default, Serialize, Deserialize)]
struct Head {
    v: u32,
    len: u64,
    #[serde(default)]
    key: String,
    /// The request changes the project ([`Request::Apply`]).
    #[serde(default)]
    changes: bool,
    /// The number the host gave for the request to join that waits for its user (hexadecimal), if one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    waits: Option<String>,
    /// Who made the transaction, for its line in the journal ([`Client::author`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    author: String,
}

/// What the host says to the [`Head`] of a request, before it reads any more.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Word {
    /// The request may come.
    Go,
    /// The computer has to be let in first: the guest sends what binds it to a random number
    /// ([`share::peer::Joining::commitment`]).
    Commit,
    /// The host's number (hexadecimal): the guest sends its own.
    Number(String),
    /// The answer: the request is not wanted.
    Done(Answer),
}

/// How often a host that goes tries to wake its listener ([`Host`]'s drop).
const WAKE_TRIES: usize = 3;
/// The wait of the listener after a connection the system could not give it.
const ACCEPT_RETRY: Duration = Duration::from_millis(50);
/// The longest request that changes nothing, and the longest [`Head`]: the host reads no more of a
/// connection before its user let the computer in to edit, so that who only holds the key of the
/// session file makes it hold no long message in memory.
pub(crate) const UNADMITTED: usize = 64 << 10;

/// How long each step of a new request to join may take ([`Word::Commit`]).
const OPENING: Duration = Duration::from_secs(10);

/// A request of a client, waiting for its answer.
pub struct Incoming {
    pub request: Request,
    /// The author the client names ([`author_of`]); empty: that of the host.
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
    /// Why the request may not be done any more: its answer. Asked when the host takes it.
    refused: Option<Refused>,
}

type Refused = Box<dyn Fn() -> Option<Answer> + Send>;

/// The states of a request: waiting for the host, taken by it, withdrawn by the listener.
const WAITING: u8 = 0;
const TAKEN: u8 = 1;
const WITHDRAWN: u8 = 2;

impl Reply {
    /// Takes the request before it is done; false when it waited too long and was withdrawn
    /// (the client heard that the host does not answer), or when the stay of its editor ended
    /// since it was let through (the client is told): it must not be done then.
    pub fn take(&self) -> bool {
        if let Some(answer) = self.refused.as_ref().and_then(|refused| refused()) {
            _ = self.tx.send(answer);
            return false;
        }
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
/// answered yet, by the name of the key of the host ([`wire::Secret::name`]; [`Awaited`]).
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
/// 127.0.0.1 and has its session file; all go with it. On a share it holds the lease instead
/// ([`share::open`]).
pub struct Host {
    incoming: Receiver<Incoming>,
    port: u16,
    /// Where the listener is woken when the host goes: its address, 127.0.0.1 for every address.
    wake_at: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    guard: Guard,
    published: Shared,
    key: String,
    /// The connections the listener serves now ([`MAX_CONNECTIONS`]).
    connections: Arc<AtomicUsize>,
    /// Which computers its user let in.
    approvals: Arc<share::peer::Approvals>,
}

/// What makes a program the host of its folder.
pub(crate) enum Guard {
    /// The lock of the operating system on [`LOCK_FILE`], the session file of this computer and
    /// the folder of the admissions of its guests ([`LOCAL_GUESTS`]).
    Lock { fs: Fs, file: PathBuf, guests: PathBuf, lock: Option<Box<dyn Send>> },
    /// The lease of a share and its heartbeat.
    Lease(Box<share::Hosting>),
}

/// How the listener takes a connection: sealed after the handshake of `secret`, the key of the
/// session file ([`wire`]).
#[derive(Clone)]
pub(crate) struct Listening {
    pub secret: wire::Secret,
    /// Where the guests that may change the project wrote their admission ([`Admit`]): on this
    /// computer too, where a user who may only read the folder reads the key as well.
    pub admit: Admit,
    /// On the network (a share): the listener counts the connections of each address that have
    /// not proved the key ([`HANDSHAKES_PER_ADDRESS`], [`MAX_HANDSHAKES`]).
    pub network: bool,
    /// The key of this program's user on this computer, which it proves to the guests.
    pub device: Arc<share::peer::Device>,
    /// Which computers the host's user let in ([`share::peer::Approvals`]).
    pub approvals: Arc<share::peer::Approvals>,
}

impl Listening {
    /// How the host of `project_dir` takes the connections: with the key `secret`, the admissions
    /// of `admit`, on the network or not, and the device key of this program's user.
    pub(crate) fn new(secret: wire::Secret, admit: Admit, network: bool, project_dir: &Path) -> io::Result<Listening> {
        let device = share::peer::device()?;
        let approvals = Arc::new(share::peer::Approvals::new(&device.public(), project_dir, share::peer::device_dir()));
        Ok(Listening { secret, admit, network, device, approvals })
    }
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
        // A program that hosts the folder under the lease of a share hosts it for this one too
        // ([`Client::join`]); it looks for the lock after it took the lease, as this one for
        // the lease after it took the lock: of two that start at once, one sees the other.
        if is_leased(&*fs, project_dir) {
            return Ok(None);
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
        if is_leased(&*fs, project_dir) {
            return Ok(None);
        }
        let dir = project_dir.join(SESSION_DIR);
        fsys::create_own_dir(&*fs, &dir)?;
        let file = dir.join(LOCAL_FILE);
        // Left by a host that was killed: a client must not take it for the file of this one.
        _ = fs.remove_file(&file);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let secret = wire::Secret::random()?;
        let announced = Announcement { v: VERSION, port, key: secret.to_text(), device: share::peer::device()?.public(), client, session: session.to_string(), app: app.to_string(), pid: program_number(&*fs), computer: share::computer() };
        // The admissions of the guests of a host before are not this one's.
        let guests = dir.join(LOCAL_GUESTS);
        lease::remove_known(&*fs, &guests, share::is_admission_id);
        fs.write_atomic(&file, &serde_json::to_vec_pretty(&announced).map_err(io::Error::other)?)?;
        let admit = Admit::at(fs.clone(), guests.clone());
        let guard = Guard::Lock { fs, file, guests, lock: Some(lock) };
        Host::listening(listener, Listening::new(secret, admit, false, project_dir)?, guard, seq, wake, wait).map(Some)
    }

    /// The host that answers the connections of `listener` taken as `mode`, made the host by
    /// `guard`; the name of its key names it for the guests of this program ([`Awaited`]).
    pub(crate) fn listening(listener: TcpListener, mode: Listening, guard: Guard, seq: u64, wake: Wake, wait: Duration) -> io::Result<Host> {
        let key = mode.secret.name();
        let approvals = Arc::clone(&mode.approvals);
        let mut wake_at = listener.local_addr()?;
        if wake_at.ip().is_unspecified() {
            wake_at.set_ip(Ipv4Addr::LOCALHOST.into());
        }
        let port = wake_at.port();
        let (tx, incoming) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let published: Shared = Arc::new((Mutex::new(Published { epoch: 1, floor: seq, txns: VecDeque::new(), seen: None, fs: mode.admit.file_system().clone() }), Condvar::new()));
        let shared = Arc::clone(&published);
        let connections = Arc::new(AtomicUsize::new(0));
        let serving = Arc::clone(&connections);
        let thread = std::thread::Builder::new().name("local-host".into()).spawn(move || listen(&listener, &mode, &tx, &wake, &stopped, &shared, wait, &serving))?;
        HOSTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.clone());
        Ok(Host { incoming, port, wake_at, stop, thread: Some(thread), guard, published, key, connections, approvals })
    }

    /// Which computers its user let in, and the requests that wait for it ([`share::peer::Approvals`]).
    pub fn approvals(&self) -> &Arc<share::peer::Approvals> {
        &self.approvals
    }

    /// The connections the listener serves now (at most [`MAX_CONNECTIONS`]).
    pub fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    /// The requests that arrived, oldest first.
    pub fn poll(&self) -> Vec<Incoming> {
        self.incoming.try_iter().collect()
    }

    /// Tells the guests of this host, also from a job.
    pub fn teller(&self) -> Teller {
        let lease = match &self.guard {
            Guard::Lease(hosting) => Some(hosting.checker()),
            Guard::Lock { .. } => None,
        };
        Teller { published: Arc::clone(&self.published), lease }
    }

    /// [`Teller::publish`].
    pub fn publish(&self, seq: u64, txn: &Txn) {
        self.teller().publish(seq, txn);
    }

    /// [`Teller::reset`].
    pub fn reset(&self, seq: u64) {
        self.teller().reset(seq);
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

    /// Whether the host holds a folder on a share under its lease ([`share::open`]): it
    /// checks it before it confirms or publishes a transaction ([`Host::confirm`]).
    pub fn on_share(&self) -> bool {
        matches!(self.guard, Guard::Lease(_))
    }

    /// The lease of a host on a share, shared with the saves of its folder.
    pub fn lease(&self) -> Option<&Held> {
        match &self.guard {
            Guard::Lease(hosting) => Some(hosting.held()),
            Guard::Lock { .. } => None,
        }
    }

    /// The session files of the hosts this one took over from, oldest first ([`share::open`]).
    pub fn taken_over(&self) -> &[SessionFile] {
        match &self.guard {
            Guard::Lease(hosting) => hosting.previous(),
            Guard::Lock { .. } => &[],
        }
    }

    /// [`Teller::confirm`].
    pub fn confirm(&self) -> Result<(), LeaseError> {
        self.teller().confirm()
    }

    /// Whether another program took over the folder of this host on a share: it writes and
    /// confirms nothing more and rejoins as a guest.
    pub fn lost(&self) -> bool {
        match &self.guard {
            Guard::Lease(hosting) => hosting.lost(),
            Guard::Lock { .. } => false,
        }
    }

    /// The number of the last transaction the files hold, for the heartbeat of a share.
    pub fn set_folded(&self, seq: u64) {
        if let Guard::Lease(hosting) = &self.guard {
            hosting.set_folded(seq);
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        HOSTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&self.key);
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the listener from its wait for a connection. One that cannot be woken (no socket
        // is left to this program, its queue of connections is full) is left to end at its next
        // connection, never waited for: a host that goes never hangs.
        let woken = (0..WAKE_TRIES).any(|_| TcpStream::connect_timeout(&self.wake_at, CONNECT_TIMEOUT).is_ok());
        if let Some(thread) = self.thread.take().filter(|_| woken) {
            _ = thread.join();
        }
        // The lease of a share is handed over when the guard goes, after the listener.
        if let Guard::Lock { fs, file, guests, lock } = &mut self.guard {
            _ = fs.remove_file(&*file);
            lease::remove_known(&**fs, guests, share::is_admission_id);
            drop(lock.take());
        }
    }
}

/// The listener: one thread per connection, each passing its requests on, at most
/// [`MAX_CONNECTIONS`] at once (`serving` counts them), of which at most [`MAX_HANDSHAKES`] in
/// all and on a share [`HANDSHAKES_PER_ADDRESS`] of one address before they proved the key (on
/// this computer too: another user of a terminal server holds no more places without the key) ([`Shaking`], counted before a place of `serving` is taken), and after it at most
/// [`CONNECTIONS_PER_ADDRESS`] of one address of the network ([`Place`]; this computer's are
/// bounded by `serving` alone); a message that has not come by its deadline ([`wire::IDLE`]) closes
/// its connection.
#[allow(clippy::too_many_arguments)]
fn listen(listener: &TcpListener, mode: &Listening, tx: &Sender<Incoming>, wake: &Wake, stop: &AtomicBool, published: &Shared, wait: Duration, serving: &Arc<AtomicUsize>) {
    let handshakes: Handshakes = Arc::default();
    let proved: Proved = Arc::default();
    let clock = published.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).fs.clone();
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        // A connection the system cannot give (no file left to the program): not tried again at once.
        let Ok(stream) = stream else {
            std::thread::sleep(ACCEPT_RETRY);
            continue;
        };
        let cut = Arc::new(AtomicBool::new(false));
        let from = stream.peer_addr().ok().map(|from| address_of(from.ip()));
        let (Some(at), Ok(peer)) = (from, stream.try_clone()) else { continue };
        let cutting = Arc::clone(&cut);
        // On this computer every program comes from 127.0.0.1: only the bound of all holds.
        let per_address = if mode.network { HANDSHAKES_PER_ADDRESS } else { MAX_HANDSHAKES };
        let started = Shaking::start(&handshakes, at, clock.now(), per_address, move || {
            cutting.store(true, Ordering::SeqCst);
            _ = peer.shutdown(Shutdown::Both);
        });
        let Some(shaking) = started else { continue };
        if serving.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < MAX_CONNECTIONS).then_some(n + 1)).is_err() {
            continue;
        }
        let counted = Counted(Arc::clone(serving));
        let (mode, tx, wake, published, proved) = (mode.clone(), tx.clone(), Arc::clone(wake), Arc::clone(published), Arc::clone(&proved));
        _ = std::thread::Builder::new().name("local-client".into()).spawn(move || {
            let _counted = counted;
            // A client that does not prove the key gets nothing passed on.
            let accepted = wire::accept_unless(stream, &mode.secret, &mode.device, &cut);
            drop(shaking);
            let Ok(mut sealed) = accepted else { return };
            let from = from.filter(|_| mode.network);
            let _place = match from {
                Some(from) => match Place::take(&proved, from) {
                    Some(place) => Some(place),
                    None => return,
                },
                None => None,
            };
            serve(&mut sealed, &mode, from, &tx, &wake, &published, wait);
        });
    }
}

/// What cuts a connection in the handshake off.
type Cut = Box<dyn Fn() + Send>;

/// A connection in the handshake of a share: its address ([`address_of`]), when it began, and
/// what cuts it off (none once cut off: it counts until its thread ends).
struct Entry {
    id: u64,
    address: IpAddr,
    since: SystemTime,
    cut: Option<Cut>,
}

/// The connections in the handshake of a share, oldest first, and the number of the next.
#[derive(Default)]
struct Pending {
    next: u64,
    shaking: VecDeque<Entry>,
}

type Handshakes = Arc<Mutex<Pending>>;

/// The address the handshakes of `ip` are counted by: an IPv6 address by its network of 64 bits
/// (a machine has as many addresses of it as it wants), an IPv4 address written as IPv6 as IPv4.
fn address_of(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let s = v6.segments();
                IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
        v4 => v4,
    }
}

/// A connection in the handshake of a share ([`HANDSHAKES_PER_ADDRESS`], [`MAX_HANDSHAKES`]):
/// counted for its address until its thread ends, also after a newer one cut it off.
struct Shaking {
    handshakes: Handshakes,
    id: u64,
}

impl Shaking {
    /// Counts a connection from `from` that begins `now`, which `cut` cuts off; none when it is
    /// to be closed at once. An address that has [`HANDSHAKES_PER_ADDRESS`] going cuts off its
    /// oldest past [`HANDSHAKE_GRACE`]; else when all have [`MAX_HANDSHAKES`] going, the oldest
    /// of all past it goes: a connection that has not proved the key by then is a slow one, and
    /// a guest tries again ([`Client`]). None when there is no such one, or when the address or
    /// all of them have twice as many counted with those cut off whose thread has not ended yet.
    fn start(handshakes: &Handshakes, from: IpAddr, now: SystemTime, per_address: usize, cut: impl Fn() + Send + 'static) -> Option<Shaking> {
        let mut pending = handshakes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let address = address_of(from);
        let of_address = |e: &Entry| e.address == address;
        if pending.shaking.len() >= 2 * MAX_HANDSHAKES || pending.shaking.iter().filter(|e| of_address(e)).count() >= 2 * per_address {
            return None;
        }
        let going = |e: &Entry| e.cut.is_some();
        let past_grace = |e: &Entry| going(e) && now.duration_since(e.since).unwrap_or_default() >= HANDSHAKE_GRACE;
        let oldest = if pending.shaking.iter().filter(|e| going(e) && of_address(e)).count() >= per_address {
            Some(pending.shaking.iter().position(|e| of_address(e) && past_grace(e))?)
        } else if pending.shaking.iter().filter(|e| going(e)).count() >= MAX_HANDSHAKES {
            Some(pending.shaking.iter().position(past_grace)?)
        } else {
            None
        };
        if let Some(cut) = oldest.and_then(|i| pending.shaking[i].cut.take()) {
            cut();
        }
        let id = pending.next;
        pending.next += 1;
        pending.shaking.push_back(Entry { id, address, since: now, cut: Some(Box::new(cut)) });
        Some(Shaking { handshakes: Arc::clone(handshakes), id })
    }
}

impl Drop for Shaking {
    fn drop(&mut self) {
        let Ok(mut pending) = self.handshakes.lock() else { return };
        pending.shaking.retain(|e| e.id != self.id);
    }
}

/// The connections that proved the key of a share, by their address ([`address_of`]).
type Proved = Arc<Mutex<BTreeMap<IpAddr, usize>>>;

/// A connection of a share that proved the key ([`CONNECTIONS_PER_ADDRESS`]): counted for its
/// address until its thread ends.
struct Place {
    proved: Proved,
    address: IpAddr,
}

impl Place {
    /// Counts a connection of `address`; none when the address has [`CONNECTIONS_PER_ADDRESS`].
    fn take(proved: &Proved, address: IpAddr) -> Option<Place> {
        let mut counted = proved.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let n = counted.entry(address).or_default();
        if *n >= CONNECTIONS_PER_ADDRESS {
            return None;
        }
        *n += 1;
        Some(Place { proved: Arc::clone(proved), address })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut counted = self.proved.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(n) = counted.get_mut(&self.address) {
            *n -= 1;
            if *n == 0 {
                counted.remove(&self.address);
            }
        }
    }
}

/// A connection the listener serves ([`MAX_CONNECTIONS`]): counted until its thread ends, or
/// at once when no thread starts.
struct Counted(Arc<AtomicUsize>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Answers the requests of one connection, each a [`Head`], on which it says whether the request may
/// come ([`Word`]), and the request, until it closes. A
/// transaction carries the admission of a program that could write to the folder ([`Admit`]);
/// following the host and a fold (which writes only what the host journaled) need none. Of a
/// computer that is not let in, and of a request that changes nothing, no more than [`UNADMITTED`] is read.
fn serve(wire: &mut wire::Sealed, mode: &Listening, from: Option<IpAddr>, tx: &Sender<Incoming>, wake: &Wake, published: &Shared, wait: Duration) {
    loop {
        let head = match wire.receive_within(UNADMITTED, wire::IDLE) {
            Ok(Some(head)) => head,
            Ok(None) | Err(_) => return,
        };
        let Ok(head) = serde_json::from_slice::<Head>(&head) else { return };
        // An admission the share does not give now is neither: no answer, the guest asks again.
        let admitted = if head.key.is_empty() { Some(false) } else { mode.admit.admits(&head.key, &wire.peer().key) };
        let Some(admitted) = admitted else { return };
        let Some(word) = decided(wire, mode, from, &head, admitted, wake) else { return };
        let go = matches!(word, Word::Go);
        if say(wire, &word).is_err() {
            return;
        }
        if !go {
            continue;
        }
        let Ok(Some(body)) = wire.receive_within(if admitted && head.changes { wire::MAX_MESSAGE } else { UNADMITTED }, wire::IDLE) else { return };
        if body.len() as u64 != head.len {
            return;
        }
        // The admission may have ended while the change came.
        let still = if head.changes { mode.admit.admits(&head.key, &wire.peer().key) } else { Some(admitted) };
        let Some(admitted) = still else { return };
        let answer = match serde_json::from_slice::<Request>(&body) {
            Ok(Request::Since { after, epoch }) => since(published, after, epoch, SINCE_WAIT),
            // The host's own user on its computer answers for it, nobody else.
            Ok(Request::Joins | Request::AnswerJoin { .. }) if wire.peer().key != mode.device.public() => Answer::Denied,
            Ok(Request::Joins) => Answer::Joins(mode.approvals.pending(uuid::now_ms())),
            Ok(Request::AnswerJoin { request, approve }) => Answer::Answered(match approve {
                true => mode.approvals.approve(&request, uuid::now_ms()),
                false => mode.approvals.deny(&request, uuid::now_ms()),
            }),
            // Not told to change the project: nothing of it was decided.
            Ok(Request::Apply(_)) if !admitted || !head.changes => Answer::NotAdmitted,
            Ok(request) => {
                // It may wait for the host after its body took a while to come: who is let in no
                // more when the host takes it changes nothing.
                let (approvals, peer, id) = (Arc::clone(&mode.approvals), wire.peer().clone(), head.key.clone());
                let refused = matches!(request, Request::Apply(_)).then(|| -> Refused {
                    Box::new(move || match approvals.decide(&peer, Some(&id), from, None, uuid::now_ms()) {
                        share::peer::Decision::Admit => None,
                        share::peer::Decision::Denied => Some(Answer::Denied),
                        // Its approval ran out: it is asked for again.
                        _ => Some(Answer::Later),
                    })
                });
                let (reply, answered) = mpsc::channel();
                let state = Arc::new(AtomicU8::new(WAITING));
                let author = author_of(&head.author, wire.peer(), &mode.device.public());
                if tx.send(Incoming { request, author, reply: Reply { tx: reply, state: Arc::clone(&state), refused } }).is_err() {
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
        let Ok(bytes) = serde_json::to_vec(&answer) else { return };
        if wire.send(&bytes).is_err() {
            return;
        }
    }
}

fn say(wire: &mut wire::Sealed, word: &Word) -> io::Result<()> {
    wire.send(&serde_json::to_vec(word).map_err(io::Error::other)?)
}

/// What the host says to the head of a request, before it reads the request: who may write to the
/// folder (`admitted`) changes the project, who may read follows it, each once the host's user let
/// its computer in. None: the connection ends.
fn decided(wire: &mut wire::Sealed, mode: &Listening, from: Option<IpAddr>, head: &Head, admitted: bool, wake: &Wake) -> Option<Word> {
    use share::peer::Decision;
    if head.v > VERSION {
        return Some(Word::Done(Answer::Refused(tr_fmt!("The request is of version {}, newer than this program reads ({})", head.v, VERSION))));
    }
    // A guest opened to edit sends its admission with every request, so its first one asks as an editor.
    let admission = admitted.then_some(head.key.as_str());
    let peer = wire.peer().clone();
    if !admitted && !head.key.is_empty() {
        // The approval ends with the admission.
        mode.approvals.drop_ended(|id, key| (id, key) != (head.key.as_str(), peer.key.as_str()));
    }
    if head.changes && !admitted {
        return Some(Word::Done(Answer::NotAdmitted));
    }
    let decision = mode.approvals.decide(&peer, admission, from, head.waits.as_deref(), uuid::now_ms());
    let answer = match decision {
        Decision::Admit => return Some(Word::Go),
        Decision::Denied => Answer::Denied,
        Decision::Waiting => Answer::Waiting,
        Decision::Later => Answer::Later,
        Decision::Open => open_request(wire, mode, from, &peer, admission, &head.key)?,
    };
    if matches!(answer, Answer::Waiting | Answer::Later) {
        mode.approvals.drop_ended(|id, key| mode.admit.admits(id, key) != Some(false));
        // The user of the host sees the request.
        wake();
    }
    Some(Word::Done(answer))
}

/// Makes the code of a new request to join with the guest and shows the request: the guest commits to its
/// number, the host gives its own, the guest shows the number it committed to
/// ([`share::peer::join_code`]). None when the guest does not, whose place then gets no other
/// number for a while ([`share::peer::Approvals::number`]). The code is made for the admission as the
/// guest `named` it, which cannot know that the host takes it for none (`admission`).
fn open_request(wire: &mut wire::Sealed, mode: &Listening, from: Option<IpAddr>, peer: &share::peer::Peer, admission: Option<&str>, named: &str) -> Option<Answer> {
    let bytes = |wire: &mut wire::Sealed| <[u8; 32]>::try_from(wire.receive_within(32, OPENING).ok()??).ok();
    say(wire, &Word::Commit).ok()?;
    let commitment = bytes(wire)?;
    let Some(number) = mode.approvals.number(peer, from, uuid::now_ms()) else { return Some(Answer::Later) };
    say(wire, &Word::Number(wire::hex(&number))).ok()?;
    let theirs = bytes(wire)?;
    let host = mode.device.public();
    let joining = share::peer::Joining { host: &host, guest: &peer.key, admission: Some(named).filter(|id| !id.is_empty()) };
    if joining.commitment(&theirs) != commitment {
        return None;
    }
    let shown = mode.approvals.show(peer, admission, from, &number, &share::peer::join_code(&joining, &theirs, &number), uuid::now_ms());
    Some(if shown { Answer::Waiting } else { Answer::Later })
}

/// The author of the line of a transaction whose client names `claimed`: as named for a program of the
/// host's own user (`own`); else with the start of the device key the other side proved, which it
/// cannot choose, and never empty, which is the host's.
fn author_of(claimed: &str, peer: &share::peer::Peer, own: &str) -> String {
    if peer.key == own {
        return claimed.to_string();
    }
    let claimed = share::peer::clean_name(claimed);
    let name = if claimed.is_empty() { &peer.user } else { &claimed };
    format!("{name} [{}]", peer.key.get(..16).unwrap_or_default())
}

/// Whether a program on this computer hosts the project folder `project_dir` now.
pub fn is_hosted(fs: &dyn FileSystem, project_dir: &Path) -> bool {
    fs.is_held(&project_dir.join(LOCK_FILE))
}

/// Whether a program hosts the project folder `project_dir` under the lease of a share now ([`lease::holder`]).
pub fn is_leased(fs: &dyn FileSystem, project_dir: &Path) -> bool {
    lease_holder(fs, project_dir).is_some()
}

/// The session file of the program that holds the lease of `project_dir` now, by the time of the
/// share; a folder no program ever leased is not written to for it.
fn lease_holder(fs: &dyn FileSystem, project_dir: &Path) -> Option<SessionFile> {
    lease::current(fs, project_dir).ok()??;
    lease::holder(fs, project_dir, lease::share_now(fs, project_dir), Times::default())
}

/// What a program finds that opens a project folder.
pub enum Join {
    /// No program hosts it: this one works alone.
    Alone,
    /// A program hosts it: the requests go to it.
    Joined(Client),
}

/// The device key a client proves and who answered it as the host.
#[derive(Debug)]
struct Peers {
    /// The key of this program's user on this computer.
    device: Arc<share::peer::Device>,
    /// Who answered as the host at the last connection: its device key and names.
    met: Mutex<Option<share::peer::Peer>>,
    /// The key of the host that was added to the keys met ([`share::peer::KnownPeers`]).
    recorded: Mutex<Option<String>>,
    /// A host that let this program in with a key the keys met warn of ([`Client::take_host_warning`]).
    warning: Mutex<Option<Seen>>,
    /// Whether this program has a window to ask its user to confirm a host whose key the keys
    /// met warn of ([`Client::asking_to_confirm`]), and the key of the host that needs no
    /// question or that the user confirmed.
    asks: AtomicBool,
    confirmed: Mutex<Option<String>>,
    /// The host that waits for that confirmation ([`Client::host_to_confirm`]).
    unconfirmed: Mutex<Option<Seen>>,
    /// The request to join that waits for the host's user.
    waits: Mutex<Option<Waits>>,
    /// Held while one connection begins a request.
    beginning: Mutex<()>,
}

/// When this program last began requests to join, by the device key it proved: all its clients
/// together, whatever host they name, begin [`share::peer::MAX_NUMBERS`] in a minute.
static BEGUN: Mutex<BTreeMap<String, VecDeque<u64>>> = Mutex::new(BTreeMap::new());

/// Counts a request the device `own` begins `now` ([`BEGUN`]); false when it began as many as it may.
fn may_begin(own: &str, now: u64) -> bool {
    let mut all = BEGUN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let begun = all.entry(own.to_string()).or_default();
    begun.retain(|at| now.saturating_sub(*at) < share::peer::MINUTE);
    let may = begun.len() < share::peer::MAX_NUMBERS;
    if may {
        begun.push_back(now);
    }
    may
}

/// A request of this program that waits for the host's user.
#[derive(Clone, Debug)]
struct Waits {
    /// The device key of the host and the admission it was made for.
    host: String,
    admission: String,
    /// The number of the host (hexadecimal), which names it, and the code this program made.
    number: String,
    code: String,
}

/// Who answered as the host, what the keys met before say of it and the code of the request that
/// waits for its user; empty when none does.
pub type Seen = (share::peer::Peer, share::peer::Recognition, String);

impl Peers {
    fn of(device: Arc<share::peer::Device>) -> Arc<Peers> {
        Arc::new(Peers {
            device,
            met: Mutex::default(),
            recorded: Mutex::default(),
            warning: Mutex::default(),
            asks: AtomicBool::new(false),
            confirmed: Mutex::default(),
            unconfirmed: Mutex::default(),
            waits: Mutex::default(),
            beginning: Mutex::default(),
        })
    }

    /// The request that waits at the host of the key `host` with the admission `admission`.
    fn waiting(&self, host: &str, admission: &str) -> Option<Waits> {
        self.waits.lock().ok()?.clone().filter(|w| w.host == host && w.admission == admission)
    }

    fn set_waiting(&self, waits: Option<Waits>) {
        if let Ok(mut kept) = self.waits.lock() {
            *kept = waits;
        }
    }

    fn is_confirmed(&self, host: &str) -> bool {
        self.confirmed.lock().is_ok_and(|key| key.as_deref() == Some(host))
    }

    fn set_confirmed(&self, host: &str) {
        if let Ok(mut key) = self.confirmed.lock() {
            *key = Some(host.to_string());
        }
    }
}

/// A program that joined the host of a project folder.
#[derive(Clone)]
pub struct Client {
    pub host: Box<Announcement>,
    /// Who the lines of the transactions sent name as their author; empty: the author of the host.
    pub author: String,
    via: Via,
    /// Who this program is to the host and who answered as the host.
    peers: Arc<Peers>,
    /// The folder its admission is written to ([`Client::admit`]).
    admissions: Option<Box<PathBuf>>,
}

/// How a client reaches its host, sealed with the key of its session file ([`wire`]).
#[derive(Clone, Debug)]
enum Via {
    /// On 127.0.0.1, at the port of the session file.
    Local { secret: wire::Secret, admission: Option<Box<share::Admission>> },
    /// Over the network at `address` (`host:port`), with the admission of a guest that could
    /// write to the folder ([`share::Admission`]; none: it follows the host but changes nothing).
    Share { address: String, secret: wire::Secret, admission: Option<Box<share::Admission>> },
}

impl Client {
    /// Joins the host of the project folder `project_dir`, if a program hosts it: one of this
    /// computer under the lock of the operating system, or one that holds the lease of a share
    /// ([`share::open`]; the program did not tell that the folder lies on a share). An error
    /// when one does but its session file cannot be read, or names another computer (a share
    /// shows its lock too): the program cannot join then. It writes its admission into the
    /// folder ([`Client::admit`]).
    pub fn join(fs: &dyn FileSystem, project_dir: &Path) -> Result<Join, String> {
        let joined = Client::join_to_read(fs, project_dir)?;
        Ok(match joined {
            Join::Joined(mut client) => {
                client.admit(fs);
                Join::Joined(client)
            }
            Join::Alone => Join::Alone,
        })
    }

    /// [`Client::join`] without an admission yet: for a program that only folds or follows the
    /// host, or writes its admission before its first change ([`Client::admit`]), so that a run
    /// that changes nothing (a commit of git, a command that reads) leaves no file in the folder.
    pub fn join_to_read(fs: &dyn FileSystem, project_dir: &Path) -> Result<Join, String> {
        if !is_hosted(fs, project_dir) {
            return match lease_holder(fs, project_dir) {
                Some(file) => Client::on_share_to_read(project_dir, &file).map(Join::Joined).ok_or_else(|| share::other_version(&file).unwrap_or_else(|| tr("Another program hosts the project on the share but has not written yet where it is reached").to_string())),
                None => Ok(Join::Alone),
            };
        }
        let file = project_dir.join(SESSION_DIR).join(LOCAL_FILE);
        let host = fsys::read_short(fs, &file, lease::SESSION_FILE_MAX).map_err(|e| io_error(&e)).and_then(|bytes| serde_json::from_slice::<Announcement>(&bytes).map_err(|e| e.to_string()));
        match host {
            Ok(host) => Client::local(host, &share::computer()).map(|client| Join::Joined(Client { admissions: Some(Box::new(project_dir.join(SESSION_DIR).join(LOCAL_GUESTS))), ..client })),
            Err(e) => Err(tr_fmt!("Another program has the project open, but its session file cannot be read: {}", e)),
        }
    }

    /// [`Client::join_to_read`] that waits a moment for the session file: a host that starts just now
    /// holds the lock before it wrote the file, and one that ends removed it already.
    pub fn join_waiting(fs: &dyn FileSystem, project_dir: &Path) -> Result<Join, String> {
        for _ in 0..JOIN_TRIES {
            if let Ok(found) = Client::join_to_read(fs, project_dir) {
                return Ok(found);
            }
            std::thread::sleep(JOIN_PAUSE);
        }
        Client::join_to_read(fs, project_dir)
    }

    /// The host of the session file `host` of this computer, named `here`, without an admission
    /// ([`Client::admit`]): an error when it was written on another computer, whose port is
    /// not reached here, or names no key of this version (an older program).
    fn local(host: Announcement, here: &str) -> Result<Client, String> {
        if !host.computer.eq_ignore_ascii_case(here) {
            return Err(tr("A program on another computer has the project open, and this program cannot reach it: close the project there").to_string());
        }
        let secret = wire::Secret::from_text(&host.key).ok_or_else(|| tr("The program that has the project open is of another version: close it, then open the project again").to_string())?;
        let device = share::peer::device().map_err(|e| io_error(&e))?;
        Ok(Client { host: Box::new(host), author: String::new(), via: Via::Local { secret, admission: None }, admissions: None, peers: Peers::of(device) })
    }

    /// Writes the admission of this program into the folder of the host's admissions, unless it
    /// has one ([`share::Admission::of`]: the same for every join of one run, [`share::Stay`]). A program
    /// that cannot write there gets none: it follows the host but changes nothing.
    pub fn admit(&mut self, fs: &dyn FileSystem) {
        let Some(dir) = &self.admissions else { return };
        let (Via::Local { admission, .. } | Via::Share { admission, .. }) = &mut self.via;
        if admission.is_none() {
            *admission = share::Admission::of(fs, dir, &self.peers.device).map(Box::new);
        }
    }

    /// Asks the host to fold its journal into the files; the last folded number.
    pub fn fold(&self) -> Result<u64, Failed> {
        match self.ask(Request::Fold)? {
            Answer::Folded { seq } => Ok(seq),
            other => Err(self.failed(other)),
        }
    }

    /// Sends `txn` to the host, which applies and journals it; its number there. The drawings of
    /// deleted pages are loaded first: the host removes their files, and an undo here needs them.
    pub fn apply(&self, txn: &Txn) -> Result<u64, Failed> {
        self.hand_over(txn).map(|(seq, _)| seq)
    }

    /// [`Client::apply`] that also tells whether the host had applied `txn` before ([`Answer::AppliedBefore`]).
    fn hand_over(&self, txn: &Txn) -> Result<(u64, bool), Failed> {
        for op in &txn.ops {
            if let Op::Typed(TypedOp::Delete { object: Object::Page(page), .. }) = op {
                page.graphics();
            }
        }
        match self.ask(Request::Apply(txn.clone()))? {
            Answer::Applied { seq } => Ok((seq, false)),
            Answer::AppliedBefore { seq } => Ok((seq, true)),
            other => Err(self.failed(other)),
        }
    }

    /// The transactions the host journaled after `after` in `epoch`: [`Answer::Since`] or [`Answer::Gap`].
    pub fn since(&self, after: u64, epoch: u64) -> Result<Answer, Failed> {
        match self.ask(Request::Since { after, epoch })? {
            answer @ (Answer::Since { .. } | Answer::Gap { .. }) => Ok(answer),
            other => Err(self.failed(other)),
        }
    }

    /// The requests to join that wait for the user of the host, for a program of the same user.
    pub fn join_requests(&self) -> Result<Vec<share::peer::JoinRequest>, Failed> {
        match self.ask(Request::Joins)? {
            Answer::Joins(requests) => Ok(requests),
            other => Err(self.failed(other)),
        }
    }

    /// Approves or denies `request` of [`Client::join_requests`]; false when it waits no more.
    pub fn answer_join(&self, request: share::peer::JoinRequest, approve: bool) -> Result<bool, Failed> {
        match self.ask(Request::AnswerJoin { request: Box::new(request), approve })? {
            Answer::Answered(done) => Ok(done),
            other => Err(self.failed(other)),
        }
    }

    /// Who answered as the host at the last connection ([`share::peer::Peer`]).
    pub fn host_peer(&self) -> Option<share::peer::Peer> {
        self.peers.met.lock().ok().and_then(|met| met.clone())
    }

    /// The key of this program's user on this computer that this client proves.
    pub fn device(&self) -> &share::peer::Device {
        &self.peers.device
    }

    /// This client with the device key `device` (another user, in tests).
    pub fn with_device(self, device: Arc<share::peer::Device>) -> Client {
        Client { peers: Peers::of(device), ..self }
    }

    /// Why the host's answer `answer` is not what was asked.
    fn failed(&self, answer: Answer) -> Failed {
        match answer {
            Answer::Waiting | Answer::Later => match self.code() {
                code if code.is_empty() => Failed::Waiting(code, tr("Waiting for the host to let this computer in: it has other requests to answer first").to_string()),
                code => Failed::Waiting(code.clone(), tr_fmt!("Waiting for the host to let this computer in; the code is {}", code)),
            },
            Answer::Denied => Failed::Denied(tr("The host did not let this computer in").to_string()),
            Answer::NotAdmitted if self.is_on_share() => Failed::NotAdmitted(tr("The program cannot write to the project folder on the share: it may follow the project but not change it").to_string()),
            Answer::NotAdmitted => Failed::NotAdmitted(tr("The program cannot write to the project folder: it may follow the project but not change it").to_string()),
            other => refused(other),
        }
    }

    /// The host of the session file `file` of a share in `project_dir`, reached at its address
    /// over the network with its key, with the admission this program wrote into the folder
    /// ([`share::Admission::of`]: the same for every join of one run); none when the file
    /// names no address or key (not written yet) or its host handed the folder over.
    pub(crate) fn on_share(fs: &dyn FileSystem, project_dir: &Path, file: &SessionFile) -> Option<Client> {
        let mut client = Client::on_share_to_read(project_dir, file)?;
        client.admit(fs);
        Some(client)
    }

    /// [`Client::on_share`] without an admission yet ([`Client::admit`]).
    fn on_share_to_read(project_dir: &Path, file: &SessionFile) -> Option<Client> {
        let client = Client::on_share_at(file, &share::computer(), None)?;
        Some(Client { admissions: Some(Box::new(share::guests_dir(project_dir, file.n))), ..client })
    }

    /// [`Client::on_share`] on the computer named `here`, with `admission`.
    pub(crate) fn on_share_at(file: &SessionFile, here: &str, admission: Option<share::Admission>) -> Option<Client> {
        if file.released {
            return None;
        }
        let secret = wire::Secret::from_text(&file.key)?;
        share::peer::device_key(&file.device)?;
        let device = share::peer::device().ok()?;
        let port = file.address.rsplit_once(':').and_then(|(_, port)| port.parse().ok())?;
        // The number says nothing of a program of another computer.
        let pid = if share::same_computer(&file.computer, here) { file.pid } else { 0 };
        let host = Announcement { v: VERSION, port, key: String::new(), device: file.device.clone(), client: file.client, session: file.session.clone(), app: file.app.clone(), pid, computer: file.computer.clone() };
        Some(Client { host: Box::new(host), author: String::new(), via: Via::Share { address: file.address.clone(), secret, admission: admission.map(Box::new) }, admissions: None, peers: Peers::of(device) })
    }

    /// Whether the host is reached over the network ([`Client::on_share`]).
    pub fn is_on_share(&self) -> bool {
        matches!(self.via, Via::Share { .. })
    }

    /// The name of the host's key, which tells nothing of it ([`Awaited`]).
    pub fn awaited_name(&self) -> String {
        match &self.via {
            Via::Local { secret, .. } | Via::Share { secret, .. } => secret.name(),
        }
    }

    /// Whether the host is a session of this program (two of its windows): it answers on its thread then.
    pub(crate) fn is_of_this_program(&self) -> bool {
        HOSTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&self.awaited_name())
    }

    fn ask(&self, request: Request) -> Result<Answer, Failed> {
        let no_answer = |e: io::Error| Failed::Unanswered(tr_fmt!("The program that has the project open does not answer ({}): {}", self.host.app, io_error(&e)));
        let (secret, admission, wait) = match &self.via {
            Via::Local { secret, admission } => (secret, admission, CLIENT_TIMEOUT),
            // A host whose computer went (asleep, unplugged, cut off) sends no reset over a
            // network: every wait is bounded by what the host may take.
            Via::Share { secret, admission, .. } => (secret, admission, share_wait(&request)),
        };
        let body = serde_json::to_vec(&request).map_err(|e| Failed::Refused(e.to_string()))?;
        // Every request carries the admission: the host asks its user once for each.
        let key = admission.as_deref().map(share::Admission::token).unwrap_or_default();
        let mut busy = Busy::default();
        let (mut sealed, host, waits, word) = loop {
            let mut sealed = self.handshake(secret, &mut busy).map_err(|e| match e.kind() {
                io::ErrorKind::PermissionDenied if self.is_on_share() => Failed::OtherKey(tr("The program that has the project open on the share does not hold the key of its session file that this one read: the connection is refused").to_string()),
                io::ErrorKind::PermissionDenied => Failed::OtherKey(tr("The request does not carry the key of the session file").to_string()),
                _ => no_answer(e),
            })?;
            // Every connection is a new one: only the host of the session file gets or gives anything.
            let host = sealed.peer().clone();
            if share::peer::device_key(&self.host.device).as_deref() != Some(host.key.as_str()) {
                return Err(Failed::OtherKey(tr("Another computer or user than the one of the session file answers as the host of the project: nothing is sent to it").to_string()));
            }
            sealed.wait_at_most(wait).map_err(no_answer)?;
            if let Ok(mut met) = self.peers.met.lock() {
                *met = Some(host.clone());
            }
            let waits = self.peers.waiting(&host.key, &key).map(|w| w.number);
            let head = Head { v: VERSION, len: body.len() as u64, key: key.clone(), changes: matches!(request, Request::Apply(_)), waits: waits.clone(), author: self.author.clone() };
            let head = serde_json::to_vec(&head).map_err(|e| Failed::Refused(e.to_string()))?;
            match sealed.send(&head).and_then(|()| heard(&mut sealed)) {
                Ok(word) => break (sealed, host, waits, word),
                // The host has no place for the connection now: nothing of the request was sent.
                Err(e) if busy.again(&e) => {}
                Err(e) => return Err(no_answer(e)),
            }
        };
        let taken = matches!(word, Word::Go);
        let answer = match word {
            Word::Go => {
                // Nothing of the project goes to a host the user has to confirm first.
                self.held_for_confirmation()?;
                sealed.send(&body).map_err(no_answer)?;
                let Some(line) = sealed.receive().map_err(no_answer)? else {
                    return Err(no_answer(io::Error::from(io::ErrorKind::UnexpectedEof)));
                };
                serde_json::from_slice(&line).map_err(|e| no_answer(io::Error::new(io::ErrorKind::InvalidData, e)))?
            }
            Word::Commit => self.begin_request(&mut sealed, &host.key, &key, waits.as_deref()).map_err(no_answer)?,
            Word::Done(answer) => answer,
            Word::Number(_) => return Err(no_answer(io::Error::from(io::ErrorKind::InvalidData))),
        };
        // Before it takes the request a host only says that it does not: whatever else it says
        // would come from one the user did not confirm.
        if !taken && !matches!(answer, Answer::Waiting | Answer::Later | Answer::Denied | Answer::NotAdmitted | Answer::Refused(_)) {
            return Err(no_answer(io::Error::from(io::ErrorKind::InvalidData)));
        }
        match answer {
            Answer::Waiting | Answer::Later => {
                // The host shows it no more: its code is none.
                if matches!(answer, Answer::Later) && waits.is_some() && self.peers.waiting(&host.key, &key).map(|w| w.number) == waits {
                    self.peers.set_waiting(None);
                }
                self.held_for_confirmation()?;
            }
            Answer::Denied => self.peers.set_waiting(None),
            _ if !taken => {}
            Answer::NotAdmitted => {}
            _ => {
                self.met_host();
                self.peers.set_waiting(None);
            }
        }
        Ok(answer)
    }

    /// Begins a request to join at the host of the key `host`: this program commits to a random
    /// number, gets the host's, makes the code of both itself ([`share::peer::join_code`]) and
    /// then shows its number. One connection at a time, and as many in a minute as a host allows
    /// ([`BEGUN`]), so that a program between the two cannot have it make codes until one fits.
    /// Another connection that began one since this one named the request `named` shares it.
    fn begin_request(&self, sealed: &mut wire::Sealed, host: &str, admission: &str, named: Option<&str>) -> io::Result<Answer> {
        let _beginning = self.peers.beginning.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.peers.waiting(host, admission).is_some_and(|w| Some(w.number.as_str()) != named) {
            return Ok(Answer::Waiting);
        }
        let own = self.peers.device.public();
        if !may_begin(&own, uuid::now_ms()) {
            return Ok(Answer::Later);
        }
        let joining = share::peer::Joining { host, guest: &own, admission: Some(admission).filter(|id| !id.is_empty()) };
        let ours = wire::fresh()?;
        sealed.send(&joining.commitment(&ours))?;
        let number = match heard(sealed)? {
            Word::Number(number) => number,
            Word::Done(answer) => return Ok(answer),
            _ => return Err(io::Error::from(io::ErrorKind::InvalidData)),
        };
        let theirs = wire::unhex::<32>(&number).ok_or(io::ErrorKind::InvalidData)?;
        self.peers.set_waiting(Some(Waits { host: host.to_string(), admission: admission.to_string(), number: wire::hex(&theirs), code: share::peer::join_code(&joining, &ours, &theirs) }));
        sealed.send(&ours)?;
        match heard(sealed)? {
            Word::Done(answer) => {
                if !matches!(answer, Answer::Waiting) {
                    self.peers.set_waiting(None);
                }
                Ok(answer)
            }
            _ => Err(io::Error::from(io::ErrorKind::InvalidData)),
        }
    }

    /// The code of the request to join that waits for the host's user, as this program made it; empty without one.
    fn code(&self) -> String {
        let (Via::Local { admission, .. } | Via::Share { admission, .. }) = &self.via;
        let admission = admission.as_deref().map(share::Admission::token).unwrap_or_default();
        self.host_peer().and_then(|host| self.peers.waiting(&host.key, &admission)).map(|w| w.code).unwrap_or_default()
    }

    /// Adds the key of the host that let this computer in to the keys met, once; one the keys
    /// met before warn of is kept to tell ([`Client::take_host_warning`]).
    fn met_host(&self) {
        let Some((host, recognition, code)) = self.host_seen() else { return };
        match self.peers.recorded.lock() {
            Ok(mut recorded) if recorded.as_ref() != Some(&host.key) => *recorded = Some(host.key.clone()),
            _ => return,
        }
        if !matches!(recognition, share::peer::Recognition::Known { .. } | share::peer::Recognition::New) {
            if let Ok(mut warning) = self.peers.warning.lock() {
                *warning = Some((host.clone(), recognition, code));
            }
        }
        let Some(dir) = share::peer::device_dir() else { return };
        _ = share::peer::KnownPeers::change(dir, |known| known.accept(&host, uuid::now_ms()));
    }

    /// Sends nothing of the project to a host whose key the keys met warn of (another key than
    /// before, a name like that of another, another name than before, a list that cannot be read) until this program's user confirmed it: in its window,
    /// or by its key ([`share::peer::confirm_host_key`]) for a program without one.
    fn held_for_confirmation(&self) -> Result<(), Failed> {
        self.hold(self.host_seen())
    }

    /// [`Client::held_for_confirmation`] of the host `seen`.
    fn hold(&self, seen: Option<Seen>) -> Result<(), Failed> {
        let Some(seen) = seen else { return Ok(()) };
        let (host, recognition, code) = &seen;
        if self.peers.is_confirmed(&host.key) {
            return Ok(());
        }
        let Some(warning) = recognition.host_warning() else {
            self.peers.set_confirmed(&host.key);
            return Ok(());
        };
        if share::peer::host_key_confirmed(&host.key) {
            self.peers.set_confirmed(&host.key);
            return Ok(());
        }
        let why = if !self.peers.asks.load(Ordering::SeqCst) {
            let confirm = tr_fmt!(
                "The host calls itself \"{}\" (\"{}\"). Ask your user to compare its key {} with the one the host's program shows, then confirm it: --confirm-host {} on the command line, share_confirm_host in MCP.",
                host.user,
                host.computer,
                host.key,
                host.key
            );
            format!("{warning} {confirm}")
        } else {
            match (self.edits(), code.is_empty()) {
                (true, false) => tr_fmt!("Join {} ({}) as editor? Compare the code {} first.", host.user, host.computer, code),
                (false, false) => tr_fmt!("Join {} ({}) as reader? Compare the code {} first.", host.user, host.computer, code),
                (true, true) => tr_fmt!("Join {} ({}) as editor? Compare the host's key first: {}", host.user, host.computer, host.key),
                (false, true) => tr_fmt!("Join {} ({}) as reader? Compare the host's key first: {}", host.user, host.computer, host.key),
            }
        };
        let code = code.clone();
        if let Ok(mut unconfirmed) = self.peers.unconfirmed.lock() {
            *unconfirmed = Some(seen);
        }
        Err(Failed::Waiting(code, why))
    }

    /// Holds every request to a host whose key the keys met warn of until this program's user
    /// confirms it ([`Client::confirm_host`]); for a program with a window to ask in.
    pub fn asking_to_confirm(self) -> Client {
        self.peers.asks.store(true, Ordering::SeqCst);
        self
    }

    /// The host this program waits to confirm ([`Client::asking_to_confirm`]) and whether it joins to edit.
    pub fn host_to_confirm(&self) -> Option<(Seen, bool)> {
        let mut seen = self.peers.unconfirmed.lock().ok()?.clone().filter(|(host, ..)| !self.peers.is_confirmed(&host.key))?;
        seen.2 = self.code();
        Some((seen, self.edits()))
    }

    /// The user confirmed the host of the device key `host`: the requests go to it, and to no other.
    pub fn confirm_host(&self, host: &str) {
        self.peers.set_confirmed(host);
        share::peer::confirm_host_key(host);
    }

    /// Whether this program joined to change the project: it wrote its admission ([`Client::admit`]).
    pub fn edits(&self) -> bool {
        let (Via::Local { admission, .. } | Via::Share { admission, .. }) = &self.via;
        admission.is_some()
    }

    /// Who answered as the host at the last connection, what the keys met before say of it and the
    /// code of the request that waits; none before a connection or for a host of this program's own user.
    pub fn host_seen(&self) -> Option<Seen> {
        let host = self.host_peer().filter(|host| host.key != self.peers.device.public())?;
        let recognition = share::peer::Recognition::of(&host, share::peer::device_dir());
        Some((host, recognition, self.code()))
    }

    /// The host that let this program in with a key the keys met before warn of, once.
    pub fn take_host_warning(&self) -> Option<Seen> {
        self.peers.warning.lock().ok().and_then(|mut warning| warning.take())
    }

    /// A connection to the host that proved the key `secret` both ways. One the host cut off in
    /// the handshake (it made room for others, [`MAX_HANDSHAKES`]) is tried again as long as `busy`
    /// allows: nothing was sent yet. One the host does not take (it went), does not answer in
    /// time, or whose key does not hold is not.
    fn handshake(&self, secret: &wire::Secret, busy: &mut Busy) -> io::Result<wire::Sealed> {
        loop {
            let stream = match &self.via {
                Via::Local { .. } => TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.host.port)), CONNECT_TIMEOUT)?,
                Via::Share { address, .. } => connect_any(address)?,
            };
            match wire::connect(stream, secret, &self.peers.device) {
                Err(e) if busy.again(&e) => {}
                done => return done,
            }
        }
    }
}

/// The next word of the host.
fn heard(sealed: &mut wire::Sealed) -> io::Result<Word> {
    let wait = sealed.stream().read_timeout()?.unwrap_or(wire::IDLE);
    let word = sealed.receive_within(UNADMITTED, wait)?.ok_or(io::ErrorKind::UnexpectedEof)?;
    serde_json::from_slice(&word).map_err(io::Error::from)
}

/// The tries of a request at a host that closes the connection before its first word: it has no
/// place for it now ([`CONNECTIONS_PER_ADDRESS`], [`MAX_HANDSHAKES`], [`MAX_CONNECTIONS`]), or
/// cannot read the admission for a moment. A host that went takes no connection.
#[derive(Default)]
struct Busy {
    tries: u32,
}

impl Busy {
    /// Whether to try again after `e`, once it waited: longer each time, and each guest another
    /// time, so that those sent away together do not come back together.
    fn again(&mut self, e: &io::Error) -> bool {
        self.tries += 1;
        if self.tries >= BUSY_TRIES || !cut_off(e) {
            return false;
        }
        let wait = (BUSY_BACKOFF * (1 << (self.tries - 1).min(8))).min(BUSY_LONGEST);
        let part = wire::fresh().map_or(128, |random| u32::from(random[0]));
        std::thread::sleep(wait / 2 + wait * part / 255);
        true
    }
}

/// Whether the connection ended in `e` because the host closed or cut off the connection.
fn cut_off(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted | io::ErrorKind::BrokenPipe)
}

/// How long a guest of a share waits for the answer to `request`: what its host may take for
/// it, and a margin for the network and the share. A fold may take as long as on one computer.
fn share_wait(request: &Request) -> Duration {
    match request {
        Request::Since { .. } => SINCE_WAIT + Duration::from_secs(5),
        Request::Apply(_) | Request::Joins | Request::AnswerJoin { .. } => ANSWER_TIMEOUT + Duration::from_secs(20),
        Request::Fold => CLIENT_TIMEOUT,
    }
}

/// A connection to `address` (`host:port`), trying each of its addresses.
fn connect_any(address: &str) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, address.to_string());
    for at in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&at, CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Why a request of a [`Client`] failed, in the language of the moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Failed {
    /// The host did not answer: it did not take the request in time (withdrawn, not done), or it
    /// cannot be reached; only when it took the request and went before the answer may it have done it.
    Unanswered(String),
    /// The host answered that it did not do it.
    Refused(String),
    /// The computer waits for the host's user to let it in ([`Answer::Waiting`]): the code both
    /// screens show (empty while the host does not show the request), and the text to show; asked again later.
    Waiting(String, String),
    /// The host's user did not let the computer in ([`Answer::Denied`]).
    Denied(String),
    /// The host does not take changes of this program, which wrote no admission into the folder
    /// ([`Answer::NotAdmitted`]): it may follow the host, and asking again changes nothing.
    NotAdmitted(String),
    /// The program at the host's address does not hold the key of the session file this one
    /// read (a host that came after it, at its port): nothing was sent, and the host this one
    /// joined is not there; it reads the session file again to find the one that is.
    OtherKey(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failed::Unanswered(why) | Failed::Refused(why) | Failed::NotAdmitted(why) | Failed::OtherKey(why) | Failed::Waiting(_, why) | Failed::Denied(why) => f.write_str(why),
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
    let Some(waiting) = pending.waiting() else {
        return match asked {
            Ok(Some(seq)) => Ok(seq),
            _ => journal::folded_seq(fs, project_dir).map_err(|e| io_error(&e)),
        };
    };
    let why = asked.err().unwrap_or_else(|| waiting.to_string());
    Err(tr_fmt!("The commit is refused: {}. Close the program or open the project once in the editor or the command line, then commit again", why))
}

#[cfg(test)]
mod tests;
