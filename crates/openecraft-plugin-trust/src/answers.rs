//! The answers of the user to the question of the gate, kept in a file of this computer. Each belongs to the digest of a
//! plugin: an update, or a changed file, is another plugin and asks again.

use openecraft_i18n::tr_fmt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub digest: String,
    pub trusted: bool,
    /// Which plugin it was, for who reads the file; only the digest counts.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    plugins: Vec<Answer>,
}

/// The answers of the file `path`, none while it is missing. One that cannot be read is an error, so that it is not
/// written over; without its answers every plugin asks.
pub fn read(path: &Path) -> Result<Vec<Answer>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<Kept>(&text).map(|k| k.plugins).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))),
    }
}

/// The answers as [`crate::Trust`] reads them.
pub fn by_digest(answers: &[Answer]) -> BTreeMap<String, bool> {
    answers.iter().map(|a| (a.digest.clone(), a.trusted)).collect()
}

/// Keeps `answer` in the file `path` in place of an earlier one for the same digest.
pub fn keep(path: &Path, answer: Answer) -> Result<(), String> {
    let mut plugins = read(path)?;
    plugins.retain(|a| a.digest != answer.digest);
    plugins.push(answer);
    write(path, plugins)
}

/// Turns every yes for the plugin `id` into a no and keeps `now`, the answer for its files as they are.
pub fn withdraw(path: &Path, id: &str, now: Option<Answer>) -> Result<(), String> {
    let mut plugins = read(path)?;
    plugins.retain(|a| now.as_ref().is_none_or(|n| n.digest != a.digest));
    plugins.iter_mut().filter(|a| a.id == id).for_each(|a| a.trusted = false);
    plugins.extend(now);
    write(path, plugins)
}

fn write(path: &Path, plugins: Vec<Answer>) -> Result<(), String> {
    let failed = |e: std::io::Error| tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    // Beside it and then in its place: a program that reads meanwhile sees no part of it.
    let new = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let written = std::fs::write(&new, serde_json::to_string_pretty(&Kept { plugins }).unwrap_or_default()).and_then(|()| std::fs::rename(&new, path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&new);
        failed(e)
    })
}

#[cfg(test)]
mod tests;
