//! The gate of the applications: the company set, signatures and the answers of the user, in this order.

use crate::files::Files;
use crate::signature::{is_signed, signer, signer_in_archive, PublicKey};
use openecraft_api::trust::{may_change, ArchiveFiles, Candidate, Gate, Question, Signature, Verdict};
use openecraft_api::{coded, ErrorKind};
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

    /// The signature of a plugin in an archive the user chose; one that does not match its files is refused as in a
    /// folder. Whether it is asked about is up to the front end: anything but [`Signature::Trusted`] is.
    pub fn archive(&self, archive: &ArchiveFiles) -> Result<Signature, String> {
        Ok(match signer_in_archive(archive)? {
            None => Signature::None,
            Some(key) if self.keys.contains(&key) => Signature::Trusted(key.text()),
            Some(key) => Signature::Unknown(key.text()),
        })
    }

    fn judge(&self, plugin: &Candidate) -> Result<Verdict, String> {
        let chosen: Vec<&Entry> = self.set.iter().filter(|e| e.id == plugin.info.id).collect();
        let loads = self.unanswered == Unanswered::Load;
        // Nothing to compare its files with: they may change, and may hold what has no digest (links of a work folder).
        if loads && chosen.is_empty() && !is_signed(&plugin.dir) {
            return Ok(Verdict::Load(may_change()));
        }
        let files = Files::read(&plugin.dir)?;
        let key = signer(&plugin.dir, &files)?;
        let trusted = key.is_some_and(|k| self.keys.contains(&k));
        let digest = files.digest().to_string();
        let load = move || Verdict::Load(Arc::new(move || files.unchanged()));
        // Before the signature: an older version the company once signed is not the one it chose.
        if !chosen.is_empty() {
            let is = |e: &&Entry| e.digest.as_ref().map_or(trusted && e.version == plugin.info.version, |d| d.trim().eq_ignore_ascii_case(&digest));
            if chosen.iter().any(is) {
                return Ok(load());
            }
            return Err(coded(ErrorKind::Refused, tr_fmt!("Plugin {} {} in {} is not the one your company chose", plugin.info.id, plugin.info.version, plugin.dir.display())));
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
