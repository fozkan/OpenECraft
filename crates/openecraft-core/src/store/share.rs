//! A project folder on a network share (ADR 0008, `docs/architecture/collaboration.md`,
//! "Collaboration on a network share"; plan 3.26 PR 5): the program that opens it first hosts
//! it under the lease of [`super::lease`] instead of the lock of the operating system, which a
//! share is not trusted to keep, and the next ones join it over the network ([`open`]).
//!
//! The host listens on the address of its computer guests reach it at ([`reached`]) and writes
//! it, with a new key of the operating system's random numbers, into its session file
//! `.session/<n>.json`; only who can read the share reads the key. A guest connects to that
//! address and both prove that they know the key before a request passes ([`wire`]); then the
//! requests and answers of one computer ([`super::local`]) go sealed. A guest that changes the
//! project also shows that it could write to the folder ([`Admission`]): reading the key is
//! not enough (`docs/architecture/collaboration.md`, "Security of the connections"). A heartbeat renews the lease while the host runs, also when
//! nobody edits ([`Hosting`]). The host puts every transaction on the share before it
//! confirms it, and checks the lease before and after ([`confirmed`]), so that a host that woke
//! after a takeover writes and confirms nothing the new host does not replay. When the
//! heartbeat is older than the lease, the next program that opens the folder takes it over
//! with the next number ([`lease::claim`]): it moves the old host's fence aside, replays the
//! old host's journal up to its last complete line ([`taken_over_lines`]) and numbers its
//! lines after it; a host that finds a higher number rejoins as a guest ([`Host::lost`]).
//! A host that closes hands the folder over at once.

pub mod peer;
pub mod wire;

use super::lease::{self, Claim, Held, LeaseError, SessionFile, Times};
use super::local::{self, Client, Guard, Host, Join, Listening, Wake, ANSWER_TIMEOUT};
use super::journal;
use super::replay;
use crate::fsys::{self, FileSystem, Fs};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::io;
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

/// The clock of a program in milliseconds since 1970 instead of the share's ([`Options::share_time`]; tests).
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// How a program hosts a folder on a share.
#[derive(Clone, Debug)]
pub struct Options {
    /// The lease and the heartbeat (project settings).
    pub times: Times,
    /// Where the host listens: unspecified for the one address guests reach it at ([`reached`];
    /// 127.0.0.1 in tests).
    pub bind: IpAddr,
    /// How often the heartbeat looks whether a renewal is due (each look asks the share for its time).
    pub tick: Duration,
    /// Whether the lease keeps the time of the share, which all its computers have in common
    /// ([`lease::share_now`]); off: that of the clock given to [`open`] (tests).
    pub share_time: bool,
    /// Whether the host compares the heartbeat it wrote with the time the share gave its session
    /// file after each renewal, and confirms no guest's transaction while they differ by more than
    /// a quarter of the lease ([`super::lease::Held::off_clock`]); off for a file system without
    /// the clock of the lease (tests).
    pub check_clock: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { times: Times::default(), bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED), tick: Duration::from_secs(5), share_time: true, check_clock: true }
    }
}

impl Options {
    /// Listening on 127.0.0.1 only, with a quick heartbeat and the clocks of the tests: several
    /// programs of one computer (tests).
    pub fn loopback() -> Options {
        Options { bind: IpAddr::V4(Ipv4Addr::LOCALHOST), tick: Duration::from_millis(10), share_time: false, check_clock: false, ..Options::default() }
    }
}

/// The program that opens a folder: the client number and the editing session of its
/// journal, the number of its last line, the program's name (`editor`).
#[derive(Clone, Copy, Debug)]
pub struct Me<'a> {
    pub client: u16,
    pub session: &'a str,
    pub seq: u64,
    pub app: &'a str,
}

/// What a program finds that opens a folder on a share.
pub enum Opened {
    /// It hosts the folder under the lease.
    Host(Box<Host>),
    /// Another program hosts it: the requests go to it over the network.
    Guest(Client),
}

/// Why a program could not open a folder on a share ([`open`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Unopened {
    /// Another program hosts it but has not written yet where it is reached (or has just
    /// handed it over): asked again a moment later.
    NotAnnounced(String),
    /// The folder or its sessions cannot be read, or the program cannot listen: asking again
    /// at once would only wait for the share again.
    Failed(String),
}

impl std::fmt::Display for Unopened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unopened::NotAnnounced(why) | Unopened::Failed(why) => f.write_str(why),
        }
    }
}

/// Opens the project folder `project_dir` on a share at the time of the share (of `clock` without
/// [`Options::share_time`]): hosts it when no
/// program renewed its lease within the lease (taking it over from the host before), or joins
/// the program that hosts it, also one of this computer that holds the lock of the operating
/// system on it ([`super::local`]). An error when the folder cannot be read ([`Unopened::Failed`])
/// or its host has not written where it is reached yet ([`Unopened::NotAnnounced`]).
pub fn open(fs: Fs, project_dir: &Path, me: &Me, options: &Options, clock: Clock, wake: Wake) -> Result<Opened, Unopened> {
    let fail = |e: io::Error| Unopened::Failed(io_error(&e));
    if !fs.stat(project_dir).map_err(fail)?.is_dir {
        return Err(fail(io::Error::new(io::ErrorKind::NotADirectory, project_dir.display().to_string())));
    }
    // A program that took the folder under the lock (it did not tell it lies on a share) hosts it.
    if local::is_hosted(&*fs, project_dir) {
        return join_locked(&*fs, project_dir);
    }
    let (bind, address) = reached(options.bind);
    let listener = TcpListener::bind((bind, 0)).map_err(fail)?;
    let port = listener.local_addr().map_err(fail)?.port();
    let secret = wire::Secret::random().map_err(fail)?;
    let folded = journal::folded_seq(&*fs, project_dir).unwrap_or(0);
    let file = SessionFile {
        computer: computer(),
        user: peer::user_name(),
        client: me.client,
        session: me.session.to_string(),
        folded,
        address: format!("{address}:{port}"),
        version: env!("CARGO_PKG_VERSION").to_string(),
        key: secret.to_text(),
        device: peer::device().map_err(fail)?.public(),
        app: me.app.to_string(),
        pid: super::local::program_number(&*fs),
        ..Default::default()
    };
    let now = if options.share_time { lease::share_now(&*fs, project_dir) } else { clock() };
    match lease::claim(fs.clone(), project_dir, file, now, options.times).map_err(fail)? {
        // A program that took the lock meanwhile looks for the lease after it, as this one for
        // the lock: of two that start at once, one sees the other.
        Claim::Host(lease) if local::is_hosted(&*fs, project_dir) => {
            _ = lease.release(folded);
            join_locked(&*fs, project_dir)
        }
        Claim::Host(lease) => {
            let admit = Admit::new(fs.clone(), project_dir, lease.file().n);
            // A try of this session before that did not host leaves its journal as it is.
            let previous = lease.previous().iter().filter(|f| (f.client, f.session.as_str()) != (me.client, me.session)).cloned().collect();
            let held = if options.share_time { Held::new(lease) } else { Held::with_clock(lease, move || clock()) };
            let hosting = Hosting::start(held.clone(), folded, previous, options, Arc::clone(&wake)).map_err(|e| {
                // Nobody waits for a host that did not start.
                _ = held.release(folded);
                fail(e)
            })?;
            Host::listening(listener, Listening::new(secret, admit, true, project_dir).map_err(fail)?, Guard::Lease(Box::new(hosting)), me.seq, wake, ANSWER_TIMEOUT).map(|host| Opened::Host(Box::new(host))).map_err(fail)
        }
        Claim::Held(file) => join(&*fs, project_dir, &file),
        // Another program took the next number first: it hosts now.
        Claim::Lost => match lease::current(&*fs, project_dir).map_err(fail)? {
            Some((_, Some(file))) => join(&*fs, project_dir, &file),
            _ => Err(not_announced()),
        },
    }
}

fn not_announced() -> Unopened {
    Unopened::NotAnnounced(tr("Another program hosts the project on the share but has not written yet where it is reached").to_string())
}

/// The host of the session file `file` of `project_dir`.
fn join(fs: &dyn FileSystem, project_dir: &Path, file: &SessionFile) -> Result<Opened, Unopened> {
    if let Some(why) = other_version(file) {
        return Err(Unopened::Failed(why));
    }
    Client::on_share(fs, project_dir, file).map(Opened::Guest).ok_or_else(not_announced)
}

/// Why this program does not join the host of `file`, whose connections are of another version
/// ([`wire::MAGIC`]): neither side falls back to the version of the other.
pub(crate) fn other_version(file: &SessionFile) -> Option<String> {
    let other = wire::another_version(&file.key).filter(|_| !file.released)?;
    Some(tr_fmt!("{} has the project open with OpenECraft {} (connection version {}), this program is OpenECraft {} (connection version {}): everyone who shares the folder has to use the same version", peer::clean_name(&file.computer), peer::clean_name(&file.version), other, env!("CARGO_PKG_VERSION"), wire::VERSION))
}

/// The program of this computer that holds the lock of the operating system on `project_dir`.
fn join_locked(fs: &dyn FileSystem, project_dir: &Path) -> Result<Opened, Unopened> {
    match Client::join(fs, project_dir) {
        Ok(Join::Joined(client)) => Ok(Opened::Guest(client)),
        // It closed meanwhile, or has not written its session file yet.
        Ok(Join::Alone) => Err(not_announced()),
        Err(why) => Err(Unopened::NotAnnounced(why)),
    }
}

/// The folder of the admissions of the guests of session `n` ([`Admission`]).
pub(crate) fn guests_dir(project_dir: &Path, n: u64) -> PathBuf {
    project_dir.join(local::SESSION_DIR).join(format!("{GUESTS}{n}"))
}

/// The start of the name of a folder of admissions ([`guests_dir`]).
pub(crate) const GUESTS: &str = "guests-";
/// What the file of an admission starts with: the kind of the device key it names.
const ADMISSION_KEY: &str = "x25519";
/// The longest file of an admission that is read.
const ADMISSION_MAX: u64 = 128;
/// How long a host believes an admission it read before it reads its file again: one removed
/// from the folder admits nothing more after that, not only from the next host on.
const ADMIT_CACHE: Duration = Duration::from_secs(5);
/// How often a program tries to write its admission (a share that fails for a moment).
const ADMISSION_TRIES: usize = 3;

/// The admissions this program wrote, by the folder of the sessions of their project, each with
/// the folder its file is in: a program that joins the hosts of a project again (a connection
/// lost, another host, a second window) shows the same one, so that the host's user is asked
/// once. It ends with the last [`Stay`].
static WRITTEN: Mutex<BTreeMap<PathBuf, (PathBuf, Admission)>> = Mutex::new(BTreeMap::new());

/// The windows of this program that are guests of a project, by the folder of its sessions.
static STAYS: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

/// A window of this program is a guest of a project folder until this is dropped, also while it
/// changes hosts. The last one of a folder ends the admission of the program ([`Admission`]): the
/// next join to edit is a new one, which the host's user is asked for.
pub struct Stay {
    sessions: PathBuf,
    /// The host is a window of this program, which answers what was sent later: the file stays.
    pub keep_file: bool,
}

impl Stay {
    pub fn new(project_dir: &Path) -> Stay {
        let sessions = project_dir.join(local::SESSION_DIR);
        *STAYS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(sessions.clone()).or_default() += 1;
        Stay { sessions, keep_file: false }
    }

    /// Whether this is a stay in the folder `project_dir`.
    pub fn is_in(&self, project_dir: &Path) -> bool {
        self.sessions == project_dir.join(local::SESSION_DIR)
    }
}

impl Drop for Stay {
    fn drop(&mut self) {
        let mut stays = STAYS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let left = stays.get(&self.sessions).map_or(0, |n| n - 1);
        if left > 0 {
            stays.insert(self.sessions.clone(), left);
            return;
        }
        stays.remove(&self.sessions);
        let written = WRITTEN.lock().ok().and_then(|mut written| written.remove(&self.sessions));
        if let Some((dir, admission)) = written.filter(|_| !self.keep_file) {
            _ = crate::fsys::Native.remove_file(&dir.join(&admission.id));
        }
    }
}

/// What a guest of a share shows that it may change the project: who reads the share reads
/// the key of the session file, also who may only read the folder. So a guest writes a file
/// into the folder of the session's admissions ([`guests_dir`]), named by a random id and
/// holding the public key of its user on its computer ([`peer::Device`]), and names the id
/// with each request that changes the project; the host takes it only on a connection whose
/// other end proved that key ([`wire::Sealed::peer`]): nothing secret crosses the network, and
/// what a guest sends is worth nothing on another connection. Who cannot write to the folder
/// writes no admission: it follows the host but changes nothing. A fold needs none: it writes
/// only what the host journaled. A program on the same computer as the host does the same in
/// the folder of that host ([`local::LOCAL_GUESTS`]).
#[derive(Clone, Debug)]
pub struct Admission {
    id: String,
    /// What its file holds: [`ADMISSION_KEY`] and the device key.
    held: String,
}

impl Admission {
    /// Writes the admission of `device` into the folder of admissions `dir`; none when this
    /// program cannot write there (or the operating system gives no random numbers).
    pub(crate) fn write_in(fs: &dyn FileSystem, dir: &Path, device: &peer::Device) -> Option<Admission> {
        let id = wire::Secret::random().ok()?.name();
        let held = format!("{ADMISSION_KEY} {}", device.public());
        fsys::create_own_dir(fs, dir).ok()?;
        fs.create_new(&dir.join(&id), held.as_bytes()).ok()?;
        Some(Admission { id, held })
    }

    /// The admission of `device` in the folder of admissions `dir`: the one this program has for
    /// the project, written there too when it is of the folder of a host before; a new one when it
    /// has none or its file was removed, tried a few times; none when the program cannot write there.
    pub(crate) fn of(fs: &dyn FileSystem, dir: &Path, device: &peer::Device) -> Option<Admission> {
        let held = format!("{ADMISSION_KEY} {}", device.public());
        let sessions = dir.parent().unwrap_or(dir);
        let kept = WRITTEN.lock().ok().and_then(|written| written.get(sessions).cloned()).filter(|(_, kept)| kept.held == held);
        let again = kept.and_then(|(at, kept)| {
            let file = dir.join(&kept.id);
            let there = match fsys::read_short(fs, &file, ADMISSION_MAX) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).trim() == held,
                // Removed from the folder: revoked, not written again. The folder of one computer is
                // emptied by each host that starts.
                Err(e) if e.kind() == io::ErrorKind::NotFound => (at != dir || dir.ends_with(local::LOCAL_GUESTS)) && fsys::create_own_dir(fs, dir).and_then(|()| fs.create_new(&file, held.as_bytes())).is_ok(),
                // No file of an admission.
                Err(e) if e.kind() == io::ErrorKind::InvalidData => false,
                // The share fails for a moment.
                Err(_) => at == dir,
            };
            there.then_some(kept)
        });
        let written = again.or_else(|| (0..ADMISSION_TRIES).find_map(|_| Admission::write_in(fs, dir, device)))?;
        if let Ok(mut all) = WRITTEN.lock() {
            all.insert(sessions.to_path_buf(), (dir.to_path_buf(), written.clone()));
        }
        Some(written)
    }

    /// What a request carries: the id.
    pub(crate) fn token(&self) -> String {
        self.id.clone()
    }
}

/// Whether `id` is one of an admission, which names its file: 16 hexadecimal digits.
pub(crate) fn is_admission_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The host's check of the admissions of its guests ([`Admission`]): the files of the folder
/// of its session, each read again after [`ADMIT_CACHE`].
#[derive(Clone)]
pub struct Admit {
    fs: Fs,
    dir: PathBuf,
    known: Arc<Mutex<BTreeMap<String, (String, SystemTime)>>>,
    pub(crate) ttl: Duration,
}

impl Admit {
    /// The admissions of session `n` of `project_dir`.
    pub(crate) fn new(fs: Fs, project_dir: &Path, n: u64) -> Admit {
        Admit::at(fs, guests_dir(project_dir, n))
    }

    /// The admissions of the folder `dir`.
    pub(crate) fn at(fs: Fs, dir: PathBuf) -> Admit {
        Admit { fs, dir, known: Arc::default(), ttl: ADMIT_CACHE }
    }

    /// The file system of the admissions, whose clock the host keeps its time by.
    pub(crate) fn file_system(&self) -> &Fs {
        &self.fs
    }

    /// Whether the admission `id` ([`Admission::token`]) names the device key `key` (of the
    /// other end of the connection it came on); none when its file cannot be read now other
    /// than because it is not there (the share fails for a moment) and was not read before:
    /// neither, the host answers nothing and the guest asks again. One read before holds while
    /// its file cannot be read: only one that is gone, or names another key, admits no more.
    pub(crate) fn admits(&self, id: &str, key: &str) -> Option<bool> {
        // The id names a file.
        if !is_admission_id(id) || key.is_empty() {
            return Some(false);
        }
        let shown = format!("{ADMISSION_KEY} {key}");
        let known = || self.known.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((held, _)) = known().get(id).filter(|(_, read)| !self.fs.now().duration_since(*read).is_ok_and(|age| age >= self.ttl)) {
            return Some(*held == shown);
        }
        // Read without the lock: a slow file holds up no other guest. Another user may have
        // written it, or put a link there: only a short file is read.
        let read = match self.fs.link_target(&self.dir) {
            None => fsys::read_short(&*self.fs, &self.dir.join(id), ADMISSION_MAX),
            Some(_) => Err(io::Error::from(io::ErrorKind::InvalidData)),
        };
        let held = match read {
            Ok(bytes) => String::from_utf8_lossy(&bytes).trim().to_string(),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidData) => String::new(),
            Err(_) => return known().get(id).map(|(held, _)| *held == shown),
        };
        // Only an admission is kept.
        if held.strip_prefix(ADMISSION_KEY).and_then(peer::device_key).is_none() {
            known().remove(id);
            return Some(false);
        }
        let admitted = held == shown;
        known().insert(id.to_string(), (held, self.fs.now()));
        Some(admitted)
    }
}

/// Where a host of the option `bind` listens, and the address guests reach it at: `bind` when
/// it names one; else the address of the computer on its network (the one its traffic leaves
/// from), and the host listens on it alone, not on every network of the computer (a VPN, a
/// virtual switch, the Wi-Fi of a hotel). Without one it listens on every address and is
/// reached by its name.
fn reached(bind: IpAddr) -> (IpAddr, String) {
    if !bind.is_unspecified() {
        return (bind, bind.to_string());
    }
    // Connecting a socket without a connection sends nothing; it only picks the way out.
    let ip = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).and_then(|()| socket.local_addr()));
    match ip {
        Ok(at) if !at.ip().is_unspecified() && !at.ip().is_loopback() => (at.ip(), at.ip().to_string()),
        _ => (bind, computer()),
    }
}

/// The lines of the journal the hosts before `host` left that the files lack, their own too
/// while their program still holds them (asleep on another computer): what a new host replays.
/// How far it read the lines of each is recorded ([`journal::write_cut`]), at least up to the folded
/// number, whose lines are in the files and gone from the journal: what that host
/// writes later, before it notices that it lost the folder, is never read; it sends that to
/// the new host instead; a host that handed the folder over writes nothing more and gets none, and
/// what a host between recorded stays.
/// An error when the journal cannot be read or the cut cannot be written: a new host must not
/// host then (`Session::host_or_follow_after`): without the cut the old host sends all its lines not folded.
pub fn taken_over_lines(fs: &dyn FileSystem, project_dir: &Path, host: &Host) -> io::Result<replay::Pending> {
    let before = host.taken_over();
    let sessions: Vec<(u16, &str)> = before.iter().map(|f| (f.client, f.session.as_str())).collect();
    let folded = journal::folded_seq(fs, project_dir)?;
    let mut pending = replay::pending_taken_over(fs, project_dir, &sessions)?;
    // Before any cut: the next fold would count the lines not read as folded.
    if let Some(e) = pending.take_unread() {
        return Err(e);
    }
    for f in before.iter().filter(|f| !f.released) {
        // Its file, not its number: one the share does not give for a moment must not be written over.
        let recorded = journal::cut_name(f.client, &f.session).is_some_and(|name| fs.stat(&project_dir.join(journal::DIR).join(name)).is_ok_and(|s| !s.is_dir && !s.is_special));
        if !recorded {
            journal::write_cut(fs, project_dir, f.client, &f.session, pending.taken_over_seq(f.client, &f.session).max(folded))?;
        }
    }
    Ok(pending)
}

/// What a host answers the transaction of a guest ([`confirmed`]).
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub enum Confirmed {
    /// Applied and on the share under this number, the lease held before and after.
    Applied(u64),
    /// Not applied (a value the host changed meanwhile), and why: the guest takes its step back.
    Refused(String),
    /// No answer ([`local::Failed::Unanswered`]): the lease was lost, or could not be checked
    /// (the share), before the line was written or after it (whether a new host read the line
    /// is not known then). The guest sends the transaction again, to this host or the next, which
    /// knows one that is in the project already by its name ([`journal::Journal::number_of`]).
    Unanswered,
}

/// Applies the transaction of a guest with `apply` (the step and the line of the journal on
/// the share; its number, or why it is refused) between two checks of the lease of the host
/// (`lease` on `state`): what the guest is answered. A check that fails, also for a moment, is
/// no refusal: a refused step is gone for the guest, while the share may come back with the
/// lease still held. The session makes the second check beside its window, once the line is on the disk
/// (`Hosting::checker`).
#[cfg(test)]
pub fn confirmed<S>(state: &mut S, lease: impl Fn(&S) -> Result<(), LeaseError>, apply: impl FnOnce(&mut S) -> Result<u64, String>) -> Confirmed {
    if lease(state).is_err() {
        return Confirmed::Unanswered;
    }
    let seq = match apply(state) {
        Ok(seq) => seq,
        Err(why) => return Confirmed::Refused(why),
    };
    match lease(state) {
        Ok(()) => Confirmed::Applied(seq),
        Err(_) => Confirmed::Unanswered,
    }
}

/// The lease of a host on a share and its heartbeat: a thread renews the lease when it is due
/// while the host runs and notices when another program took over. Handed over when it goes,
/// unless it was lost.
pub struct Hosting {
    held: Held,
    folded: Arc<AtomicU64>,
    lost: Arc<AtomicBool>,
    /// The seconds the clock of the host was off the share's at the last renewal, 0 when it was
    /// not ([`Options::check_clock`]).
    off: Arc<AtomicU64>,
    check_clock: bool,
    stop: Option<Sender<()>>,
    beat: Option<JoinHandle<()>>,
    previous: Vec<SessionFile>,
}

impl Hosting {
    /// Starts the heartbeat of `held`, looking every `options.tick` whether a renewal is due;
    /// `wake` is called when it finds that another program took over.
    fn start(held: Held, folded: u64, previous: Vec<SessionFile>, options: &Options, wake: Wake) -> io::Result<Hosting> {
        let (tick, check_clock) = (options.tick, options.check_clock);
        let folded = Arc::new(AtomicU64::new(folded));
        let lost = Arc::new(AtomicBool::new(false));
        let off = Arc::new(AtomicU64::new(0));
        if check_clock {
            off.store(held.off_clock().unwrap_or(0), Ordering::SeqCst);
        }
        let (stop, stopped) = mpsc::channel::<()>();
        let (beating, beat_folded, beat_lost, beat_off) = (held.clone(), Arc::clone(&folded), Arc::clone(&lost), Arc::clone(&off));
        let beat = std::thread::Builder::new().name("share-heartbeat".into()).spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(tick) {
                match beating.renew_if_due(beat_folded.load(Ordering::SeqCst)) {
                    Err(LeaseError::Lost { .. }) => {
                        beat_lost.store(true, Ordering::SeqCst);
                        wake();
                        return;
                    }
                    Ok(true) if check_clock => beat_off.store(beating.off_clock().unwrap_or(0), Ordering::SeqCst),
                    _ => {}
                }
            }
        })?;
        Ok(Hosting { held, folded, lost, off, check_clock, stop: Some(stop), beat: Some(beat), previous })
    }

    pub fn held(&self) -> &Held {
        &self.held
    }

    /// The session files of the hosts before, which this one took over from.
    pub fn previous(&self) -> &[SessionFile] {
        &self.previous
    }

    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }

    pub fn set_folded(&self, seq: u64) {
        self.folded.store(seq, Ordering::SeqCst);
    }

    /// Whether the host may confirm a transaction now ([`Checker::confirm`]).
    pub fn confirm(&self) -> Result<(), LeaseError> {
        self.checker().confirm()
    }

    /// The check of the lease for another thread.
    pub(crate) fn checker(&self) -> Checker {
        Checker { held: self.held.clone(), folded: Arc::clone(&self.folded), lost: Arc::clone(&self.lost), off: Arc::clone(&self.off), check_clock: self.check_clock }
    }
}

/// Checks the lease of a host ([`Hosting::checker`]).
#[derive(Clone)]
pub(crate) struct Checker {
    held: Held,
    folded: Arc<AtomicU64>,
    lost: Arc<AtomicBool>,
    off: Arc<AtomicU64>,
    check_clock: bool,
}

impl Checker {
    /// Whether the host may confirm a transaction now: it renews when due and holds the lease,
    /// and its clock was not far off the share's at the last renewal ([`Options::check_clock`]).
    pub(crate) fn confirm(&self) -> Result<(), LeaseError> {
        let checked = self.held.renew_if_due(self.folded.load(Ordering::SeqCst)).and_then(|renewed| {
            if renewed && self.check_clock {
                self.off.store(self.held.off_clock().unwrap_or(0), Ordering::SeqCst);
            }
            self.held.may_save().map(drop)
        });
        if let Err(LeaseError::Lost { .. }) = checked {
            self.lost.store(true, Ordering::SeqCst);
        }
        checked?;
        match self.off.load(Ordering::SeqCst) {
            0 => Ok(()),
            seconds => Err(LeaseError::Io(tr_fmt!("The clock of this computer is {} seconds off the clock of the share: the changes of the guests wait until it is set right", seconds))),
        }
    }
}

impl Drop for Hosting {
    /// Ends the heartbeat and hands the folder over, unless another program took it.
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(beat) = self.beat.take() {
            _ = beat.join();
        }
        if !self.lost() {
            _ = self.held.release(self.folded.load(Ordering::SeqCst));
        }
    }
}

/// The name of this computer.
pub fn computer() -> String {
    computer_of(|name| std::env::var(name).ok(), &crate::fsys::Native)
}

/// The name of the computer: from the environment `env` (Windows; a shell), else from the
/// files of Linux (`HOSTNAME` is seldom handed to a program started from the desktop).
/// shortcut: macOS names none of them for a program of the desktop (empty: no guest takes it for its own computer)
fn computer_of(env: impl Fn(&str) -> Option<String>, fs: &dyn FileSystem) -> String {
    let named = ["COMPUTERNAME", "HOSTNAME"].into_iter().filter_map(env).map(|name| name.trim().to_string()).find(|name| !name.is_empty());
    let file = || HOSTNAME_FILES.iter().filter_map(|path| fs.read(Path::new(path)).ok()).map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string()).find(|name| !name.is_empty());
    named.or_else(file).unwrap_or_default()
}

/// Where Linux names the computer.
const HOSTNAME_FILES: &[&str] = &["/proc/sys/kernel/hostname", "/etc/hostname"];

/// Whether the session file of a host that names the computer `theirs` was written on this
/// computer, named `ours`: never when either name is unknown.
pub(crate) fn same_computer(theirs: &str, ours: &str) -> bool {
    !theirs.is_empty() && theirs.eq_ignore_ascii_case(ours)
}

/// Whether the folder `project_dir` lies on a network share: a path of a server (`\\server\share`,
/// also a mapped drive, which the canonical path names so), or a mount of a network file system.
/// shortcut: macOS mounts are not read (no mount table in a file); a front end can say so itself.
pub fn on_share(fs: &dyn FileSystem, project_dir: &Path) -> bool {
    let path = fs.canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    is_unc(&path) || fs.read(Path::new(MOUNTS)).is_ok_and(|table| remote_mount(&String::from_utf8_lossy(&table), &path))
}

/// The mount table of Linux.
const MOUNTS: &str = "/proc/self/mounts";
/// The file systems of a network.
const REMOTE: &[&str] = &["cifs", "smb3", "smbfs", "nfs", "nfs4", "afs", "9p", "ncpfs", "davfs", "fuse.sshfs", "ceph", "glusterfs"];

/// Whether `path` names a folder of a server (`\\server\share\…`, `\\?\UNC\server\share\…`).
fn is_unc(path: &Path) -> bool {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => rest.get(..4).is_some_and(|unc| unc.eq_ignore_ascii_case(r"UNC\")),
        None => text.starts_with(r"\\") && !text.starts_with(r"\\.\"),
    }
}

/// Whether `path` lies in a mount of a network file system of the mount table `table`
/// (device, mount point, type per line; spaces in a mount point as `\040`).
fn remote_mount(table: &str, path: &Path) -> bool {
    let unescape = |field: &str| field.replace(r"\040", " ").replace(r"\011", "\t").replace(r"\134", r"\");
    let mount = table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (_, at, kind) = (fields.next()?, fields.next()?, fields.next()?);
            let at = PathBuf::from(unescape(at));
            path.starts_with(&at).then(|| (at.components().count(), kind.to_string()))
        })
        .max_by_key(|(depth, _)| *depth);
    mount.is_some_and(|(_, kind)| REMOTE.contains(&kind.as_str()))
}

#[cfg(test)]
mod tests;
