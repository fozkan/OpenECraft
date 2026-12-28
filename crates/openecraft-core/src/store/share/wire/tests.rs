use super::*;
use super::super::peer::{device, Device, Peer};
use std::net::{Ipv4Addr, TcpListener};

/// A host on loopback that accepts one guest with `secret` and echoes its messages back.
fn echo(secret: Secret) -> (u16, std::thread::JoinHandle<io::Result<usize>>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let thread = std::thread::spawn(move || {
        let (stream, _) = listener.accept()?;
        let mut wire = accept(stream, &secret, &device().unwrap())?;
        let mut n = 0;
        while let Some(message) = wire.receive()? {
            wire.send(&message)?;
            n += 1;
        }
        Ok(n)
    });
    (port, thread)
}

/// The two ends of a connection made with `secret` between the devices `guest` and `host`.
fn pair(secret: &Secret, guest: &Device, host: Device) -> (Sealed, Sealed) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = listener.local_addr().unwrap();
    let key = secret.clone();
    let accepting = std::thread::spawn(move || accept(listener.accept().unwrap().0, &key, &host).unwrap());
    let guest = connect(TcpStream::connect(at).unwrap(), secret, guest).unwrap();
    (guest, accepting.join().unwrap())
}

fn ends() -> (Sealed, Sealed) {
    pair(&Secret::random().unwrap(), &Device::generate("bob", "PC-2").unwrap(), Device::generate("ann", "PC-1").unwrap())
}

/// What `sealed` would send for `message`, which stays unsent.
fn sealed_bytes(sealed: &mut Sealed, message: &[u8]) -> Vec<u8> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let aside = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let mut taken = listener.accept().unwrap().0;
    let real = std::mem::replace(&mut sealed.stream, aside);
    let reading = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        taken.read_to_end(&mut bytes).unwrap();
        bytes
    });
    sealed.send(message).unwrap();
    drop(std::mem::replace(&mut sealed.stream, real));
    reading.join().unwrap()
}

#[test]
fn a_guest_with_the_key_talks_to_the_host_and_the_key_never_crosses_the_network() {
    let secret = Secret::random().unwrap();
    assert_eq!(Secret::from_text(&secret.to_text()), Some(secret.clone()));
    assert_ne!(Secret::random().unwrap(), secret, "a new key every time");
    let (port, host) = echo(secret.clone());
    let mut wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    for message in [&b"{\"fold\":null}"[..], &[], &vec![7u8; PART], &vec![7u8; PART + 1], &vec![7u8; PARTS_AT_ONCE * PART + 100_000]] {
        wire.send(message).unwrap();
        assert_eq!(wire.receive().unwrap().as_deref(), Some(message));
    }
    drop(wire);
    assert_eq!(host.join().unwrap().unwrap(), 5);
}

#[test]
fn what_a_guest_sends_holds_neither_the_key_nor_the_message_in_plain() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (host_secret, recorded) = (secret.clone(), std::sync::Arc::new(std::sync::Mutex::new(Vec::new())));
    let record = std::sync::Arc::clone(&recorded);
    // A host that records the bytes it reads after the handshake.
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut copy = stream.try_clone().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        wire.send(b"ready").unwrap();
        let mut bytes = Vec::new();
        _ = copy.read_to_end(&mut bytes);
        record.lock().unwrap().extend(bytes);
    });
    let mut wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    assert_eq!(wire.receive().unwrap().as_deref(), Some(&b"ready"[..]));
    wire.send(b"rename_page Main circuit").unwrap();
    drop(wire);
    host.join().unwrap();
    let bytes = recorded.lock().unwrap().clone();
    assert!(!bytes.is_empty());
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(!has(b"Main circuit") && !has(&secret.0) && !has(hex(&secret.0).as_bytes()));
}

#[test]
fn a_guest_without_the_key_is_refused_and_a_host_without_it_is_not_believed() {
    let (port, host) = echo(Secret::random().unwrap());
    let wrong = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &Secret::random().unwrap(), &device().unwrap());
    assert_eq!(wrong.err().map(|e| e.kind()), Some(io::ErrorKind::PermissionDenied), "the host's proof does not hold for this key");
    assert!(host.join().unwrap().is_err(), "the host passes nothing on");
    // A guest that skips the proof (an old program speaking the protocol of one computer).
    let (port, host) = echo(Secret::random().unwrap());
    let mut plain = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    plain.write_all(b"{\"v\":1,\"key\":\"0123456789abcdef\",\"request\":\"fold\"}\n").unwrap();
    assert!(host.join().unwrap().is_err());
}

#[test]
fn a_message_changed_replayed_reordered_or_cut_off_is_refused() {
    let refused = |bytes: &dyn Fn(&mut Sealed) -> Vec<u8>, taken: usize, why: io::ErrorKind| {
        let (mut guest, mut host) = ends();
        let bytes = bytes(&mut guest);
        guest.stream.write_all(&bytes).unwrap();
        drop(guest);
        for _ in 0..taken {
            assert_eq!(host.receive().unwrap().as_deref(), Some(&b"apply"[..]));
        }
        assert_eq!(host.receive().map_err(|e| e.kind()), Err(why));
    };
    // Every byte counts: of the length, its tag, the message and its tag.
    let whole = HEAD + 5 + TAG;
    for at in 0..whole {
        refused(&|guest| {
            let mut bytes = sealed_bytes(guest, b"apply");
            assert_eq!(bytes.len(), whole);
            bytes[at] ^= 1;
            bytes
        }, 0, io::ErrorKind::InvalidData);
    }
    refused(&|guest| sealed_bytes(guest, b"apply").repeat(2), 1, io::ErrorKind::InvalidData);
    refused(&|guest| {
        let first = sealed_bytes(guest, b"first");
        [sealed_bytes(guest, b"apply"), first].concat()
    }, 0, io::ErrorKind::InvalidData);
    refused(&|guest| {
        _ = sealed_bytes(guest, b"left out");
        sealed_bytes(guest, b"apply")
    }, 0, io::ErrorKind::InvalidData);
    for len in 1..whole {
        refused(&|guest| sealed_bytes(guest, b"apply")[..len].to_vec(), 0, io::ErrorKind::UnexpectedEof);
    }
    // The parts of a long message in another order, and without the last one.
    let long = vec![3u8; 2 * PART + 9];
    refused(&|guest| {
        let bytes = sealed_bytes(guest, &long);
        let (head, parts) = bytes.split_at(HEAD);
        let (one, rest) = parts.split_at(PART + TAG);
        let (two, last) = rest.split_at(PART + TAG);
        [head, two, one, last].concat()
    }, 0, io::ErrorKind::InvalidData);
    refused(&|guest| {
        let bytes = sealed_bytes(guest, &long);
        bytes[..bytes.len() - 9 - TAG].to_vec()
    }, 0, io::ErrorKind::UnexpectedEof);
    // What the host sent, sent back to it: each direction has its own key.
    let (mut guest, mut host) = ends();
    let own = sealed_bytes(&mut host, b"apply");
    guest.stream.write_all(&own).unwrap();
    assert_eq!(host.receive().map_err(|e| e.kind()), Err(io::ErrorKind::InvalidData));
    // A message of another connection of the same key and devices.
    let secret = Secret::random().unwrap();
    let bob = Device::generate("bob", "PC-2").unwrap();
    let (mut before, _host) = pair(&secret, &bob, Device::generate("ann", "PC-1").unwrap());
    let (mut guest, mut host) = pair(&secret, &bob, Device::generate("ann", "PC-1").unwrap());
    guest.stream.write_all(&sealed_bytes(&mut before, b"apply")).unwrap();
    assert_eq!(host.receive().map_err(|e| e.kind()), Err(io::ErrorKind::InvalidData));
}

/// What a peer that never proves the key reads from the host: nothing it can check a key against.
#[test]
fn a_peer_that_does_not_prove_the_key_gets_no_proof_of_the_host() {
    let secret = Secret::random().unwrap();
    let ask = |first: &dyn Fn(&[u8; 32]) -> Vec<u8>| {
        let (port, host) = echo(secret.clone());
        let mut peer = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        peer.write_all(MAGIC).unwrap();
        let mut number = [0; 32];
        peer.read_exact(&mut number).unwrap();
        peer.write_all(&first(&number)).unwrap();
        let mut answer = Vec::new();
        _ = peer.read_to_end(&mut answer);
        (number, answer, host.join().unwrap().map_err(|e| e.kind()))
    };
    let refused = Err(io::ErrorKind::PermissionDenied);
    let bob = Device::generate("bob", "PC-2").unwrap();
    let (number, answer, host) = ask(&|_| vec![9; FIRST]);
    assert_eq!((answer.len(), host), (SECOND, refused), "bytes in place of its message");
    let (other_number, other_answer, _) = ask(&|_| vec![9; FIRST]);
    assert_ne!(answer, other_answer, "random ones");
    assert_ne!(number, other_number, "each connection has a number of its own");
    // A first message recorded on another connection proves nothing: the host gave another number then.
    // Even the guest that made it cannot read the answer: nothing in it is keyed.
    let mut recorder = handshake(true, &secret, &bob, &[7; 32]).unwrap();
    let recorded = say::<FIRST>(&mut recorder).unwrap();
    let (_, answer, host) = ask(&|_| recorded.to_vec());
    assert_eq!((answer.len(), host), (SECOND, refused), "refused, not cut off later");
    assert!(hear(&mut recorder, &answer).is_err());
    // The answer to a message that holds is no other to look at, but the guest can read it.
    let noise = std::cell::RefCell::new(None);
    let (_, answer, host) = ask(&|number| {
        let mut own = handshake(true, &secret, &bob, number).unwrap();
        let first = say::<FIRST>(&mut own).unwrap();
        *noise.borrow_mut() = Some(own);
        first.to_vec()
    });
    assert_eq!(answer.len(), SECOND);
    assert_ne!(host, refused, "it waits for the last message");
    hear(noise.borrow_mut().as_mut().unwrap(), &answer).unwrap();
}

/// A handshake where one byte is changed on the way, whichever it is, connects nobody.
#[test]
fn a_changed_handshake_is_refused() {
    let secret = Secret::random().unwrap();
    let (ann, bob) = (Device::generate("ann", "PC-1").unwrap(), Device::generate("bob", "PC-2").unwrap());
    let lengths = [32, FIRST, SECOND, THIRD];
    for (step, at) in lengths.iter().enumerate().flat_map(|(step, len)| (0..*len).map(move |at| (step, at))) {
        let through = |now: usize, mut message: Vec<u8>| {
            if now == step {
                message[at] ^= 0x10;
            }
            message
        };
        let number = fresh().unwrap();
        let heard: [u8; 32] = through(0, number.to_vec()).try_into().unwrap();
        let (mut guest, mut host) = (handshake(true, &secret, &bob, &heard).unwrap(), handshake(false, &secret, &ann, &number).unwrap());
        let done = hear(&mut host, &through(1, say::<FIRST>(&mut guest).unwrap().to_vec()))
            .and_then(|()| hear(&mut guest, &through(2, say::<SECOND>(&mut host).unwrap().to_vec())))
            .and_then(|()| hear(&mut host, &through(3, say::<THIRD>(&mut guest).unwrap().to_vec())));
        assert_eq!(done.map_err(|e| e.kind()), Err(io::ErrorKind::PermissionDenied), "byte {at} of step {step}");
    }
}

/// A length changed on the way is refused before the host makes room for it or waits for it.
#[test]
fn a_changed_length_is_refused_before_the_message_is_read() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host_secret = secret.clone();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        wire.stream().set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        wire.receive()
    });
    let wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    // The frame of a message of 512 MiB, of which nothing follows: the connection stays open.
    let mut raw = wire.stream().try_clone().unwrap();
    raw.write_all(&[0x1f, 0xff, 0xff, 0xff]).unwrap();
    raw.write_all(&[0u8; 16]).unwrap();
    let start = std::time::Instant::now();
    let kind = host.join().unwrap().err().map(|e| e.kind());
    assert_eq!(kind, Some(io::ErrorKind::InvalidData));
    assert!(start.elapsed() < Duration::from_secs(2));
    drop(wire);
}

#[test]
fn the_key_and_the_numbers_of_the_handshake_are_the_operating_systems_or_none() {
    assert_eq!(random_from(|bytes| {
        bytes.fill(7);
        Ok(())
    })
    .unwrap(), [7u8; 32], "the bytes of the operating system, nothing mixed in");
    // When it has none, there is no key: nothing is hosted, nobody connects.
    assert!(random_from(|_| Err(getrandom::Error::UNSUPPORTED)).is_err());
    assert_ne!(fresh().unwrap(), fresh().unwrap());
    assert_ne!(Secret::random().unwrap().name(), Secret::random().unwrap().name());
    let secret = Secret::random().unwrap();
    assert!(!secret.to_text().contains(&secret.name()), "the name tells nothing of the key");
}

#[test]
fn a_peer_that_trickles_the_handshake_is_cut_off_at_its_deadline() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let start = std::time::Instant::now();
        let accepted = accept_within(stream, &Secret::random().unwrap(), &device().unwrap(), Duration::from_millis(400), &AtomicBool::new(false));
        (accepted.err().map(|e| e.kind()), start.elapsed())
    });
    let mut peer = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    // A byte of the hello every 100 ms: each read is quick, the whole would take 1.2 s.
    for byte in MAGIC {
        if peer.write_all(&[*byte]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let (kind, took) = host.join().unwrap();
    assert_eq!(kind, Some(io::ErrorKind::TimedOut));
    assert!(took < Duration::from_millis(900), "{took:?}");
}

#[test]
fn a_guest_of_another_version_is_refused_and_keys_tell_theirs() {
    for magic in [b"OECSHARE/1\r\n", b"OECSHARE/4\r\n", b"OECSHARE/6\r\n"] {
        let (port, host) = echo(Secret::random().unwrap());
        let mut old = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        old.write_all(magic).unwrap();
        let mut answer = Vec::new();
        _ = old.read_to_end(&mut answer);
        assert!(answer.is_empty(), "not even the number of the host");
        assert_eq!(host.join().unwrap().err().map(|e| e.kind()), Some(io::ErrorKind::PermissionDenied));
    }
    assert_eq!(&MAGIC[9..10], &KEY_VERSION.as_bytes()[..1], "the keys name the version of the protocol");
    let text = Secret::random().unwrap().to_text();
    let digits = text.strip_prefix(KEY_VERSION).unwrap();
    assert_eq!((KEY_VERSION.strip_suffix(':'), another_version(&text)), (Some(VERSION), None));
    // The key as the programs before wrote it, which read theirs as 64 digits and nothing else.
    assert!(another_version(digits) == Some("1-4") && Secret::from_text(digits).is_none());
    assert_ne!(text.len(), 64);
    let next = format!("6:{digits}");
    assert!(another_version(&next) == Some("6") && Secret::from_text(&next).is_none());
    for none in ["", "5:", "x", "a:b", ":", &format!("x:{digits}")] {
        assert!(another_version(none).is_none() && Secret::from_text(none).is_none(), "{none}");
    }
}

#[test]
fn a_host_that_cuts_the_handshake_off_is_no_refusal() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    // A host that makes room for other handshakes: it closes this one after its number.
    let host = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut hello = [0u8; 12];
        stream.read_exact(&mut hello).unwrap();
        stream.write_all(&[5u8; 32]).unwrap();
        _ = stream.shutdown(std::net::Shutdown::Both);
    });
    let cut = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &Secret::random().unwrap(), &device().unwrap());
    host.join().unwrap();
    let kind = cut.err().map(|e| e.kind());
    assert!(kind.is_some() && kind != Some(io::ErrorKind::PermissionDenied), "{kind:?}: the guest tries again");
}

#[test]
fn a_message_longer_than_the_host_takes_is_refused_and_one_that_trickles_is_cut_off_at_its_deadline() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host_secret = secret.clone();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        let short = wire.receive_within(16, Duration::from_secs(3)).map_err(|e| e.kind());
        let (stream, _) = listener.accept().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        let start = std::time::Instant::now();
        let slow = wire.receive_by(MAX_MESSAGE, Duration::from_secs(3), |_| Duration::from_millis(300)).map_err(|e| e.kind());
        (short, slow, start.elapsed())
    });
    let mut long = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    long.send(&[1u8; 17]).unwrap();
    // A message whose bytes come one at a time, each within a wait per read of old.
    let mut trickle = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    let sealed = sealed_bytes(&mut trickle, &[0; 64])[..HEAD].to_vec();
    let mut raw = trickle.stream().try_clone().unwrap();
    raw.write_all(&sealed).unwrap();
    for _ in 0..10 {
        if raw.write_all(&[0u8]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let (short, slow, took) = host.join().unwrap();
    assert_eq!(short.err(), Some(io::ErrorKind::InvalidData), "longer than it takes: refused before it is read");
    assert_eq!(slow.err(), Some(io::ErrorKind::TimedOut));
    assert!(took < Duration::from_millis(900), "cut off at the deadline of the message: {took:?}");
    drop((long, trickle));
}

/// The key of the session only: the keys of the connection are the library's, and no test of the workspace
/// looks for them. `vendor/snow/tests/zeroize.rs` does, run by hand when that folder changes
/// (`docs/agents/packaging.md`).
#[test]
fn the_key_of_a_session_is_overwritten_when_it_goes() {
    let mut bytes = [9u8; 40];
    wipe(&mut bytes);
    assert_eq!(bytes, [0u8; 40]);
    let mut secret = std::mem::ManuallyDrop::new(Secret::random().unwrap());
    assert_ne!(secret.0, [0u8; 32]);
    // SAFETY: dropped once here; only its bytes, which stay in place, are read after.
    unsafe { std::mem::ManuallyDrop::drop(&mut secret) };
    assert_eq!(secret.0, [0u8; 32]);
}

#[test]
fn each_side_learns_the_device_key_the_other_proved_and_a_connection_is_keyed_by_its_own_exchange() {
    let secret = Secret::random().unwrap();
    let (ann, bob) = (Device::generate("ann", "PC-1").unwrap(), Device::generate("bob", "PC-2").unwrap());
    let (ann_peer, bob_peer) = (ann.peer(), bob.peer());
    let (guest, host) = pair(&secret, &bob, ann);
    assert_eq!(*guest.peer(), ann_peer, "the guest knows the host");
    assert_eq!(*host.peer(), bob_peer, "and the host the guest");
    // Of the same key, devices and number of the host, each handshake has keys of its own.
    let start = || say::<FIRST>(&mut handshake(true, &secret, &bob, &[7; 32]).unwrap()).unwrap();
    assert_ne!(start()[..KEY], start()[..KEY]);
}

/// Somebody who holds the key of the session and stands between the two is seen as itself by both: it
/// has no other device key to prove, so the codes on the two screens are made of other keys.
#[test]
fn a_program_between_two_ends_shows_its_own_key_to_both() {
    let secret = Secret::random().unwrap();
    let (ann, bob) = (Device::generate("ann", "PC-1").unwrap(), Device::generate("bob", "PC-2").unwrap());
    let seed = fresh().unwrap();
    let eve = |user: &str, computer: &str| Device::of(Ok(seed), user, computer).unwrap();
    let (ann_key, bob_key, eve_key) = (ann.public(), bob.public(), eve("", "").public());
    let (guest, _between) = pair(&secret, &bob, eve("ann", "PC-1"));
    let (_between, host) = pair(&secret, &eve("bob", "PC-2"), ann);
    assert_eq!((&guest.peer().key, &host.peer().key), (&eve_key, &eve_key));
    let code = |host: &str, guest: &str| super::super::peer::join_code(&super::super::peer::Joining { host, guest, admission: None }, &[1; 32], &[2; 32]);
    assert_ne!(code(&guest.peer().key, &bob_key), code(&ann_key, &host.peer().key), "even with the same numbers");
}

#[test]
fn a_device_key_that_agrees_with_everybody_or_has_a_second_form_is_refused() {
    // The points of small order, which agree on zeros with every key: 0, 1, the two of order 8, -1.
    let of = |text: &str| unhex::<32>(text).unwrap();
    let mut one = [0; 32];
    one[0] = 1;
    let mut minus_one = [0xff; 32];
    (minus_one[0], minus_one[31]) = (0xec, 0x7f);
    for key in [[0; 32], one, of("e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800"), of("5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157"), minus_one] {
        assert!(!agrees(&key), "{}", hex(&key));
        assert!(!fresh_key_agrees(&[&key[..], &[0; TAG]].concat()));
    }
    assert!(!fresh_key_agrees(&[1; 31]), "no key");
    // A key has one text: the same number with the unused bit, or with 2^255 - 19 added, is refused.
    use super::super::peer::is_plain;
    let bob = unhex::<32>(&Device::generate("bob", "PC-2").unwrap().public()).unwrap();
    assert!(agrees(&bob) && is_plain(&bob));
    let mut marked = bob;
    marked[31] |= 0x80;
    let mut above = [0xff; 32];
    (above[0], above[31]) = (0xed + 9, 0x7f);
    assert!(agrees(&marked) && !is_plain(&marked) && agrees(&above) && !is_plain(&above));
    assert!(is_plain(&minus_one), "the largest number is a plain one");
}

/// The guest refuses a host whose key for the connection or of its device agrees with everybody, or is in a
/// second encoding, and the host such a guest. `snow` alone takes them all.
#[test]
fn a_key_that_agrees_with_everybody_or_has_a_second_encoding_connects_nobody() {
    let secret = Secret::random().unwrap();
    /// Which public key a peer changes.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Bad {
        /// The key made for the connection is 0: its agreements are all zeros.
        Fresh,
        /// The key of its device is.
        Device,
        /// The key of its device has the unused bit set: it agrees like the plain one.
        Marked,
    }
    /// The X25519 of the library with the public key of one kind changed.
    struct Changed { real: Box<dyn snow::types::Dh>, bad: Bad, shown: Option<[u8; 32]> }
    impl Changed {
        /// Shows 0 for the key just made.
        fn zero(&mut self) {
            self.shown = Some([0; 32]);
        }
    }
    impl snow::types::Dh for Changed {
        fn name(&self) -> &'static str { self.real.name() }
        fn pub_len(&self) -> usize { self.real.pub_len() }
        fn priv_len(&self) -> usize { self.real.priv_len() }
        fn set(&mut self, key: &[u8]) {
            self.real.set(key);
            match self.bad {
                Bad::Device => self.zero(),
                Bad::Marked => {
                    let mut marked: [u8; 32] = self.real.pubkey().try_into().unwrap();
                    marked[31] |= 0x80;
                    self.shown = Some(marked);
                }
                Bad::Fresh => {}
            }
        }
        fn generate(&mut self, random: &mut dyn snow::types::Random) -> Result<(), snow::Error> {
            self.real.generate(random)?;
            if self.bad == Bad::Fresh {
                self.zero();
            }
            Ok(())
        }
        fn pubkey(&self) -> &[u8] { self.shown.as_ref().map_or_else(|| self.real.pubkey(), |shown| &shown[..]) }
        fn privkey(&self) -> &[u8] { self.real.privkey() }
        fn dh(&self, key: &[u8], out: &mut [u8]) -> Result<(), snow::Error> {
            if self.shown == Some([0; 32]) {
                out[..32].fill(0);
                return Ok(());
            }
            self.real.dh(key, out)
        }
    }
    struct Resolver(Bad);
    use snow::resolvers::{CryptoResolver, DefaultResolver};
    impl CryptoResolver for Resolver {
        fn resolve_rng(&self) -> Option<Box<dyn snow::types::Random>> { DefaultResolver.resolve_rng() }
        fn resolve_dh(&self, choice: &snow::params::DHChoice) -> Option<Box<dyn snow::types::Dh>> { Some(Box::new(Changed { real: DefaultResolver.resolve_dh(choice)?, bad: self.0, shown: None })) }
        fn resolve_hash(&self, choice: &snow::params::HashChoice) -> Option<Box<dyn snow::types::Hash>> { DefaultResolver.resolve_hash(choice) }
        fn resolve_cipher(&self, choice: &snow::params::CipherChoice) -> Option<Box<dyn snow::types::Cipher>> { DefaultResolver.resolve_cipher(choice) }
    }
    let changed = |bad: Bad, guest: bool, number: &[u8; 32]| {
        let prologue = [&MAGIC[..], number].concat();
        let own = [5; 32];
        let builder = snow::Builder::with_resolver(PATTERN.parse().unwrap(), Box::new(Resolver(bad))).prologue(&prologue).unwrap().psk(0, &secret.0).unwrap().local_private_key(&own).unwrap();
        if guest { builder.build_initiator().unwrap() } else { builder.build_responder().unwrap() }
    };
    let ann = Device::generate("ann", "PC-1").unwrap();
    let denied = Some(io::ErrorKind::PermissionDenied);
    for bad in [Bad::Fresh, Bad::Device, Bad::Marked] {
        // `snow` alone takes such a guest.
        let (mut guest, mut host) = (changed(bad, true, &[7; 32]), handshake(false, &secret, &ann, &[7; 32]).unwrap());
        hear(&mut host, &say::<FIRST>(&mut guest).unwrap()).unwrap();
        hear(&mut guest, &say::<SECOND>(&mut host).unwrap()).unwrap();
        hear(&mut host, &say::<THIRD>(&mut guest).unwrap()).unwrap();
        assert!(host.is_handshake_finished(), "{bad:?}");
        // The host does not: at its first message, or at the last, which holds the key of its device.
        let (port, host) = echo(secret.clone());
        let mut peer = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        peer.write_all(MAGIC).unwrap();
        let mut number = [0; 32];
        peer.read_exact(&mut number).unwrap();
        let mut noise = changed(bad, true, &number);
        peer.write_all(&say::<FIRST>(&mut noise).unwrap()).unwrap();
        let mut answer = [0; SECOND];
        peer.read_exact(&mut answer).unwrap();
        let heard = hear(&mut noise, &answer);
        assert_eq!(heard.is_ok(), bad != Bad::Fresh, "{bad:?}: nothing keyed for a bad first message");
        if heard.is_ok() {
            peer.write_all(&say::<THIRD>(&mut noise).unwrap()).unwrap();
        }
        assert_eq!(host.join().unwrap().err().map(|e| e.kind()), denied, "{bad:?}");
        // Nor does the guest such a host, and it sends nothing after it saw a bad key for the connection.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = listener.local_addr().unwrap();
        std::thread::scope(|threads| {
            let host = threads.spawn(|| {
                let mut stream = listener.accept().unwrap().0;
                stream.read_exact(&mut [0; 12]).unwrap();
                stream.write_all(&[7; 32]).unwrap();
                let mut first = [0; FIRST];
                stream.read_exact(&mut first).unwrap();
                let mut noise = changed(bad, false, &[7; 32]);
                hear(&mut noise, &first).unwrap();
                stream.write_all(&say::<SECOND>(&mut noise).unwrap()).unwrap();
                let mut rest = Vec::new();
                _ = stream.read_to_end(&mut rest);
                rest
            });
            let guest = connect(TcpStream::connect(at).unwrap(), &secret, &ann);
            assert_eq!(guest.err().map(|e| e.kind()), denied, "{bad:?}");
            let sent = host.join().unwrap().len();
            assert_eq!(sent, if bad == Bad::Fresh { 0 } else { THIRD }, "{bad:?}: never its names");
        });
    }
}

/// The names the other side shows are taken without what misleads.
#[test]
fn the_names_of_the_other_side_are_taken_in_a_plain_form() {
    let guest = Device::generate(&format!("ann\u{202e}\n{}", "x".repeat(200)), "PC\u{200b}-1").unwrap();
    let (_guest, host) = pair(&Secret::random().unwrap(), &guest, Device::generate("ann", "PC-1").unwrap());
    assert_eq!(*host.peer(), Peer { key: guest.public(), user: format!("ann{}", "x".repeat(61)), computer: "PC-1".into() });
}

/// A long message, of about a thousand parts, over a connection; the longest takes as much memory twice.
#[test]
fn a_long_message_arrives_and_one_over_the_limit_is_not_sent() {
    let (mut guest, mut host) = ends();
    let receiving = std::thread::spawn(move || {
        let message = host.receive().unwrap().unwrap();
        (message.len(), blake3::hash(&message), host)
    });
    let message: Vec<u8> = (0..16u32 << 20).flat_map(u32::to_le_bytes).collect();
    guest.send(&message).unwrap();
    let (len, hash, _host) = receiving.join().unwrap();
    assert_eq!((len, hash), (message.len(), blake3::hash(&message)));
    assert_eq!(guest.send(&vec![0; MAX_MESSAGE + 1]).map_err(|e| e.kind()), Err(io::ErrorKind::InvalidInput));
}

/// Each request is a connection of its own: its handshake waits for the other side only, never for the
/// network to acknowledge one small message before it sends the next (some 40 ms on Linux, 200 on Windows),
/// in which it would hold one of the few places of the host's handshakes.
#[test]
fn a_handshake_does_not_wait_between_two_messages_of_one_side() {
    let secret = Secret::random().unwrap();
    let bob = Device::generate("bob", "PC-2").unwrap();
    let mut took = Vec::new();
    for _ in 0..10 {
        let ann = Device::generate("ann", "PC-1").unwrap();
        let start = std::time::Instant::now();
        let (guest, host) = pair(&secret, &bob, ann);
        took.push(start.elapsed());
        assert!(guest.stream().nodelay().unwrap() && host.stream().nodelay().unwrap());
    }
    // The quickest: a busy computer makes some slow, the wait made every one.
    let quickest = took.iter().min().unwrap();
    assert!(*quickest < openecraft_base::timing::limit(Duration::from_millis(30)), "{took:?}");
}

/// macOS refuses the options of a connection the other side closed: what it sent before is read all the same.
#[test]
fn what_a_peer_sent_before_it_closed_is_read() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut near = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut far, _) = listener.accept().unwrap();
    far.write_all(b"last word").unwrap();
    drop(far);
    std::thread::sleep(Duration::from_millis(100));
    at_once(&near).unwrap();
    let left = deadline(Duration::from_secs(5));
    let mut word = [0u8; 9];
    read_by(&mut near, &mut word, &left, None).unwrap();
    assert_eq!(&word, b"last word");
    assert_eq!(read_by(&mut near, &mut word, &left, None).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
}

#[test]
fn only_the_refusal_of_the_system_means_that_the_peer_closed() {
    let refused = io::Error::from_raw_os_error(if cfg!(windows) { 10022 } else { 22 });
    assert!(open_or_closed(Err(refused)).is_ok());
    assert!(open_or_closed(Err(io::Error::from(io::ErrorKind::InvalidInput))).is_err(), "an error of this program");
    assert!(open_or_closed(Err(io::Error::from(io::ErrorKind::ConnectionReset))).is_err());
}
