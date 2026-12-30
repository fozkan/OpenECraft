//! Shared EPLAN PATs and parts server sign-ins (session or access tokens). Only the OS
//! credential store holds persistent secrets; project files, settings, MCP replies and
//! URLs never contain a saved token.

use crate::{Connection, EplanEndpoint, PortalKind};
use openecraft_i18n::tr_fmt;
use openecraft_parts::api::{encode_component, ServerInfo};

#[cfg(windows)]
pub(crate) mod windows;
#[cfg(windows)]
pub(crate) use windows as native;

#[cfg(target_os = "macos")]
pub(crate) mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos as native;

/// Whether this platform keeps secrets in the OS credential store (Windows Credential Manager or macOS Keychain).
pub const HAS_NATIVE_STORE: bool = cfg!(any(windows, target_os = "macos"));

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) mod native {
    use super::CredentialError;
    pub fn load(_: &str) -> Result<Option<String>, CredentialError> { Ok(None) }
    pub fn save(_: &str, _: &str, _: &str) -> Result<bool, CredentialError> { Ok(false) }
    pub fn forget(_: &str) -> Result<bool, CredentialError> { Ok(false) }
    pub fn forget_if(_: &str, _: &str) -> Result<bool, CredentialError> { Ok(false) }
    pub fn random(_: &mut [u8]) -> bool { false }
    pub struct RenewalLock;
    pub fn renewal_lock(_: &str) -> Result<RenewalLock, CredentialError> { Ok(RenewalLock) }
}

/// Held while a sign-in with Cloudflare Access is renewed: other programs of the user
/// (editor, parts manager, command line) wait, as refresh tokens may be used once.
pub struct RenewalLock(#[allow(dead_code)] native::RenewalLock);

/// Errors deliberately contain no credential, URL or OS-provided error detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CredentialError {
    pub operation: Operation,
    pub code: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation { Read, Save, Forget }

impl std::fmt::Display for CredentialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The codes of the Keychain are negative numbers.
        let code = self.code as i32;
        let message = match self.operation {
            Operation::Read => tr_fmt!("Could not read the saved credential (system error {})", code),
            Operation::Save => tr_fmt!("Could not save the credential (system error {})", code),
            Operation::Forget => tr_fmt!("Could not remove the saved credential (system error {})", code),
        };
        f.write_str(&message)
    }
}

impl std::error::Error for CredentialError {}

/// Backend abstraction also keeps tests independent of the user's saved credentials.
/// `load` / `save` / `forget` hold the PAT of an EPLAN endpoint, the `_sign_in`
/// methods the token of a parts server and the `_access` methods its sign-in with
/// Cloudflare Access ([`crate::access`], JSON); none by default.
pub trait CredentialStore {
    fn load(&self, url: &str) -> Result<Option<String>, CredentialError>;
    fn save(&self, url: &str, token: &str) -> Result<bool, CredentialError>;
    fn forget(&self, url: &str) -> Result<bool, CredentialError>;
    fn load_sign_in(&self, _url: &str) -> Result<Option<String>, CredentialError> { Ok(None) }
    fn save_sign_in(&self, _url: &str, _token: &str) -> Result<bool, CredentialError> { Ok(false) }
    fn forget_sign_in(&self, _url: &str) -> Result<bool, CredentialError> { Ok(false) }
    fn load_access(&self, _url: &str) -> Result<Option<String>, CredentialError> { Ok(None) }
    fn save_access(&self, _url: &str, _grant: &str) -> Result<bool, CredentialError> { Ok(false) }
    fn forget_access(&self, _url: &str) -> Result<bool, CredentialError> { Ok(false) }
    /// Removes the sign-in only while it is still `expected`.
    fn forget_access_if(&self, url: &str, expected: &str) -> Result<bool, CredentialError> {
        if self.load_access(url)?.as_deref() != Some(expected) { return Ok(false); }
        self.forget_access(url)
    }
    /// Waits until no other program renews the sign-in of `url`; `None` for stores
    /// of one program.
    fn renewing_access(&self, _url: &str) -> Result<Option<RenewalLock>, CredentialError> { Ok(None) }
}

/// OS credential store (Windows Credential Manager or macOS Keychain), current user, this computer.
/// Other platforms retain session-only tokens; there is deliberately no plaintext fallback.
pub struct SystemCredentialStore;

impl SystemCredentialStore {
    pub fn available_for(url: &str) -> bool { HAS_NATIVE_STORE && target_name(url).is_some() }
    /// A sign-in of this parts server can be remembered.
    pub fn sign_in_available_for(url: &str) -> bool { HAS_NATIVE_STORE && sign_in_target(url).is_some() }
    /// A sign-in with Cloudflare Access to this parts server can be made and kept.
    pub fn access_available_for(url: &str) -> bool { HAS_NATIVE_STORE && access_target(url).is_some() }
}

impl CredentialStore for SystemCredentialStore {
    fn load(&self, url: &str) -> Result<Option<String>, CredentialError> {
        match target_name(url) { Some(target) => native::load(&target), None => Ok(None) }
    }
    fn save(&self, url: &str, token: &str) -> Result<bool, CredentialError> {
        match target_name(url).filter(|_| !token.trim().is_empty()) {
            Some(target) => native::save(&target, token.trim(), "EPLAN Data Portal"),
            None => Ok(false),
        }
    }
    fn forget(&self, url: &str) -> Result<bool, CredentialError> {
        match target_name(url) { Some(target) => native::forget(&target), None => Ok(false) }
    }
    fn load_sign_in(&self, url: &str) -> Result<Option<String>, CredentialError> {
        match sign_in_target(url) { Some(target) => native::load(&target).map(|t| t.filter(|t| valid_token(t))), None => Ok(None) }
    }
    fn save_sign_in(&self, url: &str, token: &str) -> Result<bool, CredentialError> {
        match sign_in_target(url).filter(|_| valid_token(token.trim())) {
            Some(target) => native::save(&target, token.trim(), "OpenECraft parts server"),
            None => Ok(false),
        }
    }
    fn forget_sign_in(&self, url: &str) -> Result<bool, CredentialError> {
        match sign_in_target(url) { Some(target) => native::forget(&target), None => Ok(false) }
    }
    fn load_access(&self, url: &str) -> Result<Option<String>, CredentialError> {
        match access_target(url) { Some(target) => native::load(&target), None => Ok(None) }
    }
    fn save_access(&self, url: &str, grant: &str) -> Result<bool, CredentialError> {
        match access_target(url).filter(|_| !grant.trim().is_empty()) {
            Some(target) => native::save(&target, grant, "OpenECraft Cloudflare Access"),
            None => Ok(false),
        }
    }
    fn forget_access(&self, url: &str) -> Result<bool, CredentialError> {
        match access_target(url) { Some(target) => native::forget(&target), None => Ok(false) }
    }
    fn forget_access_if(&self, url: &str, expected: &str) -> Result<bool, CredentialError> {
        match access_target(url) { Some(target) => native::forget_if(&target, expected), None => Ok(false) }
    }
    fn renewing_access(&self, url: &str) -> Result<Option<RenewalLock>, CredentialError> {
        match access_target(url) { Some(target) => Ok(Some(RenewalLock(native::renewal_lock(&target)?))), None => Ok(None) }
    }
}

/// Random bytes of the system's generator; `None` where there is none to use.
pub(crate) fn random(len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0; len];
    native::random(&mut bytes).then_some(bytes)
}

fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_graphic())
}

/// The sign-in of a parts server, by scheme, host, port and path (HTTP too: servers
/// in the local network rarely have certificates).
fn sign_in_target(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, host, port) = crate::origin(url)?;
    if !matches!(scheme.as_str(), "http" | "https") || url.contains(['?', '#', '\\', '\0']) { return None; }
    let (_, rest) = url.split_once("://")?;
    let path = rest.find('/').map_or("", |i| &rest[i..]).trim_end_matches('/');
    Some(format!("OpenECraft/PartsServer/SignIn/v1/{scheme}/{}/{port}/{}", encode_component(&host), encode_component(path)))
}

/// The sign-in with Cloudflare Access of a parts server (HTTPS only, as Access).
fn access_target(url: &str) -> Option<String> {
    sign_in_target(url).filter(|_| url.trim().to_ascii_lowercase().starts_with("https://"))
        .map(|target| target.replacen("OpenECraft/PartsServer/SignIn/v1/https/", "OpenECraft/PartsServer/Access/v1/", 1))
}

/// Endpoint-specific names prevent a saved PAT following URL changes. Scheme and
/// host case, an explicit :443 and trailing slashes are equivalent; paths are not.
fn target_name(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, host, port) = crate::origin(url)?;
    if scheme != "https" || url.contains(['?', '#', '\\', '\0']) { return None; }
    let (_, rest) = url.split_once("://")?;
    let path = rest.find('/').map_or("", |i| &rest[i..]).trim_end_matches('/');
    Some(format!("OpenECraft/EPLAN/PAT/v1/{}/{port}/{}", encode_component(&host), encode_component(path)))
}

/// Explicit session/CLI/environment credentials win. Otherwise read the shared
/// value afresh on each request, so GUI replacements and removals take effect: the
/// PAT of an EPLAN endpoint or the sign-in saved for a parts server.
pub fn connection_with_store(kind: PortalKind, url: &str, token: &str, store: &(impl CredentialStore + ?Sized)) -> Result<Connection, String> {
    if !token.trim().is_empty() {
        return Ok(Connection::new(kind, url, token));
    }
    let saved = match kind {
        PortalKind::Eplan if target_name(url).is_some() => store.load(url),
        PortalKind::OpenECraft if sign_in_target(url).is_some() => store.load_sign_in(url),
        _ => Ok(None),
    };
    Ok(Connection::new(kind, url, &saved.map_err(|e| e.to_string())?.unwrap_or_default()))
}

/// A successful connection remains successful if optional persistence fails.
/// The GUI shows the warning separately; only an explicit opt-in calls this helper.
pub fn remember_verified(info: Result<ServerInfo, String>, endpoint: Option<&EplanEndpoint>, store: &impl CredentialStore) -> Result<(ServerInfo, Option<String>), String> {
    let info = info?;
    let warning = endpoint.filter(|e| !e.token.trim().is_empty())
        .and_then(|e| store.save(&e.url, &e.token).err()).map(|e| e.to_string());
    Ok((info, warning))
}

#[cfg(test)]
mod tests;
