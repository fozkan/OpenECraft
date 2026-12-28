//! The connection of a guest to the host of a project folder on a network share (ADR 0008),
//! and of a program to the host of a folder on its own computer ([`super::super::local`]):
//! authenticated both ways by the key of the host's session file and sealed, so that only who
//! can read that file joins and no other program poses as the host
//! (`docs/architecture/collaboration.md`, "Security of the connections").
//!
//! The connection is one of the Noise Protocol Framework (<https://noiseprotocol.org>, revision 34),
//! made by the library `snow`: [`PATTERN`], the guest as the initiator, the key of the session file
//! as the pre-shared key. The guest opens with [`MAGIC`] and the host answers with a random number;
//! both are the prologue of Noise, so that a handshake of another version or one recorded earlier
//! fails. Then come the three messages of the pattern:
//!
//! 1. `psk, e` of the guest: it proves that it knows the key. The host answers nobody who does not
//!    with anything keyed by it, but with random bytes ([`accept`]). The key itself is never sent.
//! 2. `e, ee, s, es` of the host: it proves the key too, and the key of its user on its computer
//!    ([`super::peer::Device`]).
//! 3. `s, se` of the guest: it proves the key of its own user.
//!
//! `ee` is an exchange with keys made for this connection alone, which both sides forget with it: who
//! reads the key of the session file later cannot decrypt what was recorded (forward secrecy), and who
//! holds it cannot read a connection it does not stand in. The names of user and computer follow as the
//! first message each way ([`Sealed::peer`]). Whoever reads the session file may connect and ask to
//! join, and the host's user approves the computer ([`super::peer::Approvals`]); who stands between a
//! guest and the host with the key of the session file shows other codes on both screens.
//!
//! A message is a Noise message of its length ([`HEAD`]), checked before anything of it is read
//! (memory follows the bytes that arrive), then its bytes in Noise messages of at most [`PART`]; the
//! library numbers them, so that one changed, left out, sent again or in another order fails. Nothing is
//! passed on before the last part came. The whole handshake has one deadline.
//!
//! No key is derived and nothing is encrypted here: only the library does. The one check added to it is
//! that a public key agrees on a secret at all ([`agrees`]), which Noise leaves to its user.

use snow::{HandshakeState, TransportState};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// What a guest sends first: the protocol and its version. The version is also in [`KEY_VERSION`].
pub const MAGIC: &[u8; 12] = b"OECSHARE/5\r\n";
/// The longest message (a transaction that sets whole fields), as on one computer.
pub(crate) const MAX_MESSAGE: usize = 512 << 20;
/// How long the whole handshake may take, on either side: a deadline, not a wait per read,
/// so that a peer that sends a byte now and then is cut off all the same. A few seconds: a guest
/// on the network needs two round trips, and a slow peer holds one of the few places of
/// the host's handshakes ([`super::super::local::MAX_HANDSHAKES`]) no longer than that.
pub(crate) const HANDSHAKE: Duration = Duration::from_secs(3);
/// How long the host waits for the next message of a guest that proved the key: a guest sends
/// one request per connection and waits for its answer. A deadline for the whole message, not a
/// wait per read, with a second more per [`RATE`] bytes of a long one.
pub const IDLE: Duration = Duration::from_secs(60);
/// The bytes per second the rest of a message must come at least, after its length.
const RATE: u64 = 1 << 20;
/// How often a read of the handshake looks whether the host cut the connection off.
const CUT_CHECK: Duration = Duration::from_millis(50);

/// The handshake and its algorithms, by the names of Noise.
const PATTERN: &str = "Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s";
/// The lengths of the three messages of [`PATTERN`] without a payload.
const FIRST: usize = KEY + TAG;
const SECOND: usize = KEY + KEY + TAG + TAG;
const THIRD: usize = KEY + TAG + TAG;
/// The bytes of a public key, and of the tag the library adds to what it encrypts.
const KEY: usize = 32;
const TAG: usize = 16;
/// The Noise message with the length of a message.
const HEAD: usize = 4 + TAG;
/// The most bytes of a message in one Noise message, whose limit is 65,535 with the tag.
const PART: usize = 65_535 - TAG;
/// How many parts are sealed before they are sent.
const PARTS_AT_ONCE: usize = 16;
const NAME: &str = "OpenECraft share 2026-12-13 name";
/// What the text of a key starts with: the version of [`MAGIC`] ([`Secret::to_text`]).
const KEY_VERSION: &str = "5:";
/// The version of the connections of this program, as [`another_version`] gives that of others.
pub(crate) const VERSION: &str = "5";
/// The longest message with the names of a side ([`Names`]).
const NAMES_MAX: usize = 4096;

/// The key of a session, written into its session file ([`Secret::to_text`]); overwritten when it goes.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret([u8; 32]);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// Overwrites `bytes` with zeros, also when nothing reads them again.
pub(crate) fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        // SAFETY: a valid and aligned byte of `bytes`; volatile, so that the write stays.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
}

impl Secret {
    /// A new key from the random numbers of the operating system; an error when it gives none.
    pub fn random() -> io::Result<Secret> {
        fresh().map(Secret)
    }

    /// The key written as [`Secret::to_text`]; none for another text.
    pub fn from_text(text: &str) -> Option<Secret> {
        unhex(text.trim().strip_prefix(KEY_VERSION)?).map(Secret)
    }

    /// The key as the session file holds it: the version of the connection, then the key
    /// (hexadecimal). Programs before [`MAGIC`] 5 wrote and read the digits alone: they find no key
    /// here and do not connect, and this program tells their key ([`another_version`]).
    pub fn to_text(&self) -> String {
        format!("{KEY_VERSION}{}", hex(&self.0))
    }

    /// A name of the key that tells nothing of it: what the requests a host of this program
    /// has not answered yet are counted by (`local::Awaited`).
    pub fn name(&self) -> String {
        hex(&blake3::derive_key(NAME, &self.0)[..8])
    }
}

/// The version of the connections of the program that wrote the key `text`, when it is another than
/// this one's ([`VERSION`]): the keys before 5 did not name theirs.
pub(crate) fn another_version(text: &str) -> Option<&str> {
    let (version, key) = text.trim().split_once(':').unwrap_or(("1-4", text.trim()));
    let named = version == "1-4" || !version.is_empty() && version.len() < 6 && version.bytes().all(|b| b.is_ascii_digit());
    (named && version != VERSION && unhex::<32>(key).is_some()).then_some(version)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The `N` bytes written as [`hex`]; none for another text.
pub(crate) fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    if text.len() != 2 * N || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}

/// 32 random bytes of the operating system; an error when it gives none.
pub(crate) fn fresh() -> io::Result<[u8; 32]> {
    random_from(getrandom::fill)
}

/// 32 bytes of `fill` (the random numbers of the operating system): an error when it fails,
/// never bytes of another source.
fn random_from(fill: impl FnOnce(&mut [u8]) -> Result<(), getrandom::Error>) -> io::Result<[u8; 32]> {
    let mut bytes = [0u8; 32];
    fill(&mut bytes).map_err(|e| io::Error::other(format!("the operating system gives no random numbers: {e}")))?;
    Ok(bytes)
}

/// What the library reports, which is no fault of the other side.
fn failed(e: snow::Error) -> io::Error {
    io::Error::other(format!("Noise: {e}"))
}

/// The handshake of one side: with the key of the session file, the key of this side's user and the
/// random `number` of the host.
fn handshake(guest: bool, secret: &Secret, device: &super::peer::Device, number: &[u8; 32]) -> io::Result<HandshakeState> {
    let prologue = [&MAGIC[..], number].concat();
    let mut own = device.exchange_key();
    let made = PATTERN.parse().and_then(|pattern| {
        let builder = snow::Builder::new(pattern).prologue(&prologue)?.psk(0, &secret.0)?.local_private_key(&own)?;
        if guest { builder.build_initiator() } else { builder.build_responder() }
    });
    wipe(&mut own);
    made.map_err(failed)
}

/// Writes the next message of the handshake, `N` bytes long.
fn say<const N: usize>(noise: &mut HandshakeState) -> io::Result<[u8; N]> {
    let mut message = [0; N];
    match noise.write_message(&[], &mut message).map_err(failed)? {
        n if n == N => Ok(message),
        n => Err(io::Error::other(format!("Noise: a message of {n} bytes"))),
    }
}

/// Takes the next message of the handshake: refused when the other side does not hold the key.
fn hear(noise: &mut HandshakeState, message: &[u8]) -> io::Result<()> {
    noise.read_message(message, &mut []).map(|_| ()).map_err(|_| refused())
}

/// Whether the public key `key` agrees on a secret with anybody's key: the few points of small order
/// agree on zeros with all, so that nobody has to know a private key for them. The library takes them.
fn agrees(key: &[u8; KEY]) -> bool {
    // Any private key tells: X25519 makes each a multiple of the small orders.
    x25519_dalek::x25519([1; 32], *key) != [0; 32]
}

/// Whether the key made for the connection that `message` starts with is one that agrees.
fn fresh_key_agrees(message: &[u8]) -> bool {
    message.first_chunk().is_some_and(agrees)
}

/// The names a side shows, sent sealed after the handshake.
#[derive(serde::Serialize, serde::Deserialize)]
struct Names {
    user: String,
    computer: String,
}

/// An authenticated and sealed connection between a guest and the host of a share.
pub struct Sealed {
    stream: TcpStream,
    /// The keys of both directions and the numbers of their next messages.
    noise: TransportState,
    /// Who is at the other end, as its device key proved.
    peer: super::peer::Peer,
}

fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "the other side does not know the key of the session file")
}

/// The time left until `limit` from now, by the monotonic clock of std: a socket is no file and
/// has no file system's clock, and the browser, which has no clock of std, has no sockets either.
fn deadline(limit: Duration) -> impl Fn() -> Duration {
    let until = std::time::Instant::now() + limit;
    move || until.saturating_duration_since(std::time::Instant::now())
}

/// Reads all of `buf` from `stream` by the deadline whose time `left` gives: an error when it has not come by then,
/// however it trickles in, or once `cut` is set (on the host; looked at every [`CUT_CHECK`]: a read that
/// waits is not woken by a shutdown of the connection on every system).
fn read_by(stream: &mut TcpStream, buf: &mut [u8], left: &dyn Fn() -> Duration, cut: Option<&AtomicBool>) -> io::Result<()> {
    let mut filled = 0;
    while filled < buf.len() {
        if cut.is_some_and(|cut| cut.load(Ordering::SeqCst)) {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "the handshake was cut off"));
        }
        let left = left();
        if left.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the other side took too long"));
        }
        open_or_closed(stream.set_read_timeout(Some(if cut.is_some() { left.min(CUT_CHECK) } else { left })))?;
        match stream.read(&mut buf[filled..]) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(n) => filled += n,
            Err(e) if matches!(e.kind(), io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// What setting an option of a connection gave. macOS refuses every option (`EINVAL`) once the other side closed the
/// connection. That is no error of its own: what the other side sent before can still be read, and the next read or
/// write tells that it closed.
fn open_or_closed(set: io::Result<()>) -> io::Result<()> {
    match set {
        Err(e) if e.kind() == io::ErrorKind::InvalidInput && e.raw_os_error().is_some() => Ok(()),
        set => set,
    }
}

/// Sends every message of the connection at once. Otherwise the system keeps a small one back until the
/// other side acknowledged the one before, which waits for more to come (some 40 ms on Linux, 200 on
/// Windows): two messages of one side after each other would hold up every handshake, and with it a
/// place of the host's ([`super::super::local::HANDSHAKES_PER_ADDRESS`]). Whole messages are written, so nothing is lost by it.
fn at_once(stream: &TcpStream) -> io::Result<()> {
    open_or_closed(stream.set_nodelay(true))
}

/// The guest's side of the handshake on `stream`: [`io::ErrorKind::PermissionDenied`] when the
/// host does not prove that it knows `secret` (another program, an old session file) or
/// refuses the guest's proof (it answers that with bytes that are no proof); a connection the
/// host closed or cut off before (a host that makes room for other handshakes, one that goes)
/// is another error, worth a new try.
pub fn connect(stream: TcpStream, secret: &Secret, device: &super::peer::Device) -> io::Result<Sealed> {
    connect_within(stream, secret, device, HANDSHAKE)
}

fn connect_within(mut stream: TcpStream, secret: &Secret, device: &super::peer::Device, limit: Duration) -> io::Result<Sealed> {
    let left = deadline(limit);
    at_once(&stream)?;
    open_or_closed(stream.set_write_timeout(Some(limit)))?;
    stream.write_all(MAGIC)?;
    stream.flush()?;
    let mut number = [0u8; 32];
    read_by(&mut stream, &mut number, &left, None)?;
    let mut noise = handshake(true, secret, device, &number)?;
    stream.write_all(&say::<FIRST>(&mut noise)?)?;
    stream.flush()?;
    let mut second = [0u8; SECOND];
    read_by(&mut stream, &mut second, &left, None)?;
    hear(&mut noise, &second)?;
    if !fresh_key_agrees(&second) {
        return Err(refused());
    }
    stream.write_all(&say::<THIRD>(&mut noise)?)?;
    let mut sealed = Sealed::of(stream, noise)?;
    sealed.show(device)?;
    sealed.learn(&left)?;
    sealed.settled()
}

/// The host's side of the handshake on `stream`: an error, nothing keyed by `secret` sent and
/// nothing passed on, when the guest does not prove that it knows `secret` within [`HANDSHAKE`].
pub fn accept(stream: TcpStream, secret: &Secret, device: &super::peer::Device) -> io::Result<Sealed> {
    accept_within(stream, secret, device, HANDSHAKE, &AtomicBool::new(false))
}

/// [`accept`] that ends as soon as `cut` is set (the host made room for another handshake).
pub(crate) fn accept_unless(stream: TcpStream, secret: &Secret, device: &super::peer::Device, cut: &AtomicBool) -> io::Result<Sealed> {
    accept_within(stream, secret, device, HANDSHAKE, cut)
}

fn accept_within(mut stream: TcpStream, secret: &Secret, device: &super::peer::Device, limit: Duration, cut: &AtomicBool) -> io::Result<Sealed> {
    let left = deadline(limit);
    at_once(&stream)?;
    open_or_closed(stream.set_write_timeout(Some(limit)))?;
    let mut hello = [0u8; 12];
    read_by(&mut stream, &mut hello, &left, Some(cut))?;
    if &hello != MAGIC {
        return Err(refused());
    }
    let number = fresh()?;
    stream.write_all(&number)?;
    stream.flush()?;
    let mut noise = handshake(false, secret, device, &number)?;
    let mut first = [0u8; FIRST];
    read_by(&mut stream, &mut first, &left, Some(cut))?;
    if let Err(e) = hear(&mut noise, &first).and_then(|()| if fresh_key_agrees(&first) { Ok(()) } else { Err(refused()) }) {
        // Random bytes where the answer would be: the guest learns that it was refused (not cut
        // off, which it would try again), and nothing keyed by the key.
        let mut bytes = [0u8; SECOND];
        _ = getrandom::fill(&mut bytes).map_err(io::Error::other).and_then(|()| stream.write_all(&bytes));
        return Err(e);
    }
    stream.write_all(&say::<SECOND>(&mut noise)?)?;
    stream.flush()?;
    let mut third = [0u8; THIRD];
    read_by(&mut stream, &mut third, &left, Some(cut))?;
    hear(&mut noise, &third)?;
    let mut sealed = Sealed::of(stream, noise)?;
    sealed.learn(&left)?;
    sealed.show(device)?;
    sealed.settled()
}

impl Sealed {
    /// The connection after the handshake `noise`, whose other end proved its device key; one that
    /// agrees with everybody ([`agrees`]) or is not the one encoding of its number is refused.
    fn of(stream: TcpStream, noise: HandshakeState) -> io::Result<Sealed> {
        let key: [u8; KEY] = noise.get_remote_static().and_then(|key| key.try_into().ok()).ok_or_else(refused)?;
        if !agrees(&key) || !super::peer::is_plain(&key) {
            return Err(refused());
        }
        let noise = noise.into_transport_mode().map_err(failed)?;
        Ok(Sealed { stream, noise, peer: super::peer::Peer { key: hex(&key), user: String::new(), computer: String::new() } })
    }

    /// The connection with the waits of messages in place of the deadline of the handshake.
    fn settled(self) -> io::Result<Sealed> {
        self.wait_at_most(IDLE)?;
        open_or_closed(self.stream.set_write_timeout(Some(IDLE)))?;
        Ok(self)
    }

    /// Gives a read of the connection `wait` at most.
    pub(crate) fn wait_at_most(&self, wait: Duration) -> io::Result<()> {
        open_or_closed(self.stream.set_read_timeout(Some(wait)))
    }

    /// The connection the messages go over (timeouts).
    pub fn stream(&self) -> &TcpStream {
        &self.stream
    }

    /// Who is at the other end: the device key it proved over this connection and its names.
    pub fn peer(&self) -> &super::peer::Peer {
        &self.peer
    }

    /// Sends the names of `device`.
    fn show(&mut self, device: &super::peer::Device) -> io::Result<()> {
        let names = Names { user: device.user.clone(), computer: device.computer.clone() };
        self.send(&serde_json::to_vec(&names).map_err(io::Error::other)?)
    }

    /// Takes the names of the other side, by the deadline of the handshake.
    fn learn(&mut self, left: &dyn Fn() -> Duration) -> io::Result<()> {
        let bytes = self.receive_by(NAMES_MAX, left(), |_| left())?.ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
        let names: Names = serde_json::from_slice(&bytes).map_err(|_| refused())?;
        self.peer.user = super::peer::clean_name(&names.user);
        self.peer.computer = super::peer::clean_name(&names.computer);
        Ok(())
    }

    /// Seals and sends `message`.
    pub fn send(&mut self, message: &[u8]) -> io::Result<()> {
        let len = u32::try_from(message.len()).ok().filter(|&n| n as usize <= MAX_MESSAGE).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "message too long"))?;
        let mut sealed = vec![0; HEAD + message.len().min(PARTS_AT_ONCE * PART) + PARTS_AT_ONCE * TAG];
        let mut filled = self.noise.write_message(&len.to_be_bytes(), &mut sealed).map_err(failed)?;
        for part in message.chunks(PART) {
            if sealed.len() - filled < part.len() + TAG {
                self.stream.write_all(&sealed[..filled])?;
                filled = 0;
            }
            filled += self.noise.write_message(part, &mut sealed[filled..]).map_err(failed)?;
        }
        self.stream.write_all(&sealed[..filled])?;
        self.stream.flush()
    }

    /// The next message, its length come within the read timeout of the connection.
    pub fn receive(&mut self) -> io::Result<Option<Vec<u8>>> {
        let wait = self.stream.read_timeout()?.unwrap_or(IDLE);
        self.receive_within(MAX_MESSAGE, wait)
    }

    /// The next message of at most `max` bytes, its length come within `wait`; none when the
    /// other side closed between two. An error for a message that does not hold (changed on
    /// the way, replayed, of another connection) or that is longer; a length that does not
    /// hold is refused before the message is read. The rest of the message has one deadline:
    /// [`IDLE`], and a second per [`RATE`] bytes, however it trickles in.
    pub(crate) fn receive_within(&mut self, max: usize, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        self.receive_by(max, wait, |len| IDLE + Duration::from_secs(len as u64 / RATE))
    }

    /// [`Sealed::receive_within`] where the rest of a message of `len` bytes has `rest(len)`.
    fn receive_by(&mut self, max: usize, wait: Duration, rest: impl Fn(usize) -> Duration) -> io::Result<Option<Vec<u8>>> {
        let mut head = [0u8; HEAD];
        let left = deadline(wait);
        match read_by(&mut self.stream, &mut head[..1], &left, None) {
            Ok(()) => {}
            // Closed between two messages; within one it is cut off.
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }
        read_by(&mut self.stream, &mut head[1..], &left, None)?;
        let changed = |_| io::Error::new(io::ErrorKind::InvalidData, "a message of the connection was changed");
        let mut len = [0u8; 4];
        self.noise.read_message(&head, &mut len).map_err(changed)?;
        let len = u32::from_be_bytes(len) as usize;
        if len > max {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "message too long"));
        }
        let left = deadline(rest(len));
        // Grown as the bytes come, not made room for at once.
        let (mut message, mut part) = (Vec::new(), vec![0; len.min(PART) + TAG]);
        while message.len() < len {
            let from = message.len();
            let sealed = &mut part[..(len - from).min(PART) + TAG];
            read_by(&mut self.stream, sealed, &left, None)?;
            message.resize(from + sealed.len() - TAG, 0);
            self.noise.read_message(sealed, &mut message[from..]).map_err(changed)?;
        }
        Ok(Some(message))
    }
}

#[cfg(test)]
mod tests;
