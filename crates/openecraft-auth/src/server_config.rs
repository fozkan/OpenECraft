//! Configuration file of a server (`--config`, TOML): the settings of its command line
//! options, keyed by the option names (`admin_user` for `--admin-user`). Options on the
//! command line or in the environment win over the file; relative paths in the file are
//! relative to the file. Unknown keys are refused, so that a misspelt setting does not go
//! unnoticed.

use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};

/// Reads the configuration file of a server.
pub fn load<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The settings of a configuration file's text.
pub fn parse<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    toml::from_str(text).map_err(|e| describe(text, &e))
}

/// Where and why a configuration file cannot be read. The error's own text quotes the line
/// and the value, which can be the access token, and the servers log it.
fn describe(text: &str, error: &toml::de::Error) -> String {
    let message = error.message();
    let reason = ["invalid type", "invalid value", "invalid length"]
        .into_iter()
        .find(|kind| message.starts_with(&format!("{kind}: ")))
        .map(|kind| message.rfind(", expected ").map_or(kind.to_string(), |at| format!("{kind}{}", &message[at..])))
        .unwrap_or_else(|| message.to_string());
    let Some(before) = error.span().and_then(|s| text.get(..s.start)) else { return reason };
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;
    format!("line {line}, column {column}: {reason}")
}

/// A path of the configuration file `config`, relative to the folder of the file.
pub fn relative_to(config: &Path, path: PathBuf) -> PathBuf {
    match config.parent() {
        Some(dir) if path.is_relative() => dir.join(path),
        _ => path,
    }
}

/// True if the secret option `flag` (e.g. `--token`) is given on the command line,
/// where other users of the machine can read it in the list of processes.
pub fn secret_on_command_line(args: impl IntoIterator<Item = String>, flag: &str) -> bool {
    args.into_iter().any(|a| a == flag || a.strip_prefix(flag).is_some_and(|rest| rest.starts_with('=')))
}

#[cfg(test)]
mod tests;
