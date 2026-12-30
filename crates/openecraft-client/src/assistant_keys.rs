//! Secrets of the AI assistant: the keys of the services the user connects and the
//! token of the editor's MCP endpoint. Only the credential store of the system keeps
//! them (Windows Credential Manager, macOS Keychain); elsewhere they last for the
//! session. Settings, chats and project files never contain them.

use crate::credentials::{native, CredentialError, HAS_NATIVE_STORE};
use openecraft_parts::api::encode_component;

/// Secrets can be kept between sessions here.
pub fn available() -> bool {
    HAS_NATIVE_STORE
}

fn key_target(provider: &str) -> String {
    format!("OpenECraft/Assistant/Key/v1/{}", encode_component(provider))
}

const ENDPOINT_TARGET: &str = "OpenECraft/Assistant/EditorToken/v1";

/// The key of the provider `id`.
pub fn load_key(id: &str) -> Result<Option<String>, CredentialError> {
    native::load(&key_target(id))
}

pub fn save_key(id: &str, key: &str) -> Result<bool, CredentialError> {
    if key.trim().is_empty() {
        return forget_key(id);
    }
    native::save(&key_target(id), key.trim(), "OpenECraft AI assistant")
}

pub fn forget_key(id: &str) -> Result<bool, CredentialError> {
    native::forget(&key_target(id))
}

/// The token agents need for the MCP endpoint of the editor.
pub fn load_endpoint_token() -> Result<Option<String>, CredentialError> {
    native::load(ENDPOINT_TARGET)
}

pub fn save_endpoint_token(token: &str) -> Result<bool, CredentialError> {
    native::save(ENDPOINT_TARGET, token, "OpenECraft editor MCP endpoint")
}

#[cfg(test)]
mod tests;
