use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oec-tls-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn options_choose_files_self_signed_or_plain_http() {
    let f = PathBuf::from("tls");
    assert_eq!(Source::from_options(None, None, false, f.clone()), Ok(None));
    assert_eq!(Source::from_options(None, None, true, f.clone()), Ok(Some(Source::SelfSigned(f.clone()))));
    assert_eq!(Source::from_options(Some("c.pem".into()), Some("k.pem".into()), false, f.clone()), Ok(Some(Source::Files { cert: "c.pem".into(), key: "k.pem".into() })));
    assert!(Source::from_options(Some("c.pem".into()), None, false, f.clone()).is_err());
    assert!(Source::from_options(None, Some("k.pem".into()), false, f.clone()).is_err());
    assert!(Source::from_options(Some("c.pem".into()), Some("k.pem".into()), true, f).is_err());
}

#[test]
fn short_code_is_the_first_eight_bytes() {
    assert_eq!(short_code("AB:12:CD:34:EF:56:78:90:11:22"), "AB12-CD34-EF56-7890");
    assert_eq!(fingerprint(b"").len(), 32 * 3 - 1);
}

#[test]
fn a_computer_name_a_certificate_cannot_hold_is_left_out() {
    let local = ["localhost", "127.0.0.1", "::1"];
    assert_eq!(names(None), local);
    assert_eq!(names(Some("M\u{dc}LLER-PC")), local);
    assert_eq!(names(Some(" ")), local);
    assert_eq!(names(Some("localhost")), local);
    assert_eq!(names(Some("SERVER-1")), ["localhost", "127.0.0.1", "::1", "server-1"]);
}

#[test]
fn a_self_signed_certificate_is_made_once_and_kept() {
    let dir = folder("kept");
    let first = load(&Source::SelfSigned(dir.clone())).unwrap();
    let again = load(&Source::SelfSigned(dir.clone())).unwrap();
    assert_eq!(first.fingerprint, again.fingerprint);
    let files = load(&Source::Files { cert: dir.join("cert.pem"), key: dir.join("key.pem") }).unwrap();
    assert_eq!(files.fingerprint, first.fingerprint);
    assert!(load(&Source::Files { cert: dir.join("missing.pem"), key: dir.join("key.pem") }).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

/// A GET of `/` over HTTPS to `addr`, trusting only `cert`.
async fn get(addr: SocketAddr, cert: &Path) -> Result<String, String> {
    let mut roots = rustls::RootCertStore::empty();
    for c in CertificateDer::pem_file_iter(cert).unwrap() {
        roots.add(c.unwrap()).unwrap();
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let tcp = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
    let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
    let mut tls = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await.map_err(|e| e.to_string())?;
    tls.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").await.map_err(|e| e.to_string())?;
    let mut answer = String::new();
    tls.read_to_string(&mut answer).await.map_err(|e| e.to_string())?;
    Ok(answer)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_server_answers_over_https_and_a_changed_certificate_is_refused() {
    let dir = folder("serve");
    let config = load(&Source::SelfSigned(dir.clone())).unwrap();
    let trusted = std::env::temp_dir().join(format!("oec-tls-trusted-{}.pem", std::process::id()));
    std::fs::copy(dir.join("cert.pem"), &trusted).unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let app = axum::Router::new()
        .route("/", axum::routing::get(|axum::extract::ConnectInfo(from): axum::extract::ConnectInfo<SocketAddr>| async move { format!("hello {}", from.ip()) }))
        .into_make_service_with_connect_info::<SocketAddr>();
    let listener = Listener::serve(tcp, config.server).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let answer = get(addr, &trusted).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("hello 127.0.0.1"), "{answer}");
    // Plain HTTP gets no answer from the encrypted port, and the server keeps going.
    let mut plain = TcpStream::connect(addr).await.unwrap();
    plain.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
    let mut buf = Vec::new();
    let _ = plain.read_to_end(&mut buf).await;
    assert!(!String::from_utf8_lossy(&buf).contains("hello"));
    assert!(get(addr, &trusted).await.is_ok());

    // A new certificate in the folder: a client that trusts the old one refuses it.
    std::fs::remove_dir_all(&dir).unwrap();
    let changed = load(&Source::SelfSigned(dir.clone())).unwrap();
    assert_ne!(changed.fingerprint, config.fingerprint);
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let app = axum::Router::new().route("/", axum::routing::get(|| async { "hello" })).into_make_service_with_connect_info::<SocketAddr>();
    let listener = Listener::serve(tcp, changed.server).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    assert!(get(addr, &trusted).await.is_err());
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_file(trusted);
}
