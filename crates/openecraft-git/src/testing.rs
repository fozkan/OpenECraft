//! A real repository for the tests.

use crate::git;
use crate::status::{status, FileChange, Status};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder of its own, removed at the end.
pub struct Repo(pub PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// A repository on the branch `start` without a commit; none on a computer without git.
    pub fn new(name: &str) -> Option<Repo> {
        // Counted: two tests that give the same name run at the same time.
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("openecraft-git-{name}-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a plant")).unwrap();
        let repo = Repo(dir);
        if let Err(e) = git(&repo.0, &["init", "-q"], None) {
            // CI always has git: there the test must run.
            assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
            eprintln!("skipped: no git on this computer ({e})");
            return None;
        }
        // Nothing of the user's own settings: name, signature and hooks.
        for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("tag.gpgsign", "false"), ("gpg.format", "openpgp"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
            repo.git(&["config", key, value]);
        }
        repo.git(&["checkout", "-q", "-b", "start"]);
        Some(repo)
    }

    pub fn git(&self, args: &[&str]) -> String {
        String::from_utf8_lossy(&git(&self.0, args, None).unwrap()).trim().to_string()
    }

    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// The folder of the tests: below the top, with a space in its name.
    pub fn folder(&self) -> PathBuf {
        self.0.join("a plant")
    }

    pub fn write(&self, name: &str, text: &str) {
        std::fs::write(self.folder().join(name), text).unwrap();
    }

    pub fn status(&self) -> Status {
        status(&self.folder()).unwrap()
    }

    pub fn files(&self) -> Vec<(String, FileChange)> {
        self.status().files.into_iter().collect()
    }

    /// Has git take the hooks from the repository's own folder, whatever the settings of the user say.
    pub fn own_hooks(&self) -> PathBuf {
        let hooks = self.0.join(".git").join("hooks");
        self.git(&["config", "core.hooksPath", &hooks.display().to_string()]);
        hooks
    }
}
