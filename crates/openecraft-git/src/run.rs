//! Runs git so that it can be stopped with all it started, as a hook, a signature or a server can take for ever.

use crate::repo::git_path;
use openecraft_core::fsys::display_path;
use openecraft_i18n::{io_error, tr_fmt};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The files git reads from and writes into, in the folder of git: a program a hook leaves behind keeps a pipe open for
/// ever. They go at the end.
pub(crate) struct Scratch(PathBuf);

/// What git said.
pub(crate) struct Ended {
    pub ok: bool,
    pub out: String,
    err: String,
    status: String,
}

impl Ended {
    /// The error of the call with `args`.
    pub fn failed(&self, args: &[&str]) -> String {
        let said = [&self.err, &self.out].map(|text| shown(text)).into_iter().find(|text| !text.is_empty());
        let command = args.iter().find(|arg| !arg.starts_with('-') && !arg.contains('=')).unwrap_or(&"");
        tr_fmt!("git {} failed: {}", command, said.unwrap_or_else(|| self.status.clone()))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for end in ["", ".lock", ".in", ".out", ".err"] {
            let _ = std::fs::remove_file(self.file(end));
        }
    }
}

impl Scratch {
    /// Files under a name that no other window uses.
    pub fn new(dir: &Path) -> Result<Scratch, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("openecraft-run-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let file = git_path(dir, &name)?;
        std::path::absolute(&file).map(Scratch).map_err(|e| cannot_write(&file, &e))
    }

    /// The file with the ending `end`; without one it is free for an index.
    pub fn file(&self, end: &str) -> PathBuf {
        let mut name = self.0.clone().into_os_string();
        name.push(end);
        name.into()
    }

    /// Runs `git` with `input`; none: `cancelled` said so, and it was stopped.
    pub fn run(&self, mut git: Command, input: &[u8], cancelled: &dyn Fn() -> bool) -> Result<Option<Ended>, String> {
        let [given, out, err] = [".in", ".out", ".err"].map(|end| self.file(end));
        std::fs::write(&given, input).map_err(|e| cannot_write(&given, &e))?;
        let create = |file: &Path| File::create(file).map_err(|e| cannot_write(file, &e));
        git.env("GIT_TERMINAL_PROMPT", "0").stdin(File::open(&given).map_err(|e| cannot_write(&given, &e))?).stdout(create(&out)?).stderr(create(&err)?);
        // To stop it with all it starts.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut git, 0);
        let cannot = |e: std::io::Error| tr_fmt!("Cannot run git: {}", io_error(&e));
        let mut child = git.spawn().map_err(cannot)?;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(cannot)? {
                break status;
            }
            if cancelled() {
                stop(&mut child);
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let read = |file: &Path| std::fs::read(file).map(|content| String::from_utf8_lossy(&content).into_owned()).unwrap_or_default();
        Ok(Some(Ended { ok: status.success(), out: read(&out), err: read(&err), status: status.to_string() }))
    }
}

pub(crate) fn cannot_write(file: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot write {}: {}", display_path(file), io_error(e))
}

/// The end of what git or a hook said, as plain text and without the sign-in an address can hold.
fn shown(text: &str) -> String {
    const MOST: usize = 4000;
    let text = without_sign_in(text.trim());
    let start = text.char_indices().rev().nth(MOST - 1).map_or(0, |(at, _)| at);
    text[start..].chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

/// `text` without the user names and passwords of the addresses in it.
fn without_sign_in(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find("://") {
        let (before, address) = rest.split_at(at + 3);
        out.push_str(before);
        let host = address.find(|c: char| c == '/' || c.is_whitespace() || matches!(c, '\'' | '"')).unwrap_or(address.len());
        // A password can hold an @ itself.
        rest = &address[address[..host].rfind('@').map_or(0, |at| at + 1)..];
    }
    out + rest
}

/// Stops git with the hooks and programs it started.
fn stop(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).creation_flags(CREATE_NO_WINDOW).output();
    }
    #[cfg(unix)]
    {
        let signal = |name: &str| std::process::Command::new("kill").args([name, "--", &format!("-{}", child.id())]).output();
        // git removes its lock files on the first.
        let _ = signal("-TERM");
        std::thread::sleep(Duration::from_millis(500));
        let _ = signal("-KILL");
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests;
