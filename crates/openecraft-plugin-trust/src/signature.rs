//! Signatures of plugins: Ed25519 over the digest of their files, in `plugin.sig.json` of the plugin's folder.

use crate::files::{digest_in_archive, Files};
use base64::prelude::{Engine, BASE64_STANDARD};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use openecraft_api::trust::ArchiveFiles;
use openecraft_api::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The file of the signature, in the folder of the plugin. Beside `.git` it is all the digest leaves out.
pub const SIGNATURE: &str = "plugin.sig.json";

/// Before the digest in what is signed: a signature made for something else never fits a plugin.
const PURPOSE: &str = "openecraft-plugin-signature-v1\n";

/// Before the key in the file of a secret key.
const SECRET: &str = "openecraft-plugin-secret-key-v1:";

#[derive(Serialize, Deserialize)]
struct Signed {
    key: String,
    signature: String,
}

fn bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    BASE64_STANDARD.decode(text.trim()).ok()?.try_into().ok()
}

/// A key that signatures are checked with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicKey(VerifyingKey);

impl PublicKey {
    pub fn parse(text: &str) -> Result<PublicKey, String> {
        let key = bytes(text).and_then(|b| VerifyingKey::from_bytes(&b).ok()).filter(|k| !k.is_weak());
        key.map(PublicKey).ok_or_else(|| tr_fmt!("{} is no public key of plugins", text))
    }

    pub fn text(&self) -> String {
        BASE64_STANDARD.encode(self.0.as_bytes())
    }
}

/// A key that signs plugins. It has no `Debug`, so that it is not printed by accident.
pub struct SecretKey(SigningKey);

impl SecretKey {
    /// The key of 32 random bytes.
    pub fn new(random: [u8; 32]) -> SecretKey {
        SecretKey(SigningKey::from_bytes(&random))
    }

    /// Reads the text of [`SecretKey::text`].
    pub fn parse(text: &str) -> Result<SecretKey, String> {
        text.trim().strip_prefix(SECRET).and_then(bytes).map(SecretKey::new).ok_or_else(|| tr("The file holds no secret key of plugins").to_string())
    }

    /// The content of its file.
    pub fn text(&self) -> String {
        format!("{SECRET}{}\n", BASE64_STANDARD.encode(self.0.to_bytes()))
    }

    pub fn public(&self) -> PublicKey {
        PublicKey(self.0.verifying_key())
    }
}

fn message(digest: &str) -> Vec<u8> {
    format!("{PURPOSE}{digest}").into_bytes()
}

/// Whether a relative path in `part` of a command line goes up with `..`.
fn leaves(part: &str) -> bool {
    !Path::new(part).is_absolute() && part.split(|c: char| c.is_whitespace() || "/\\=:;,\"'()".contains(c)).any(|name| name == "..")
}

/// Signs the plugin in the folder `dir`; the digest signed. In a repository its last commit is signed, which is what gets
/// installed; elsewhere the files as they are now.
pub fn sign(dir: &Path, key: &SecretKey) -> Result<String, String> {
    let committed = openecraft_api::install::committed(dir, SIGNATURE)?;
    let from = committed.as_ref().map_or(dir.to_path_buf(), |c| c.dir());
    let plugin = openecraft_api::trust::candidate(&from)?;
    if let Some(part) = plugin.run.iter().find(|a| leaves(a)) {
        return Err(coded(ErrorKind::Refused, tr_fmt!("The command line of the plugin leaves its folder, where the signature does not reach: {}", part)));
    }
    let files = Files::read(&from)?;
    let signed = Signed { key: key.public().text(), signature: BASE64_STANDARD.encode(key.0.sign(&message(files.digest())).to_bytes()) };
    let path = dir.join(SIGNATURE);
    let text = serde_json::to_string_pretty(&signed).unwrap_or_default();
    std::fs::write(&path, text).map_err(|e| tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e)))?;
    Ok(files.digest().to_string())
}

/// Whether the plugin in the folder `dir` says that it is signed.
pub fn is_signed(dir: &Path) -> bool {
    dir.join(SIGNATURE).symlink_metadata().is_ok()
}

/// The key that signed `files`, the ones of the folder `dir`; none without a signature. A signature that does not fit the
/// files, or that cannot be read, is an error: it is never taken for a missing one.
pub fn signer(dir: &Path, files: &Files) -> Result<Option<PublicKey>, String> {
    if !is_signed(dir) {
        return Ok(None);
    }
    let key = std::fs::read(dir.join(SIGNATURE)).ok().and_then(|text| fitting(&text, files.digest()));
    key.map(Some).ok_or_else(|| wrong(&dir.display().to_string()))
}

/// [`signer`] of the plugin in an archive.
pub fn signer_in_archive(archive: &ArchiveFiles) -> Result<Option<PublicKey>, String> {
    let Some((_, text)) = archive.files.iter().find(|(name, _)| name == SIGNATURE) else { return Ok(None) };
    let key = fitting(text, &digest_in_archive(&archive.files)?);
    key.map(Some).ok_or_else(|| wrong(&archive.name))
}

fn wrong(place: &str) -> String {
    coded(ErrorKind::Refused, tr_fmt!("The signature of the plugin in {} does not match its files: they were changed after it was signed", place))
}

/// The key of the signature file `text` when it signed `digest`.
fn fitting(text: &[u8], digest: &str) -> Option<PublicKey> {
    let signed: Signed = serde_json::from_slice(text).ok()?;
    let key = PublicKey::parse(&signed.key).ok()?;
    let signature = ed25519_dalek::Signature::from_bytes(&bytes(&signed.signature)?);
    key.0.verify_strict(&message(digest), &signature).ok()?;
    Some(key)
}

#[cfg(test)]
mod tests;
