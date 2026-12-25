//! Whether an external plugin may start (roadmap 2.52). A program runs with the rights of the user from the first
//! `describe` on, so [`crate::Plugins::load_dir`] asks a [`Gate`] after it read `plugin.json` and before it starts
//! anything. The gate of the applications is in `openecraft-plugin-trust`.

use crate::Info;
use openecraft_i18n::tr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a plugin may do once it is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abilities {
    /// A program: everything the user may, also outside OpENECraft.
    Everything,
    /// A WASM module: no files and no network, only what it declares to do with the open project.
    Sandbox { read: bool, edit: bool },
}

impl Abilities {
    pub fn text(self) -> &'static str {
        match self {
            Abilities::Everything => tr("It runs with your rights: it can read, change and send all files you have access to"),
            Abilities::Sandbox { edit: true, .. } => tr("It runs in a sandbox without files and network: it can read and change the open project"),
            Abilities::Sandbox { read: true, .. } => tr("It runs in a sandbox without files and network: it can read the open project"),
            Abilities::Sandbox { .. } => tr("It runs in a sandbox without files and network and does not see the project"),
        }
    }
}

/// A plugin that is to be loaded, as its `plugin.json` describes it: nothing here is proven.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub dir: PathBuf,
    pub info: Info,
    pub author: String,
    /// The command line that starts, none for a WASM module: its program may lie outside the plugin, where the digest does not reach.
    pub run: Vec<String>,
    pub abilities: Abilities,
}

/// Asked before every start of a program of the plugin: an error when its files are not those the gate looked at.
pub type Unchanged = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// For a plugin whose files may change while it is loaded.
pub fn may_change() -> Unchanged {
    Arc::new(|| Ok(()))
}

/// What the user has to know to answer for a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// Of all files of the plugin; the answer is bound to it.
    pub digest: String,
    /// The key of a signature that fits the files, but that nobody here trusts.
    pub unknown_key: Option<String>,
    /// The user answered no before.
    pub declined: bool,
}

pub enum Verdict {
    Load(Unchanged),
    /// Not loaded until the user answers.
    Ask(Question),
    /// Not loaded, whatever the user says.
    Refuse(String),
}

pub trait Gate {
    fn verdict(&self, plugin: &Candidate) -> Verdict;
}

impl<F: Fn(&Candidate) -> Verdict> Gate for F {
    fn verdict(&self, plugin: &Candidate) -> Verdict {
        self(plugin)
    }
}

/// A plugin the gate held back; none of its programs was started.
#[derive(Clone, Debug)]
pub struct HeldBack {
    pub plugin: Candidate,
    pub question: Question,
}

/// Reads the plugin in the folder `dir`, without starting it; an error when it does not run with this API version.
pub fn candidate(dir: &Path) -> Result<Candidate, String> {
    let m = crate::external::manifest(dir)?;
    let abilities = m.abilities();
    Ok(Candidate { dir: dir.to_path_buf(), info: m.info, author: m.author, run: m.run, abilities })
}

#[cfg(test)]
mod tests;
