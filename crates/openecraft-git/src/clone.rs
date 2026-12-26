//! A clone: the repository of an address in a new folder, with the projects in it. The address can start no program and
//! carries no sign-in, nothing the repository brings is run, and a clone that ends early leaves nothing behind.

use crate::repo::{git, git_command, rev_parse};
use crate::run::{cannot_write, Scratch};
use crate::sync::cancelled_text;
use openecraft_core::fsys::{display_path, resolved_path};
use openecraft_core::store::{is_split_index, layout};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// How often what a clone left is removed again, and the wait between: a program that was stopped can hold a file a moment.
const TRIES: usize = 20;
const WAIT: Duration = Duration::from_millis(250);

/// An address git may clone from.
#[derive(Clone, Debug, PartialEq)]
pub struct Address {
    text: String,
    /// The transports git may use for it, whatever its settings make of it.
    transports: &'static str,
}

/// Why a text is no [`Address`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Unknown,
    /// It holds a password, or a name that can be one.
    SignIn,
}

impl Refused {
    /// The reason, without the address.
    pub fn text(self) -> &'static str {
        match self {
            Refused::Unknown => tr("The address has to start with https:// or ssh://, or read user@server:path"),
            Refused::SignIn => tr("The address holds a sign-in (the part before the @), which would be kept in the repository: leave it out. Git asks for it with its credential helper"),
        }
    }
}

impl Address {
    /// `https://`, `ssh://` and `user@host:path` only: with others git runs a program the address names, or reads a folder.
    pub fn parse(text: &str) -> Result<Address, Refused> {
        let text = text.trim();
        if text.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
            return Err(Refused::Unknown);
        }
        let name = |name: &str| !name.is_empty() && !name.starts_with('-') && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
        let (user, host, path) = if let Some(rest) = text.strip_prefix("https://").or_else(|| text.strip_prefix("ssh://")) {
            let (server, path) = rest.split_once('/').ok_or(Refused::Unknown)?;
            let (user, host) = server.rsplit_once('@').map_or((None, server), |(user, host)| (Some(user), host));
            let (host, port) = host.split_once(':').unwrap_or((host, "0"));
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Refused::Unknown);
            }
            (user, host, path)
        } else if text.contains("://") || text.contains("::") {
            return Err(Refused::Unknown);
        } else {
            let (user, rest) = text.split_once('@').ok_or(Refused::Unknown)?;
            let (host, path) = rest.split_once(':').ok_or(Refused::Unknown)?;
            (Some(user), host, path)
        };
        // A token can stand in the place of the name; ssh needs a name there.
        if user.is_some_and(|user| user.contains(':') || text.starts_with("https://")) {
            return Err(Refused::SignIn);
        }
        if !user.is_none_or(name) || !name(host) || path.trim_matches('/').is_empty() || path.starts_with('-') || text.starts_with("https://") && path.contains(['?', '#']) {
            return Err(Refused::Unknown);
        }
        Ok(Address { text: text.to_string(), transports: "https:ssh" })
    }

    /// A repository in a folder, for tests.
    #[doc(hidden)]
    pub fn of_folder(folder: &Path) -> Address {
        Address { text: display_path(folder), transports: "file" }
    }

    /// The name of the repository, for the new folder.
    pub fn name(&self) -> String {
        let last = self.text.trim_end_matches('/').rsplit(['/', ':', '\\']).next().unwrap_or_default();
        last.strip_suffix(".git").unwrap_or(last).to_string()
    }
}

/// `text` without the sign-in of an address in it.
pub fn without_sign_in(text: &str) -> String {
    let text = crate::run::without_sign_in(text);
    // `user:password@host:path`
    match text.split_once('@') {
        Some((user, rest)) if !text.contains("://") => user.split_once(':').map_or(text.clone(), |(user, _)| format!("{user}@{rest}")),
        _ => text,
    }
}

/// What a clone made.
#[derive(Clone, Debug, PartialEq)]
pub struct Cloned {
    pub folder: PathBuf,
    /// The manifests and indexes of the projects in it.
    pub projects: Vec<PathBuf>,
    /// It names submodules, which were not fetched.
    pub submodules: bool,
}

/// The new folder `name` in `parent`; an error where it cannot be made.
pub fn target(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let mut parts = Path::new(name).components();
    if !matches!((parts.next(), parts.next()), (Some(Component::Normal(part)), None) if part == name) || name.contains(['/', '\\']) {
        return Err(tr("The new folder needs a name without / and \\").into());
    }
    if !parent.is_absolute() || !parent.is_dir() {
        return Err(tr_fmt!("There is no folder {}", display_path(parent)));
    }
    let target = parent.join(name);
    match target.symlink_metadata() {
        Ok(_) => Err(there(&target)),
        Err(_) => Ok(target),
    }
}

fn there(target: &Path) -> String {
    tr_fmt!("{} is there already: choose another name", display_path(target))
}

/// Clones `address` into the new folder `name` of `parent`. An error: what it made is removed again, unless it says so, and
/// nothing else is.
pub fn clone(address: &Address, parent: &Path, name: &str, cancelled: &dyn Fn() -> bool) -> Result<Cloned, String> {
    let target = target(parent, name)?;
    // Made here, not by git: so all of it is of this clone, also when another program makes one of that name now.
    std::fs::create_dir(&target).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { there(&target) } else { cannot_write(&target, &e) })?;
    fill(address, parent, &target, cancelled).map_err(|said| match remove(&target) {
        Ok(()) => said,
        Err(e) => [said, tr_fmt!("What was cloned until then could not be removed from {}: {}", display_path(&target), io_error(&e))].join("\n"),
    })
}

fn fill(address: &Address, parent: &Path, target: &Path, cancelled: &dyn Fn() -> bool) -> Result<Cloned, String> {
    // The user's own settings can name a folder of the work tree for the hooks. There is none below a file.
    let off = format!("core.hooksPath={}", target.join(".git").join("HEAD").display());
    let into = target.to_string_lossy();
    let args = ["-c", &off, "-c", "core.longpaths=true", "clone", "-q", "--no-recurse-submodules", "--origin", "origin", "--", &address.text, &into];
    let mut git = git_command(parent, &args);
    git.env("GIT_ALLOW_PROTOCOL", address.transports).env("SSH_ASKPASS_REQUIRE", "force");
    match Scratch::in_temp()?.run(git, b"", cancelled)? {
        None => return Err(cancelled_text()),
        Some(ended) if !ended.ok => return Err(ended.failed(&args)),
        Some(_) => {}
    }
    Ok(Cloned { folder: target.to_path_buf(), projects: projects(target)?, submodules: target.join(".gitmodules").is_file() })
}

/// The projects among the files of the repository at `top`.
fn projects(top: &Path) -> Result<Vec<PathBuf>, String> {
    let own = resolved_path(&top.join(".git"));
    let listed = git(top, &["ls-files", "-z"], None)?;
    let mut found = Vec::new();
    for name in String::from_utf8_lossy(&listed).split('\0') {
        let file = top.join(name);
        // A link can lead anywhere.
        if !(layout::is_manifest(&file) || is_split_index(&file)) || !file.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        // A folder can hold the files of a git folder, with settings of its own that git would use there.
        let dir = file.parent().unwrap_or(top);
        if rev_parse(dir, "--absolute-git-dir").is_ok_and(|used| resolved_path(Path::new(&used)) == own) {
            found.push(file);
        }
    }
    Ok(found)
}

fn remove(target: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::remove_dir_all(target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                tries += 1;
                if tries == TRIES {
                    return Err(e);
                }
                std::thread::sleep(WAIT);
            }
            _ => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
