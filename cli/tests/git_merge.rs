//! Two git branches of a project folder merge through the merge driver `setup_git` registers (roadmap 3.12), and the hook
//! it registers checks the merge (roadmap 3.31): the built command line, run by a real git.

use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs git in `dir`; whether it succeeded, and all it said.
fn git(dir: &Path, args: &[&str]) -> (bool, String) {
    let mut git = Command::new("git");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }
    // What it and the hook say is not translated.
    git.env("LC_ALL", "C").env("LANG", "C").env_remove("LC_MESSAGES");
    let out = git.arg("-C").arg(dir).args(args).output().expect("git runs");
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn done(dir: &Path, args: &[&str]) {
    let (ok, said) = git(dir, args);
    assert!(ok, "git {args:?}: {said}");
}

fn manifest(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

fn load(dir: &Path) -> Project {
    ProjectFolder::open(&manifest(dir)).unwrap().load().unwrap().project
}

/// Changes the project of the folder on the new git branch `name` of `from`.
fn change(dir: &Path, from: &str, name: &str, edit: impl FnOnce(&mut Project)) {
    done(dir, &["checkout", "-q", "-b", name, from]);
    let folder = ProjectFolder::open(&manifest(dir)).unwrap();
    let mut prj = folder.load().unwrap().project;
    edit(&mut prj);
    folder.save(&prj).unwrap();
    done(dir, &["add", "-A"]);
    done(dir, &["commit", "-q", "-m", name]);
}

/// Runs the command line on the project of the folder `dir`, as on a computer of its own that keeps its data in the
/// folder `computer`; its answer.
fn cli(dir: &Path, computer: &Path, args: &[&str]) -> serde_json::Value {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_openecraft-cli"));
    for home in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME", "HOME"] {
        cli.env(home, computer);
    }
    let out = cli.arg(args[0]).arg("--project").arg(manifest(dir)).args(&args[1..]).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn git_branches_merge_through_the_driver_that_setup_git_registers() {
    if let Err(e) = Command::new("git").arg("--version").output() {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return;
    }
    let root = std::env::temp_dir().join(format!("openecraft-git-merge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("plant");
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    done(&dir, &["init", "-q"]);
    // Nothing of the user's own settings: name, signature and hooks.
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
        done(&dir, &["config", key, value]);
    }
    // Called in the project folder, as the documentation says.
    let set = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).arg("setup_git").current_dir(&dir).output().unwrap();
    assert!(set.status.success(), "{}", String::from_utf8_lossy(&set.stderr));
    done(&dir, &["checkout", "-q", "-b", "start"]);
    done(&dir, &["add", "-A"]);
    done(&dir, &["commit", "-q", "-m", "start"]);
    let start = load(&dir);

    // Two symbols of one page, moved on two branches.
    change(&dir, "start", "a", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "start", "b", |p| p.pages[1].symbols[1].pos.x += 20.0);

    // The check before the merge, called where the environment names another repository, as in a hook of git.
    let other = root.join("other");
    std::fs::create_dir_all(&other).unwrap();
    done(&other, &["init", "-q"]);
    let check = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).args(["merge_check", "--theirs", "a", "--path"]).arg(&dir).env("GIT_DIR", other.join(".git")).env("GIT_INDEX_FILE", "no-index").output().unwrap();
    let said = String::from_utf8_lossy(&check.stdout);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    let found: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!((&found["findings"], &found["numbers_compared"]), (&serde_json::json!([]), &serde_json::json!(true)), "{said}");

    done(&dir, &["merge", "-q", "--no-edit", "a"]);
    let merged = load(&dir);
    let x = |p: &Project, s: usize| p.pages[1].symbols[s].pos.x;
    assert_eq!((x(&merged, 0), x(&merged, 1)), (x(&start, 0) + 10.0, x(&start, 1) + 20.0));

    // One value, changed on two branches.
    change(&dir, "start", "c", |p| p.pages[1].description = "C".into());
    change(&dir, "start", "d", |p| p.pages[1].description = "D".into());
    let (clean, said) = git(&dir, &["merge", "--no-edit", "c"]);
    assert!(!clean && said.contains("CONFLICT"), "{said}");
    assert!(said.contains("description"), "the driver names the place: {said}");
    assert_eq!(load(&dir).pages[1].description, "D", "the file is whole and keeps the value of the current branch");

    done(&dir, &["merge", "--abort"]);

    // A contactor placed on two branches with the same automatic tag: the merge is clean, the fix makes them two.
    let clients = || std::fs::read_dir(dir.join("data/clients")).into_iter().flatten().flatten().map(|e| e.file_name()).collect::<BTreeSet<_>>();
    let (before, mut taken) = (clients(), BTreeSet::new());
    for (branch, page, x) in [("e", 1, "300"), ("f", 2, "300")] {
        // Two computers can draw the same client number, which is a conflict of its own: the second draws again.
        for draw in 0.. {
            done(&dir, &["checkout", "-q", "-f", "-B", branch, "start"]);
            let _ = std::fs::remove_dir_all(root.join(branch));
            cli(&dir, &root.join(branch), &["place_symbol", "--page", &start.pages[page].name, "--symbol", "coil", "--x", x, "--y", "20"]);
            done(&dir, &["add", "-A"]);
            let own: BTreeSet<_> = clients().difference(&before).cloned().collect();
            if own.is_disjoint(&taken) {
                taken = own;
                break;
            }
            assert!(draw < 20, "always the client number {own:?}");
        }
        done(&dir, &["commit", "-q", "-m", branch]);
    }
    done(&dir, &["merge", "-q", "--no-edit", "e"]);
    let new = |p: &Project| p.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| start.pages.iter().all(|pg| pg.symbols.iter().all(|old| old.id != s.id))).map(|s| s.tag.clone()).collect::<Vec<_>>();
    let joined = new(&load(&dir));
    assert!(joined.len() == 2 && joined[0] == joined[1], "{joined:?}");
    let dry = cli(&dir, &root.join("f"), &["merge_renumber", "--dry_run", "true"]);
    assert_eq!(new(&load(&dir)), joined);
    let made = cli(&dir, &root.join("f"), &["merge_renumber"]);
    assert_eq!((&made["changed"], &made["left"]), (&dry["changed"], &serde_json::json!([])), "{made}");
    let apart = new(&load(&dir));
    // The branch `f` is ours, on the later page.
    assert!(apart[1] == joined[1] && made["changed"][0]["to"] == apart[0].as_str() && apart[0] != apart[1], "{apart:?} {made}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A repository in a folder of its own (the first path) with the project folder `plant` (the second) committed on the
/// branch `start`, set up by `setup_git`, whose hooks are its own whatever the settings of the user say. None on a
/// computer without git.
fn repository(name: &str) -> Option<(PathBuf, PathBuf)> {
    if let Err(e) = Command::new("git").arg("--version").output() {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return None;
    }
    let root = std::env::temp_dir().join(format!("openecraft-git-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let top = root.join("repository");
    let dir = top.join("plant");
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    done(&top, &["init", "-q"]);
    let hooks = top.join(".git").join("hooks").display().to_string();
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", hooks.as_str()), ("core.autocrlf", "false")] {
        done(&top, &["config", key, value]);
    }
    let set = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).arg("setup_git").current_dir(&dir).output().unwrap();
    assert!(set.status.success(), "{}", String::from_utf8_lossy(&set.stderr));
    done(&top, &["checkout", "-q", "-b", "start"]);
    done(&top, &["add", "-A"]);
    done(&top, &["commit", "-q", "-m", "start"]);
    Some((root, dir))
}

/// Merges as `args` say and gives what git and the hook said.
fn merge(dir: &Path, args: &[&str]) -> String {
    let (ok, said) = git(dir, &[&["merge", "--no-edit"], args].concat());
    assert!(ok, "git merge {args:?}: {said}");
    said
}

/// What `check_merged` lists for `path`, as the editor asks for it.
fn merged(path: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).args(["--lang", "en", "check_merged", "--path"]).arg(path).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

const FOUND: &str = "Both sides of the last merge";

#[test]
fn the_hook_lists_what_both_sides_of_a_finished_merge_touched() {
    let Some((root, dir)) = repository("hook") else { return };
    // Different properties of one symbol: the driver takes both without a word.
    change(&dir, "start", "a", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "start", "alone", |p| p.pages[1].symbols[2].pos.x += 10.0);
    change(&dir, "start", "b", |p| p.pages[1].symbols[0].label = "from b".into());
    let said = merge(&dir, &["a"]);
    assert!(said.contains(FOUND) && said.contains("plant/") && said.contains("different properties"), "{said}");
    // The same for the editor, by the manifest and by the folder.
    let found = merged(&manifest(&dir));
    assert!(found.starts_with(FOUND) && found.contains("different properties") && said.contains(found.lines().last().unwrap()), "{found}");
    assert!(merged(&dir).starts_with(FOUND));

    // A fast-forward to the merge brings it here too, as a pull of a merge made elsewhere does.
    done(&dir, &["checkout", "-q", "-b", "pulled", "start"]);
    let said = merge(&dir, &["b"]);
    assert!(said.contains("Fast-forward") && said.contains(FOUND), "{said}");
    done(&dir, &["commit", "-q", "--allow-empty", "-m", "next"]);
    assert_eq!(merged(&dir), "", "the next commit ends it");
    // One to a commit that is no merge has no two sides.
    done(&dir, &["checkout", "-q", "-b", "forward", "start"]);
    let said = merge(&dir, &["a"]);
    assert!(said.contains("Fast-forward") && !said.contains("last merge"), "{said}");

    // Another project of the repository, which only one side has, does not disturb.
    done(&dir, &["checkout", "-q", "-b", "two", "a"]);
    let top = dir.parent().unwrap();
    ProjectFolder::create(&top.join("second"), &demo_project()).unwrap();
    done(top, &["add", "-A"]);
    done(&dir, &["commit", "-q", "-m", "second"]);
    let said = merge(&dir, &["alone"]);
    assert!(!said.contains("last merge") && !said.contains("could not"), "{said}");

    // In a linked worktree, which shares the hook.
    let linked = root.join("linked");
    done(&dir, &["worktree", "add", "-q", "-b", "in-linked", linked.to_str().unwrap(), "a"]);
    change(&dir, "start", "c", |p| p.pages[1].symbols[0].label = "from c".into());
    let said = merge(&linked, &["c"]);
    assert!(said.contains(FOUND), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn squash_and_conflicted_merges_are_checked_against_the_right_sides() {
    let Some((root, dir)) = repository("squash") else { return };
    change(&dir, "start", "a", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "a", "a2", |p| p.pages[1].symbols[1].pos.x += 10.0);
    change(&dir, "start", "b", |p| p.pages[1].symbols[0].label = "from b".into());
    let said = merge(&dir, &["--squash", "a2"]);
    assert!(said.contains(FOUND) && said.contains("different properties"), "{said}");
    done(&dir, &["commit", "-q", "-m", "squashed"]);
    assert_eq!(merged(&dir), "", "a commit with one parent");

    // A merge that stopped: nothing is told while it is under way, also not the merge before it.
    change(&dir, "start", "c", |p| p.pages[1].description = "C".into());
    change(&dir, "b", "d", |p| p.pages[1].description = "D".into());
    merge(&dir, &["a"]);
    assert!(merged(&dir).starts_with(FOUND));
    let (clean, said) = git(&dir, &["merge", "--no-edit", "c"]);
    assert!(!clean && !said.contains(FOUND), "{said}");
    assert_eq!(merged(&dir), "");
    // git runs no hook post-merge for the commit that ends it; the editor asks all the same.
    done(&dir, &["add", "-A"]);
    done(&dir, &["commit", "-q", "--no-edit"]);
    let found = merged(&dir);
    assert!(found.starts_with(FOUND) && found.contains("description"), "{found}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_project_only_one_side_has_at_the_top_of_the_repository_is_no_failed_check() {
    let Some((root, _)) = repository("top") else { return };
    let top = root.join("top");
    std::fs::create_dir_all(&top).unwrap();
    done(&top, &["init", "-q"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
        done(&top, &["config", key, value]);
    }
    let commit = |name: &str| {
        done(&top, &["add", "-A"]);
        done(&top, &["commit", "-q", "-m", name]);
    };
    let readme = |text: &str| std::fs::write(top.join("README.md"), text).unwrap();
    done(&top, &["checkout", "-q", "-b", "start"]);
    readme("one");
    commit("start");
    done(&top, &["checkout", "-q", "-b", "a"]);
    let made = root.join("made");
    ProjectFolder::create(&made, &demo_project()).unwrap();
    for entry in std::fs::read_dir(&made).unwrap().flatten() {
        std::fs::rename(entry.path(), top.join(entry.file_name())).unwrap();
    }
    commit("a");
    done(&top, &["checkout", "-q", "-b", "b", "start"]);
    readme("two");
    commit("b");
    // From either side.
    merge(&top, &["a"]);
    assert_eq!((merged(&top), merged(&manifest(&top))), (String::new(), String::new()));
    done(&top, &["checkout", "-q", "-b", "other-way", "a"]);
    merge(&top, &["b^1"]);
    assert_eq!(merged(&top), "");

    // Renamed on one side and changed on the other: the two are not compared, which is told.
    let old = manifest(&top);
    done(&top, &["checkout", "-q", "-b", "renamed", "a"]);
    let new = top.join("renamed.oecproj");
    std::fs::rename(&old, &new).unwrap();
    commit("renamed");
    change(&top, "a", "changed", |p| p.pages[1].symbols[0].pos.x += 10.0);
    done(&top, &["merge", "-q", "--no-edit", "renamed"]);
    assert!(merged(&top).contains("could not be checked"), "{}", merged(&top));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn every_side_of_a_merge_of_several_branches_is_compared() {
    let Some((root, dir)) = repository("octopus") else { return };
    change(&dir, "start", "b", |p| p.pages[2].description = "from b".into());
    change(&dir, "start", "c", |p| p.pages[1].description = "from c".into());
    // The third parent and ours, which git merges as text: the merge is made by hand, as its strategy may refuse it.
    change(&dir, "start", "ours", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "start", "theirs", |p| p.pages[1].symbols[0].label = "from theirs".into());
    let octopus = |parents: [&str; 3]| {
        done(&dir, &["checkout", "-q", "--detach", parents[0]]);
        let (ok, commit) = git(&dir, &["commit-tree", "HEAD^{tree}", "-p", parents[0], "-p", parents[1], "-p", parents[2], "-m", "octopus"]);
        assert!(ok, "{commit}");
        done(&dir, &["checkout", "-q", "--detach", commit.trim()]);
        merged(&dir)
    };
    let found = octopus(["ours", "b", "theirs"]);
    assert!(found.starts_with(FOUND) && found.contains("(1/3)") && found.contains("different properties"), "{found}");
    let found = octopus(["b", "ours", "theirs"]);
    assert!(found.starts_with(FOUND) && found.contains("(2/3)") && found.contains("different properties"), "{found}");

    // By git itself, whose MERGE_HEAD names several while the hook runs, and as a squash merge.
    done(&dir, &["checkout", "-q", "-B", "all", "start"]);
    done(&dir, &["commit", "-q", "--allow-empty", "-m", "all"]);
    let said = merge(&dir, &["b", "c"]);
    assert!(!said.contains(FOUND) && !said.contains("could not be checked"), "{said}");
    done(&dir, &["checkout", "-q", "-B", "squashed", "ours"]);
    let git_dir = dir.parent().unwrap().join(".git");
    let id = |rev: &str| git(&dir, &["rev-parse", rev]).1.trim().to_string();
    std::fs::write(git_dir.join("SQUASH_MSG"), format!("Squashed commit of the following:\n\ncommit {}\n\n    b\n\ncommit {}\n\n    theirs\n", id("b"), id("theirs"))).unwrap();
    let found = merged(&dir);
    assert!(found.starts_with(FOUND) && found.contains("different properties"), "{found}");
    let _ = std::fs::remove_dir_all(&root);
}

/// Opening a folder in the editor runs the check, and the folder may come from anyone.
#[test]
fn a_prepared_repository_runs_no_program_when_the_editor_asks() {
    let Some((root, dir)) = repository("prepared") else { return };
    change(&dir, "start", "a", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "start", "b", |p| p.pages[1].symbols[0].label = "from b".into());
    merge(&dir, &["a"]);
    let ran = root.join("ran");
    let program = format!("echo ran >> '{}'; false", ran.display().to_string().replace('\\', "/"));
    let far = root.join("far").display().to_string();
    for (key, value) in [
        ("core.repositoryformatversion", "1"),
        ("extensions.partialClone", "far"),
        ("remote.far.promisor", "true"),
        ("remote.far.url", far.as_str()),
        ("remote.far.uploadpack", program.as_str()),
        ("protocol.allow", "always"),
        ("protocol.file.allow", "always"),
        ("core.fsmonitor", program.as_str()),
        ("core.pager", program.as_str()),
    ] {
        done(&dir, &["config", key, value]);
    }
    std::fs::create_dir_all(&far).unwrap();
    // An object the check reads is missing.
    let top = dir.parent().unwrap();
    let page = git(top, &["diff", "--name-only", "start", "a", "--", "plant/pages"]).1;
    let object = git(top, &["rev-parse", &format!("a:{}", page.lines().next().unwrap())]).1.trim().to_string();
    let file = top.join(".git/objects").join(&object[..2]).join(&object[2..]);
    // git marks it read only, which Windows does not delete.
    std::fs::rename(&file, root.join("object")).unwrap();
    let _ = std::fs::remove_file(&ran);
    let ask = |envs: &[(&str, &str)]| {
        let out = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).args(["--lang", "en", "check_merged", "--path"]).arg(manifest(&dir)).envs(envs.iter().copied()).output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("could not be checked"), "{out:?}");
        std::fs::read_to_string(&ran).unwrap_or_default()
    };
    // The variables of `openecraft_panes::io::last_merge`: together, and the one that git before 2.45 knows alone.
    assert_eq!(ask(&[("GIT_NO_LAZY_FETCH", "1"), ("GIT_ALLOW_PROTOCOL", "")]), "");
    assert_eq!(ask(&[("GIT_ALLOW_PROTOCOL", "")]), "");
    assert!(!ask(&[]).is_empty(), "without them git runs it: the test proves something");
    let _ = std::fs::remove_dir_all(&root);
}

/// The hook `pre-commit` of the editor's set-up (roadmap 3.29) in a repository with a project folder in a folder of its
/// own.
#[test]
fn a_commit_is_refused_while_the_journal_holds_changes() {
    use openecraft_core::engine::{journal::Line, ClientId, Origin, Txn};
    use openecraft_core::store::journal;
    let Some((root, dir)) = repository("pre-commit") else { return };
    let entry = manifest(&dir).file_name().unwrap().to_string_lossy().into_owned();
    let program = openecraft_git::setup::Program::installed(Path::new(env!("CARGO_BIN_EXE_openecraft-cli")));
    let hook = openecraft_git::setup::register_pre_commit(&dir, &entry, &program).unwrap();
    assert_eq!(hook.state, openecraft_git::setup::HookState::Written);
    // Nothing waits.
    std::fs::write(dir.join("notes.txt"), "1").unwrap();
    done(&dir, &["add", "-A"]);
    done(&dir, &["commit", "-q", "-m", "notes"]);
    // A program that ended before its fold left a line.
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, Vec::new());
    std::fs::create_dir_all(dir.join(journal::DIR)).unwrap();
    std::fs::write(dir.join(journal::DIR).join("1-2026-12-03-dead.jsonl"), Line::at(5, 1, "dead", &txn, 0).to_json()).unwrap();
    let (committed, said) = git(&dir, &["commit", "-q", "--allow-empty", "-m", "too early"]);
    assert!(!committed && !said.is_empty(), "{said}");
    // The line told for a hook of the user does the same.
    std::fs::write(&hook.file, format!("#!/bin/sh\n{}\necho mine\n", hook.call)).unwrap();
    assert!(!git(&dir, &["commit", "-q", "--allow-empty", "-m", "too early"]).0);
    std::fs::remove_dir_all(dir.join(journal::DIR)).unwrap();
    done(&dir, &["commit", "-q", "--allow-empty", "-m", "in time"]);
    let _ = std::fs::remove_dir_all(&root);
}
