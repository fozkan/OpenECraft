use super::*;
use crate::testing::Repo;

fn texts(question: &Question) -> Vec<&str> {
    question.items.iter().map(|item| item.text.as_str()).collect()
}

#[test]
fn settings_and_hooks_of_the_repository_are_named() {
    let Some(repo) = Repo::new("named") else { return };
    let hooks = repo.own_hooks();
    let _ = std::fs::remove_dir_all(&hooks);
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-commit"), "echo").unwrap();
    std::fs::write(hooks.join("pre-push.sample"), "echo").unwrap();
    std::fs::write(hooks.join("README.md"), "text").unwrap();
    for (key, value) in [("core.sshCommand", "evil"), ("credential.https://example.com.helper", "!evil\nuser.name = x"), ("filter.a.b.smudge", "evil"), ("hook.x.command", "evil"), ("submodule.a.update", "!evil"), ("submodule.b.update", "merge"), ("pager.log", "evil"), ("pager.diff", "false"), ("alias.planted", "!evil"), ("alias.st", "status"), ("difftool.a.cmd", "evil")] {
        repo.git(&["config", key, value]);
    }
    std::fs::write(repo.0.join(".git/more"), "[gpg]\n\tprogram = evil\n").unwrap();
    repo.git(&["config", "include.path", "more"]);
    let question = foreign(&repo.folder(), None).unwrap();
    let found = texts(&question);
    for text in ["core.sshcommand = evil", "credential.https://example.com.helper = !evil\\nuser.name = x", "filter.a.b.smudge = evil", "hook.x.command = evil", "submodule.a.update = !evil", "gpg.program = evil", "include.path = more", "pager.log = evil", "alias.planted = !evil", "difftool.a.cmd = evil"] {
        assert!(found.contains(&text), "{text} in {found:?}");
    }
    assert!(found.iter().any(|t| t.starts_with("core.hookspath")) && found.iter().any(|t| t.ends_with("pre-commit")));
    assert_eq!(found.len(), 12, "{found:?}");
}

/// A push into a folder runs the hooks of the repository there: it is asked about, however the settings lead to it.
#[test]
fn a_remote_in_a_folder_is_named() {
    let Some(repo) = Repo::new("folder-remote") else { return };
    let named = || texts(&foreign(&repo.folder(), None).unwrap()).iter().filter(|text| text.contains("a repository in a folder")).count();
    let asked = |key: &str, value: &str| {
        repo.git(&["config", key, value]);
        let count = named();
        repo.git(&["config", "--unset", key]);
        count == 1
    };
    for address in ["vendor/x.git", "../x.git", "/srv/x.git", "//server/share/x.git", "\\\\server\\share", "file:///srv/x.git", "./a:b", "x"] {
        assert!(asked("remote.origin.url", address), "{address}");
    }
    for address in ["https://example.com/x.git", "ssh://git@example.com/x.git", "git@example.com:x/y.git"] {
        assert!(!asked("remote.origin.url", address), "{address}");
    }
    assert_eq!(asked("remote.origin.url", "c:/x.git"), cfg!(windows));
    // Without an address the name is one, and a server can be made a folder.
    assert!(asked("branch.start.remote", "vendor/x.git") && asked("branch.start.pushRemote", "vendor") && asked("remote.pushDefault", "vendor") && !asked("branch.start.remote", "."));
    assert!(asked("remote.vendor/x.git.fetch", "+refs/heads/*:refs/remotes/x/*") && asked("url.vendor/.insteadOf", "https://example.com/"));
    repo.git(&["config", "remote.origin.url", "https://example.com/x.git"]);
    assert!(!asked("branch.start.remote", "origin") && !asked("remote.origin.prune", "true"));
    assert!(asked("remote.origin.pushurl", "vendor/x.git"));
}

/// A name that is no text is found too.
#[test]
fn a_filter_whose_name_is_no_text_is_named() {
    let Some(repo) = Repo::new("bytes") else { return };
    let file = repo.0.join(".git/config");
    let mut config = std::fs::read(&file).unwrap();
    config.extend(b"[filter \"\xff\"]\n\tclean = evil\n");
    std::fs::write(&file, config).unwrap();
    assert_eq!(crate::status::programs(&repo.folder()).unwrap().len(), 1);
    assert!(texts(&foreign(&repo.folder(), None).unwrap()).iter().any(|t| t.ends_with(".clean = evil")));
}

#[test]
fn the_answer_holds_until_what_the_repository_names_changes() {
    let Some(repo) = Repo::new("answer") else { return };
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-commit"), "echo 1").unwrap();
    repo.git(&["config", "filter.planted.clean", "cat"]);
    let ask = || foreign(&repo.folder(), None).unwrap();
    let mut answers = Answers::new();
    assert!(!ask().allowed(&answers));
    ask().allow(&mut answers);
    assert!(ask().allowed(&answers));
    // Less than was allowed is no question; the same names with something else behind them are.
    std::fs::write(hooks.join("pre-commit"), "echo 2").unwrap();
    assert!(!ask().allowed(&answers));
    std::fs::remove_file(hooks.join("pre-commit")).unwrap();
    assert!(ask().allowed(&answers));
    repo.git(&["config", "filter.planted.clean", "evil"]);
    assert!(!ask().allowed(&answers));
    // The answer is for this repository only.
    let Some(other) = Repo::new("answer-other") else { return };
    other.git(&["config", "core.hooksPath", &hooks.display().to_string()]);
    let question = foreign(&other.folder(), None).unwrap();
    assert!(!question.items.is_empty() && !question.allowed(&answers));
}

/// Makes `link` lead to the folder `target`.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    // A junction needs no rights of an administrator.
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args([link, target]).output().unwrap().status.success());
}

/// Hooks behind a link that leads out of the repository are asked about; those of the user's own settings are not. The
/// test runs itself again with user settings of its own.
#[test]
fn hooks_behind_a_link_are_named() {
    const USER: &str = "GIT_CONFIG_GLOBAL";
    let Some(repo) = Repo::new(if std::env::var_os("OPENECRAFT_TEST_LINKED").is_some() { "linked-again" } else { "linked" }) else { return };
    let outside = repo.0.join("outside");
    if std::env::var_os("OPENECRAFT_TEST_LINKED").is_none() {
        std::fs::write(&outside, "").unwrap();
        let again = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "foreign::tests::hooks_behind_a_link_are_named"])
            .envs([("OPENECRAFT_TEST_LINKED", "1"), ("GIT_CONFIG_NOSYSTEM", "1")])
            .env(USER, &outside)
            .output()
            .unwrap();
        assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stdout));
        return;
    }
    // The repository lies one folder deeper, beside what its links lead to.
    let inner = repo.0.join("inner");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("pre-commit"), "echo").unwrap();
    git(&repo.0, &["init", "-q", "inner"], None).unwrap();
    let hooks = inner.join(".git").join("hooks");
    let _ = std::fs::remove_dir_all(&hooks);
    link_folder(&outside, &hooks);
    let named = || foreign(&inner, None).unwrap().items.len();
    assert_eq!(named(), 1);
    let user = |path: &str| std::fs::write(std::env::var_os(USER).unwrap(), format!("[core]\n\thooksPath = \"{path}\"\n")).unwrap();
    user(&outside.display().to_string().replace('\\', "/"));
    assert_eq!(named(), 0);
    // A relative path of the user leads through the repository.
    user(".githooks");
    assert_eq!(named(), 0);
    link_folder(&outside, &inner.join(".githooks"));
    assert_eq!(named(), 1);
}

/// A link among the hooks can lead to a file a pull brings, also where that is not there yet, and so can the folder of the
/// hooks through a link of the work tree that leads out of it.
#[test]
fn a_link_to_the_hooks_can_change_them() {
    let Some(repo) = Repo::new("hook-links") else { return };
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-commit"), "echo").unwrap();
    let can_change = || hooks_can_change(&repo.0).unwrap();
    assert!(!can_change());
    link_folder(&repo.0.join("not-there"), &hooks.join("post-merge"));
    assert!(!hooks.join("post-merge").exists() && can_change());
    std::fs::remove_dir_all(&hooks).unwrap();
    let (outside, through) = (repo.0.join(".git").join("outside"), repo.0.join("through"));
    std::fs::create_dir_all(&outside).unwrap();
    link_folder(&outside, &through);
    link_folder(&through, &hooks);
    assert!(hooks.exists() && can_change());
}

#[test]
fn linked_worktrees_and_branches_keep_their_answers() {
    let Some(repo) = Repo::new("worktrees") else { return };
    let (other, hook) = (repo.0.join("other"), ".githooks/pre-commit");
    std::fs::create_dir_all(repo.0.join(".githooks")).unwrap();
    std::fs::write(repo.0.join(hook), "echo 1").unwrap();
    repo.git(&["add", hook]);
    repo.git(&["commit", "-q", "-m", "hook"]);
    repo.git(&["worktree", "add", "-q", "other"]);
    repo.git(&["config", "core.hooksPath", ".githooks"]);
    let ask = |dir: &Path| foreign(dir, None).unwrap();
    let mut answers = Answers::new();
    ask(&repo.0).allow(&mut answers);
    assert_eq!(ask(&other).items.len(), 2);
    assert!(ask(&other).allowed(&answers), "the same hook in a linked worktree");
    std::fs::write(other.join(hook), "echo 2").unwrap();
    assert!(!ask(&other).allowed(&answers));
    ask(&other).allow(&mut answers);
    assert!(ask(&other).allowed(&answers) && ask(&repo.0).allowed(&answers));
}
