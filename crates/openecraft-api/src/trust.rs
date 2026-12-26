//! Whether an external plugin may start (roadmap 2.52). A program runs with the rights of the user from the first
//! `describe` on, so [`crate::Plugins::load_dir`] asks a [`Gate`] after it read `plugin.json` and before it starts
//! anything. The gate of the applications is in `openecraft-plugin-trust`.

use crate::Info;
use openecraft_i18n::{tr, tr_fmt};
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

/// What the signature of a plugin says. One that does not match the files is no state of its own: the plugin is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signature {
    None,
    /// It fits, but nobody here trusts its key.
    Unknown(String),
    Trusted(String),
}

/// The files of the plugin in a ZIP archive, by their paths below its folder there.
pub struct ArchiveFiles {
    /// The name of the archive, for messages.
    pub name: String,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Looks at the files of an archive before its module is read; an error refuses it.
pub type Judge<'a> = &'a dyn Fn(&ArchiveFiles) -> Result<Signature, String>;

/// The archive a plugin was loaded from, and what the user has to know of it.
#[derive(Clone, Debug)]
pub struct Archive {
    pub bytes: Vec<u8>,
    /// As the plugin says itself.
    pub author: String,
    pub signature: Signature,
    pub abilities: Abilities,
}

/// A plugin the gate held back; none of its programs was started.
#[derive(Clone, Debug)]
pub struct HeldBack {
    pub plugin: Candidate,
    pub question: Question,
}

/// A text of a plugin on one line, without characters that steer the output or turn its direction: it cannot look like a
/// line of the question it is shown in.
pub fn one_line(text: &str) -> String {
    let steers = |c: char| c.is_control() || matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    text.chars().map(|c| if steers(c) { ' ' } else { c }).collect()
}

/// [`one_line`], shortened: for a name, not for what is started.
pub fn brief(text: &str) -> String {
    const LONGEST: usize = 100;
    let text = one_line(text);
    if text.chars().count() <= LONGEST { text } else { text.chars().take(LONGEST).collect::<String>() + "…" }
}

/// Reads the plugin in the folder `dir`, without starting it; an error when it does not run with this API version.
pub fn candidate(dir: &Path) -> Result<Candidate, String> {
    let m = crate::external::manifest(dir)?;
    // Before it is shown: the id is part of a command the user may copy.
    named(&m.info)?;
    let abilities = m.abilities();
    Ok(Candidate { dir: dir.to_path_buf(), info: m.info, author: m.author, run: m.run, abilities })
}

/// Reads the WASM plugin of the ZIP archive `name`, without its module: what the user has to know before it is loaded
/// ([`crate::Plugins::load_archive`]). An error when it could not be loaded or `judge` refuses it.
pub fn archived(name: &str, bytes: Vec<u8>, judge: Judge) -> Result<(Info, Archive), String> {
    let (info, archive) = crate::external::External::describe_archive(name, bytes, judge)?;
    named(&info)?;
    Ok((info, archive))
}

fn named(info: &Info) -> Result<(), String> {
    if crate::is_snake_case(&info.id) { Ok(()) } else { Err(tr_fmt!("Plugin id '{}' is not snake_case", brief(&info.id))) }
}

#[cfg(test)]
mod tests;
