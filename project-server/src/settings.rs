//! Settings of the project server: the command line options (and their environment
//! variables) win over the configuration file (`--config`, TOML with the option names as
//! keys, see `project-server.example.toml`), the file over the defaults.

use clap::Parser;
use openecraft_auth::{server_config, tls};
use openecraft_core::collab::DEFAULT_PORT;
use openecraft_parts::legal::LegalNotice;
use serde::Deserialize;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Project server for OpenECraft: shared projects with page locks")]
pub struct Args {
    /// Configuration file (TOML) with the settings of the options below, e.g.
    /// `bind = "0.0.0.0:8091"`; options given on the command line win.
    #[arg(long, env = "OPENECRAFT_PROJECT_SERVER_CONFIG")]
    config: Option<PathBuf>,
    /// Address to listen on [default: 127.0.0.1:8091].
    #[arg(long)]
    bind: Option<SocketAddr>,
    /// Directory of the project files (created if missing) [default: projects].
    #[arg(long)]
    data: Option<PathBuf>,
    /// Access token required for every request.
    #[arg(long, env = "OPENECRAFT_PROJECT_TOKEN", hide_env_values = true)]
    token: Option<String>,
    /// Creates (or resets) an administrator account with the password from
    /// OPENECRAFT_PROJECT_ADMIN_PASSWORD.
    #[arg(long, env = "OPENECRAFT_PROJECT_ADMIN_USER")]
    admin_user: Option<String>,
    /// Access settings: directories (Active Directory, LDAP), roles and grants.
    /// Default: `access.json` in the data directory.
    #[arg(long)]
    access: Option<PathBuf>,
    /// Serve the web page (`--web` or `--web true`): the projects read only and the
    /// administration of users, access rights and directories. Off by default.
    #[arg(long, env = "OPENECRAFT_PROJECT_WEB", num_args = 0..=1, default_missing_value = "true", value_parser = clap::builder::BoolishValueParser::new())]
    web: Option<bool>,
    /// Path the server is also reached under behind a reverse proxy that sends it on,
    /// e.g. `/projects` for `https://example.com/projects`; the root keeps working.
    #[arg(long, env = "OPENECRAFT_PROJECT_BASE_PATH")]
    base_path: Option<String>,
    /// Reverse proxy whose `CF-Connecting-IP` or `X-Forwarded-For` header names the
    /// client (counted for failed sign-ins), e.g. `127.0.0.1` for cloudflared on this
    /// machine; repeatable.
    #[arg(long = "trusted-proxy", value_delimiter = ',')]
    trusted_proxies: Vec<IpAddr>,
    /// Certificate chain (PEM) for HTTPS, with `--tls-key`; without a TLS option the
    /// server speaks plain HTTP (behind a reverse proxy that encrypts).
    #[arg(long, env = "OPENECRAFT_PROJECT_TLS_CERT")]
    tls_cert: Option<PathBuf>,
    /// Private key (PEM) of `--tls-cert`.
    #[arg(long, env = "OPENECRAFT_PROJECT_TLS_KEY")]
    tls_key: Option<PathBuf>,
    /// HTTPS with a self-signed certificate, made at the first start and kept in the
    /// folder `.tls` in the data directory;
    /// the server prints its fingerprint for the users to compare.
    #[arg(long, env = "OPENECRAFT_PROJECT_TLS_SELF_SIGNED", num_args = 0..=1, default_missing_value = "true", value_parser = clap::builder::BoolishValueParser::new())]
    tls_self_signed: Option<bool>,
}

/// The folder of a self-signed certificate in the data directory: a name no project can
/// have, whose folder is beside it.
const TLS_FOLDER: &str = ".tls";

/// The configuration file: the options without `--config`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct File {
    bind: Option<SocketAddr>,
    data: Option<PathBuf>,
    token: Option<String>,
    admin_user: Option<String>,
    access: Option<PathBuf>,
    web: Option<bool>,
    base_path: Option<String>,
    trusted_proxies: Vec<IpAddr>,
    tls_cert: Option<PathBuf>,
    tls_key: Option<PathBuf>,
    tls_self_signed: Option<bool>,
    /// The legal notice of the operator (`[legal]`; the variables `OPENECRAFT_LEGAL_…` win).
    legal: LegalNotice,
}

/// The settings the server runs with.
#[derive(Debug, PartialEq)]
pub struct Settings {
    pub bind: SocketAddr,
    pub data: PathBuf,
    /// Access token (not empty).
    pub token: Option<String>,
    /// Administrator to create (not empty).
    pub admin_user: Option<String>,
    pub access: PathBuf,
    /// The web page is served.
    pub web: bool,
    /// Path the server is also reached under (`/projects`, no trailing slash).
    pub base_path: Option<String>,
    /// Reverse proxies whose headers name the client.
    pub trusted_proxies: Vec<IpAddr>,
    /// The legal notice of the operator, shown by the web page.
    pub legal: LegalNotice,
    /// The certificate of HTTPS; `None`: plain HTTP.
    pub tls: Option<tls::Source>,
}

impl Settings {
    /// The settings of the command line and of its configuration file.
    pub fn new(args: Args) -> Result<Settings, String> {
        let file = match &args.config {
            Some(path) => server_config::load(path)?,
            None => File::default(),
        };
        let mut settings = Settings::checked(args, file)?;
        settings.legal = settings.legal.with_environment(|variable| std::env::var(variable).ok());
        Ok(settings)
    }

    /// [`Settings::merge`] with the settings that can be wrong checked.
    fn checked(args: Args, file: File) -> Result<Settings, String> {
        let base_path = openecraft_web::base_path::parse(args.base_path.as_deref().or(file.base_path.as_deref()).unwrap_or(""))?;
        let in_file = |p: PathBuf| match &args.config {
            Some(config) => server_config::relative_to(config, p),
            None => p,
        };
        let cert = args.tls_cert.clone().or(file.tls_cert.clone().map(in_file));
        let key = args.tls_key.clone().or(file.tls_key.clone().map(in_file));
        let self_signed = args.tls_self_signed.or(file.tls_self_signed).unwrap_or(false);
        let settings = Settings::merge(args, file);
        let tls = tls::Source::from_options(cert, key, self_signed, settings.data.join(TLS_FOLDER))?;
        Ok(Settings { base_path, tls, ..settings })
    }

    fn merge(args: Args, file: File) -> Settings {
        let in_file = |p: PathBuf| match &args.config {
            Some(config) => server_config::relative_to(config, p),
            None => p,
        };
        let data = args.data.or(file.data.map(in_file)).unwrap_or_else(|| PathBuf::from("projects"));
        let access = args.access.or(file.access.map(in_file)).unwrap_or_else(|| data.join("access.json"));
        Settings {
            bind: args.bind.or(file.bind).unwrap_or(SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT))),
            token: args.token.or(file.token).filter(|t| !t.trim().is_empty()),
            admin_user: args.admin_user.or(file.admin_user).filter(|n| !n.trim().is_empty()),
            web: args.web.or(file.web).unwrap_or(false),
            base_path: None,
            trusted_proxies: if args.trusted_proxies.is_empty() { file.trusted_proxies } else { args.trusted_proxies },
            legal: file.legal,
            tls: None,
            data,
            access,
        }
    }
}

#[cfg(test)]
mod tests;
