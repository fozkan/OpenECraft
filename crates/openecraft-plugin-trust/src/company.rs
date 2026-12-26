//! The plugins a company chose for its computers and the keys it signs with: `plugins.json` beside the company's settings
//! file (roadmap 2.52). Who may write it is decided by the rights on that folder. A file that cannot be read trusts
//! nothing: its plugins then ask like any other.

use crate::gate::{Entry, Trust};
use crate::signature::PublicKey;
use openecraft_api::install::Installer;
use openecraft_api::trust::{candidate, Gate, Verdict};
use openecraft_api::{coded, is_snake_case, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};
use serde::Deserialize;
use std::path::Path;

/// The name of the file.
pub const FILE: &str = "plugins.json";

/// A plugin the company chose.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Chosen {
    pub id: String,
    /// Where it is installed from, a relative path from the folder of the file; empty: it is not installed by itself.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Company {
    pub plugins: Vec<Chosen>,
    pub keys: Vec<PublicKey>,
}

#[derive(Deserialize)]
struct Key {
    /// For who reads the file.
    #[serde(default, rename = "name")]
    _name: String,
    key: String,
}

#[derive(Deserialize)]
struct Kept {
    #[serde(default)]
    plugins: Vec<Chosen>,
    #[serde(default)]
    keys: Vec<Key>,
}

/// What [`Company::install`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The plugins installed, each with why the one installed before did not load.
    pub installed: Vec<(String, Option<String>)>,
    /// Why others are not installed.
    pub notes: Vec<String>,
}

impl Company {
    /// The company's file at `path`; nothing chosen when its folder has none. A folder that is missing and a file that
    /// cannot be read, or that has one wrong entry, are errors: nothing of it counts.
    pub fn read(path: &Path) -> Result<Company, String> {
        let folder = path.parent().unwrap_or(path);
        let read = match std::fs::read_to_string(path) {
            Ok(text) => Company::parse(&text, folder),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && folder.is_dir() => return Ok(Company::default()),
            Err(e) => Err(openecraft_i18n::io_error(&e).to_string()),
        };
        read.map_err(|e| tr_fmt!("The plugins your company chose cannot be read, so they are asked about like others: {}", format!("{}: {e}", path.display())))
    }

    fn parse(text: &str, folder: &Path) -> Result<Company, String> {
        let text = text.trim_start_matches('\u{feff}');
        // A list would be taken for the fields in their order.
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(text).map_err(|e| e.to_string())?;
        let kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut plugins: Vec<Chosen> = Vec::new();
        for mut p in kept.plugins {
            if !is_snake_case(&p.id) {
                return Err(tr_fmt!("Plugin id '{}' is not snake_case", p.id));
            }
            if plugins.iter().any(|o| o.id == p.id) {
                return Err(tr_fmt!("The plugin {} is named twice", p.id));
            }
            let is_digest = |d: &String| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit());
            p.digest = p.digest.map(|d| d.trim().to_string());
            p.version = p.version.trim().to_string();
            if p.digest.as_ref().is_some_and(|d| !is_digest(d)) || p.digest.is_none() && p.version.is_empty() {
                return Err(tr_fmt!("The plugin {} needs a digest, or a version and the signature of a key of the company", p.id));
            }
            let source = p.source.trim();
            // Beside the file, wherever the program was started. An address has a colon.
            p.source = if source.is_empty() || source.contains(':') || Path::new(source).has_root() { source.to_string() } else { folder.join(source).display().to_string() };
            plugins.push(p);
        }
        let keys = kept.keys.iter().map(|k| PublicKey::parse(&k.key)).collect::<Result<_, _>>()?;
        Ok(Company { plugins, keys })
    }

    /// `trust` with what the company chose.
    pub fn with(&self, trust: Trust) -> Trust {
        let entry = |p: &Chosen| Entry { id: p.id.clone(), version: p.version.clone(), digest: p.digest.clone() };
        Trust { set: self.plugins.iter().map(entry).collect(), keys: self.keys.clone(), ..trust }
    }

    /// Installs the plugins chosen that are missing or not the ones chosen. One that cannot be installed stops nothing and
    /// leaves what was there.
    pub fn install(&self, installer: &Installer<'static>) -> Outcome {
        let (trust, mut out) = (self.with(Trust::default()), Outcome::default());
        for p in self.plugins.iter().filter(|p| !p.source.is_empty()) {
            let dir = installer.plugin_dir(&p.id);
            let before = if dir.symlink_metadata().is_ok() {
                match candidate(&dir).map(|c| trust.verdict(&c)) {
                    Ok(Verdict::Load(_)) => continue,
                    Ok(Verdict::Refuse(e)) | Err(e) => Some(e),
                    Ok(Verdict::Ask(_)) => None,
                }
            } else {
                None
            };
            let fits = |dir: &Path| match trust.verdict(&candidate(dir)?) {
                Verdict::Load(_) => Ok(()),
                _ => Err(coded(ErrorKind::Refused, tr("its source holds another one than your company chose").to_string())),
            };
            let version = Some(p.version.as_str()).filter(|v| !v.is_empty());
            match installer.put(&p.id, &p.source, &p.folder, version, &fits) {
                Ok(_) => out.installed.push((p.id.clone(), before)),
                // Another program installed it meanwhile.
                Err(_) if fits(&dir).is_ok() => {}
                Err(e) => out.notes.push(tr_fmt!("The plugin {} your company chose is not installed: {}", p.id, e)),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
