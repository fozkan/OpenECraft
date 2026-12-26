//! The gate of the applications: the company set, signatures and the answers of the user, in this order.

use crate::files::{digest_in_archive, Files};
use crate::signature::{is_signed, signer, signer_in_archive, PublicKey};
use openecraft_api::external::MANIFEST;
use openecraft_api::trust::{may_change, ArchiveFiles, Candidate, Gate, Question, Signature, Verdict};
use openecraft_api::{coded, ErrorKind, Info};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A plugin of the company set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// Counts for an entry without a digest.
    pub version: String,
    pub digest: Option<String>,
}

/// What happens to a plugin nobody answered for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unanswered {
    #[default]
    Ask,
    Load,
}

/// A plugin in an archive that is not refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    pub signature: Signature,
    /// Of all its files; an answer is bound to it.
    pub digest: String,
    /// Without a question: the company chose it or trusts its key, or the user said yes to these files.
    pub loads: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Trust {
    /// The plugins the company chose.
    pub set: Vec<Entry>,
    /// The keys the company trusts.
    pub keys: Vec<PublicKey>,
    /// The answers of the user, by the digest of the plugin.
    pub answers: BTreeMap<String, bool>,
    pub unanswered: Unanswered,
}

impl Trust {
    /// Without a company set, keys and answers: refuses only a plugin whose signature does not match its files.
    pub fn signatures_only() -> Trust {
        Trust { unanswered: Unanswered::Load, ..Default::default() }
    }

    /// Whether the company decides about the plugin `id` in the folder `dir`: an answer of the user changes nothing.
    pub fn decided_by_company(&self, id: &str, dir: &std::path::Path) -> bool {
        let signed = || is_signed(dir) && Files::read(dir).and_then(|f| signer(dir, &f)).is_ok_and(|k| k.is_some_and(|k| self.keys.contains(&k)));
        self.set.iter().any(|e| e.id == id) || (!self.keys.is_empty() && signed())
    }

    /// The verdict on a plugin in an archive, by the rules of [`Self::judge`] for a folder. An error refuses it, whatever the
    /// user says: its signature does not match its files, or the company chose another one.
    pub fn archive(&self, archive: &ArchiveFiles) -> Result<Judged, String> {
        let key = signer_in_archive(archive)?;
        let trusted = key.is_some_and(|k| self.keys.contains(&k));
        let digest = digest_in_archive(&archive.files)?;
        let chosen = !self.set.is_empty() && {
            let file = archive.files.iter().find(|(name, _)| name == MANIFEST).ok_or_else(|| tr_fmt!("The archive has no {}", MANIFEST))?;
            let info: Info = serde_json::from_slice(&file.1).map_err(|e| format!("{MANIFEST}: {e}"))?;
            self.chosen(&info, &archive.name, trusted, &digest)?
        };
        let signature = match key.map(|k| k.text()) {
            None => Signature::None,
            Some(key) if trusted => Signature::Trusted(key),
            Some(key) => Signature::Unknown(key),
        };
        let loads = chosen || trusted || self.answers.get(&digest).copied().unwrap_or(self.unanswered == Unanswered::Load);
        Ok(Judged { signature, digest, loads })
    }

    /// Whether the company chose this plugin; an error when it chose another one of its id.
    fn chosen(&self, plugin: &Info, place: &str, trusted: bool, digest: &str) -> Result<bool, String> {
        let mut entries = self.set.iter().filter(|e| e.id == plugin.id).peekable();
        if entries.peek().is_none() {
            return Ok(false);
        }
        if entries.any(|e| e.digest.as_ref().map_or(trusted && e.version == plugin.version, |d| d.trim().eq_ignore_ascii_case(digest))) {
            return Ok(true);
        }
        Err(coded(ErrorKind::Refused, tr_fmt!("Plugin {} {} in {} is not the one your company chose", plugin.id, plugin.version, place)))
    }

    fn judge(&self, plugin: &Candidate) -> Result<Verdict, String> {
        let loads = self.unanswered == Unanswered::Load;
        // Nothing to compare its files with: they may change, and may hold what has no digest (links of a work folder).
        if loads && !self.set.iter().any(|e| e.id == plugin.info.id) && !is_signed(&plugin.dir) {
            return Ok(Verdict::Load(may_change()));
        }
        let files = Files::read(&plugin.dir)?;
        let key = signer(&plugin.dir, &files)?;
        let trusted = key.is_some_and(|k| self.keys.contains(&k));
        let digest = files.digest().to_string();
        let load = move || Verdict::Load(Arc::new(move || files.unchanged()));
        // Before the signature: an older version the company once signed is not the one it chose.
        if self.chosen(&plugin.info, &plugin.dir.display().to_string(), trusted, &digest)? {
            return Ok(load());
        }
        let answer = self.answers.get(&digest).copied();
        if trusted || answer.unwrap_or(loads) {
            return Ok(load());
        }
        Ok(Verdict::Ask(Question { digest, unknown_key: key.map(|k| k.text()), declined: answer.is_some() }))
    }
}

impl Gate for Trust {
    fn verdict(&self, plugin: &Candidate) -> Verdict {
        self.judge(plugin).unwrap_or_else(Verdict::Refuse)
    }
}

#[cfg(test)]
mod tests;
