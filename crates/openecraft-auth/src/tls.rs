//! Built-in HTTPS of the servers (rustls): a certificate and key from PEM files
//! (`--tls-cert`, `--tls-key`) or a self-signed certificate made once and kept in the
//! server's data folder (`--tls-self-signed`), whose fingerprint the server prints so
//! that users can compare it with what their client shows. Without either the server
//! speaks plain HTTP, e.g. behind a reverse proxy that does the encryption.

use axum::serve::{ListenerExt, TapIo};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::server::TlsStream;

/// Where the certificate of the server comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A certificate chain and its private key, both PEM.
    Files { cert: PathBuf, key: PathBuf },
    /// A self-signed certificate kept in this folder (`cert.pem`, `key.pem`), made at
    /// the first start.
    SelfSigned(PathBuf),
}

impl Source {
    /// The source of the options `--tls-cert`, `--tls-key` and `--tls-self-signed`
    /// (`folder`: where a self-signed certificate is kept); `None`: plain HTTP.
    pub fn from_options(cert: Option<PathBuf>, key: Option<PathBuf>, self_signed: bool, folder: PathBuf) -> Result<Option<Source>, String> {
        match (cert, key, self_signed) {
            (None, None, false) => Ok(None),
            (None, None, true) => Ok(Some(Source::SelfSigned(folder))),
            (Some(cert), Some(key), false) => Ok(Some(Source::Files { cert, key })),
            (Some(_), Some(_), true) => Err("--tls-self-signed cannot be combined with --tls-cert and --tls-key".into()),
            (Some(_), None, _) => Err("--tls-cert needs --tls-key".into()),
            (None, Some(_), _) => Err("--tls-key needs --tls-cert".into()),
        }
    }
}

/// The settings of the encryption and the SHA-256 fingerprint of the server's
/// certificate ([`fingerprint`]).
pub struct Config {
    pub server: Arc<rustls::ServerConfig>,
    pub fingerprint: String,
}

/// Reads the certificate of `source` (a self-signed one is made first if its folder has
/// none yet).
pub fn load(source: &Source) -> Result<Config, String> {
    let (cert, key) = match source {
        Source::Files { cert, key } => (cert.clone(), key.clone()),
        Source::SelfSigned(folder) => {
            let (cert, key) = (folder.join("cert.pem"), folder.join("key.pem"));
            if !cert.exists() || !key.exists() {
                make_self_signed(folder, &cert, &key)?;
            }
            (cert, key)
        }
    };
    let chain = CertificateDer::pem_file_iter(&cert)
        .and_then(|certs| certs.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("cannot read the certificate {}: {e}", cert.display()))?;
    let first = chain.first().ok_or_else(|| format!("no certificate in {}", cert.display()))?;
    let fingerprint = fingerprint(first);
    let key = PrivateKeyDer::from_pem_file(&key).map_err(|e| format!("cannot read the private key {}: {e}", key.display()))?;
    let mut server = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|e| format!("the certificate {} does not fit its key: {e}", cert.display()))?;
    server.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Config { server: Arc::new(server), fingerprint })
}

/// A self-signed certificate for `localhost` and the name of this computer, written to
/// `cert` and `key` (the key readable by the owner only).
fn make_self_signed(folder: &Path, cert: &Path, key: &Path) -> Result<(), String> {
    let host = ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|v| std::env::var(v).ok());
    let made = rcgen::generate_simple_self_signed(names(host.as_deref())).map_err(|e| format!("cannot make a self-signed certificate: {e}"))?;
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    crate::write_private(key, made.signing_key.serialize_pem().as_bytes()).map_err(|e| format!("cannot write {}: {e}", key.display()))?;
    std::fs::write(cert, made.cert.pem()).map_err(|e| format!("cannot write {}: {e}", cert.display()))?;
    log::info!("self-signed certificate made in {}", folder.display());
    Ok(())
}

/// The names a self-signed certificate is made out for. A computer name that is no DNS
/// name (`MÜLLER-PC`) is left out: a certificate cannot hold it.
fn names(host: Option<&str>) -> Vec<String> {
    let mut names = vec!["localhost".to_string(), "127.0.0.1".to_string(), "::1".to_string()];
    let host = host.map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')));
    if let Some(host) = host.filter(|h| !names.contains(h)) {
        names.push(host);
    }
    names
}

/// The SHA-256 fingerprint of a certificate: 32 bytes as upper case hex pairs joined by
/// colons, as browsers show it.
pub fn fingerprint(cert: &[u8]) -> String {
    Sha256::digest(cert).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

/// The first 8 bytes of a [`fingerprint`] in four groups (`AB12-CD34-EF56-7890`): short
/// enough to read out on the phone, long enough to tell certificates apart.
pub fn short_code(fingerprint: &str) -> String {
    let hex: String = fingerprint.chars().filter(|c| c.is_ascii_hexdigit()).take(16).collect();
    hex.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

/// Connections that finished the TLS handshake, for `axum::serve`; slow or failed
/// handshakes do not hold up the others.
pub struct Listener {
    accepted: tokio::sync::mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
    local: SocketAddr,
}

/// [`Listener::serve`]: the listener tapped, so that `axum` gives the client's address.
pub type Served = TapIo<Listener, fn(&mut TlsStream<TcpStream>)>;

/// How long a client may take for the handshake.
const HANDSHAKE: Duration = Duration::from_secs(10);

impl Listener {
    /// Accepts the connections of `tcp` with `config` (in a task of the runtime).
    pub fn new(tcp: TcpListener, config: Arc<rustls::ServerConfig>) -> std::io::Result<Self> {
        let local = tcp.local_addr()?;
        let acceptor = tokio_rustls::TlsAcceptor::from(config);
        let (send, accepted) = tokio::sync::mpsc::channel(64);
        tokio::spawn(async move {
            loop {
                let (stream, addr) = match tcp.accept().await {
                    Ok(a) => a,
                    Err(e) => {
                        log::debug!("accept failed: {e}");
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        continue;
                    }
                };
                let (acceptor, send) = (acceptor.clone(), send.clone());
                tokio::spawn(async move {
                    match tokio::time::timeout(HANDSHAKE, acceptor.accept(stream)).await {
                        Ok(Ok(tls)) => {
                            let _ = send.send((tls, addr)).await;
                        }
                        Ok(Err(e)) => log::debug!("TLS handshake with {addr} failed: {e}"),
                        Err(_) => log::debug!("TLS handshake with {addr} timed out"),
                    }
                });
            }
        });
        Ok(Listener { accepted, local })
    }

    /// The listener for `axum::serve` with `into_make_service_with_connect_info::<SocketAddr>()`.
    pub fn serve(tcp: TcpListener, config: Arc<rustls::ServerConfig>) -> std::io::Result<Served> {
        // `axum` gives the client's address of a tapped listener (`ConnectInfo`).
        fn untouched(_: &mut TlsStream<TcpStream>) {}
        Ok(Self::new(tcp, config)?.tap_io(untouched as fn(&mut TlsStream<TcpStream>)))
    }
}

impl axum::serve::Listener for Listener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.accepted.recv().await {
            Some(a) => a,
            // The task that accepts keeps its sender as long as the runtime runs.
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(self.local)
    }
}

#[cfg(test)]
mod tests;
