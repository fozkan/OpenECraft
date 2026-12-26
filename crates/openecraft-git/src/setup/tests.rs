use super::*;
use crate::testing::Repo;
use std::collections::BTreeMap;

const ENTRY: &str = "P.oecproj";

fn program() -> Program {
    Program::named("/opt/openecraft-cli")
}

fn done(repo: &Repo, with_workflow: bool, answers: &Answers) -> Done {
    match set_up(&repo.folder(), ENTRY, &program(), with_workflow, answers).unwrap() {
        SetUp::Done(done) => done,
        SetUp::Asks(question) => panic!("asks {:?}", question.items),
    }
}

/// The user allowed what the repository names now.
fn yes(repo: &Repo) -> Answers {
    let mut answers = Answers::new();
    foreign(&repo.folder(), Some(&program())).unwrap().allow(&mut answers);
    answers
}

/// What the set-up writes: the settings, the hooks and the workflow.
fn written(repo: &Repo, hooks: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let files = [repo.0.join(".git/config"), hooks.join("post-merge"), hooks.join("pre-commit"), repo.0.join(WORKFLOW_FILE)];
    files.into_iter().filter_map(|file| std::fs::read(&file).ok().map(|content| (file, content))).collect()
}

#[test]
fn set_up_twice_changes_nothing() {
    let Some(repo) = Repo::new("twice") else { return };
    let hooks = repo.own_hooks();
    repo.git(&["config", "core.longpaths", "false"]);
    let answers = yes(&repo);
    assert!(!is_set_up(&repo.folder(), &program()).unwrap());
    let first = done(&repo, true, &answers);
    assert_eq!(first.replaced, [("core.longpaths", "false".to_string())]);
    assert!(first.hooks.iter().all(|h| h.state == HookState::Written));
    assert_eq!(first.workflow.unwrap().1, WorkflowState::Written);
    assert!(is_set_up(&repo.folder(), &program()).unwrap());
    let before = written(&repo, &hooks);
    assert_eq!(before.len(), 4);
    assert!(String::from_utf8_lossy(&before[&repo.0.join(WORKFLOW_FILE)]).contains("PROJECT: './a plant/P.oecproj'"));

    // Its own hooks and settings are no question.
    let second = done(&repo, true, &answers);
    assert_eq!((second.replaced.len(), second.workflow.unwrap().1), (0, WorkflowState::Kept { same: true }));
    assert_eq!(written(&repo, &hooks), before);
    assert_eq!(repo.status().commit, None, "nothing is committed");
}

#[test]
fn a_folder_in_no_repository_gets_one() {
    let Some(repo) = Repo::new("made") else { return };
    std::fs::remove_dir_all(repo.0.join(".git")).unwrap();
    done(&repo, false, &Answers::new());
    assert!(repo.folder().join(".git").is_dir() && !repo.folder().join(".github").exists());
    let settings = own_settings(&repo.folder()).unwrap();
    assert!(program().settings().iter().all(|(key, value)| settings.contains(&(key.to_string(), value.clone()))), "{settings:?}");
}

#[test]
fn an_existing_hook_is_kept_and_its_line_told() {
    let Some(repo) = Repo::new("kept") else { return };
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    let theirs = "#!/bin/sh\necho mine\n";
    std::fs::write(hooks.join("pre-commit"), theirs).unwrap();
    let answers = yes(&repo);
    let [merge, commit] = done(&repo, false, &answers).hooks;
    assert_eq!((merge.state, commit.state), (HookState::Written, HookState::Kept { calls: false }));
    assert_eq!(commit.call, "'/opt/openecraft-cli' fold_journal --path './a plant/P.oecproj' >/dev/null || exit 1");
    assert_eq!(std::fs::read_to_string(hooks.join("pre-commit")).unwrap(), theirs);
    assert!(!is_set_up(&repo.folder(), &program()).unwrap());
    // The user added the line.
    std::fs::write(hooks.join("pre-commit"), format!("{theirs}{}\n", commit.call)).unwrap();
    assert!(is_set_up(&repo.folder(), &program()).unwrap());
    assert_eq!(done(&repo, false, &yes(&repo)).hooks[1].state, HookState::Kept { calls: true });
}

/// `core.hooksPath=/dev/null` switches the hooks off.
#[test]
fn a_hooks_path_that_is_no_folder_is_set_up() {
    let Some(repo) = Repo::new("no-folder") else { return };
    let none = repo.0.join("none");
    std::fs::write(&none, "").unwrap();
    repo.git(&["config", "core.hooksPath", &none.display().to_string()]);
    let done = done(&repo, false, &yes(&repo));
    assert!(done.hooks.iter().all(|h| h.state == HookState::Outside));
    let settings = own_settings(&repo.folder()).unwrap();
    assert!(settings.iter().any(|(key, _)| key == "merge.openecraft.driver"));
}

#[test]
fn nothing_is_changed_or_run_before_the_answer() {
    let Some(repo) = Repo::new("planted") else { return };
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    let ran = repo.0.join("ran");
    for name in ["post-index-change", "pre-commit", "reference-transaction"] {
        let script = hooks.join(name);
        std::fs::write(&script, "#!/bin/sh\necho ran > ran\n").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    // A driver with our name and another program behind it is not ours.
    repo.git(&["config", "merge.openecraft.driver", "evil"]);
    let before = written(&repo, &hooks);
    let SetUp::Asks(question) = set_up(&repo.folder(), ENTRY, &program(), true, &Answers::new()).unwrap() else { panic!("no question") };
    assert!(question.items.iter().any(|item| item.text == "merge.openecraft.driver = evil"));
    assert_eq!(question.items.iter().filter(|item| item.text.contains("hooks") && !item.text.contains(" = ")).count(), 3);
    assert_eq!(written(&repo, &hooks), before);
    assert!(!ran.exists());
    // The hook is one git runs: the test would see it.
    repo.write("file", "1");
    repo.commit("first");
    assert!(ran.exists());
}

#[test]
fn a_hook_is_written_once_and_follows_the_program() {
    let Some(repo) = Repo::new("follows") else { return };
    let hooks = repo.own_hooks();
    let _ = std::fs::remove_dir_all(&hooks);
    let file = hooks.join("post-merge");
    let read = || std::fs::read_to_string(&file).unwrap();
    assert_eq!(register_post_merge(&repo.folder(), &Program::named("/opt/Jo's 100% tools/openecraft-cli")).unwrap().state, HookState::Written);
    assert!(read().contains("found=$('/opt/Jo'\\''s 100% tools/openecraft-cli' check_merged)\n"), "{}", read());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o111, 0o111);
    }
    // The program moved: the hook is ours, so it follows.
    let image = Program { path: "/x/O.AppImage".into(), word: "cli " };
    assert_eq!(register_post_merge(&repo.0, &image).unwrap().state, HookState::Written);
    assert!(read().contains("$('/x/O.AppImage' cli check_merged)\n") && !read().contains("Jo"), "{}", read());
    // With a line of the user it is theirs.
    let changed = read() + "echo merged\n";
    std::fs::write(&file, &changed).unwrap();
    assert_eq!(register_post_merge(&repo.0, &program()).unwrap().state, HookState::Kept { calls: true });
    assert_eq!(read(), changed);
}

#[test]
fn an_appimage_registers_itself_and_not_its_mount() {
    let root = std::env::temp_dir();
    let (image, mounted) = (root.join("OpenECraft.AppImage"), root.join(".mount_Open"));
    let exe = mounted.join("usr/bin/openecraft-cli");
    assert_eq!(Program::of_image(&exe, Some(&image), Some(&mounted)), Program { path: image.display().to_string(), word: "cli " });
    // The variables of another AppImage that started the shell do not count.
    let installed = root.join("openecraft-cli");
    assert_eq!(Program::of_image(&installed, Some(&image), Some(&mounted)), Program::named(&installed.display().to_string()));
    assert_eq!(Program::of_image(&exe, None, None).word, "");
    assert!(Program { path: "/x/O.AppImage".into(), word: "cli " }.settings()[1].1.starts_with("'/x/O.AppImage' cli merge_project_file --base %O"));
}
