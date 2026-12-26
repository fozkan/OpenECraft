//! Two git branches of a project folder merge through the merge driver `setup_git` registers (roadmap 3.12): the built
//! command line, run by a real git.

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
    // What it says is not translated.
    git.env("LC_ALL", "C");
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
