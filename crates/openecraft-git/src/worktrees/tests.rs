use super::*;
use crate::foreign::{foreign, Answers};
use crate::testing::Repo;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{journal, ProjectFolder};

/// A repository in a folder of its own, for the work trees beside it, with the project in its first commit.
struct Beside {
    around: PathBuf,
    repo: PathBuf,
    entry: String,
}

impl Drop for Beside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.around);
    }
}

impl Beside {
    fn new(name: &str) -> Option<Beside> {
        // The settings of the tests; it is moved below, so that nothing is removed at its old place.
        let made = Repo::new(name)?;
        ProjectFolder::create(&made.folder(), &demo_project()).unwrap();
        let entry = std::fs::read_dir(made.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
        made.commit("first");
        let around = made.0.with_extension("around");
        let _ = std::fs::remove_dir_all(&around);
        std::fs::create_dir_all(&around).unwrap();
        std::fs::rename(&made.0, around.join("repo")).unwrap();
        Some(Beside { repo: around.join("repo"), around, entry: entry.file_name().unwrap().to_str().unwrap().to_string() })
    }

    fn dir(&self) -> PathBuf {
        self.repo.join("a plant")
    }

    fn git(&self, args: &[&str]) -> String {
        String::from_utf8_lossy(&git(&self.repo, args, None).unwrap()).trim().to_string()
    }

    /// Runs `step` with every program of the repository allowed.
    fn with<T>(&self, step: impl FnOnce(&Order) -> Result<Asked<T>, String>) -> Result<T, String> {
        let (dir, mut answers) = (self.dir(), Answers::new());
        foreign(&dir, None).unwrap().allow(&mut answers);
        match step(&Order { dir: &dir, entry: &self.entry, program: None, answers: &answers })? {
            Asked::Done(done) => Ok(done),
            Asked::Asks(question) => panic!("asks {:?}", question.items),
        }
    }

    fn create(&self, name: &str) -> Result<Made, String> {
        self.with(|order| create(order, name, &|| false))
    }

    fn remove(&self, tree: &Path) -> Result<(), String> {
        self.with(|order| remove(order, tree, &|| false))
    }

    fn trees(&self) -> Vec<Tree> {
        trees(&self.dir()).unwrap()
    }
}

#[test]
fn a_branch_gets_a_folder_beside_the_repository() {
    let Some(b) = Beside::new("tree-create") else { return };
    std::fs::write(b.dir().join("mine.txt"), "1").unwrap();
    let made = b.create("agent/größe 1".replace(' ', "-").as_str()).unwrap();
    assert_eq!(made.note, None);
    assert_eq!(resolved_path(&made.folder), resolved_path(&b.around.join("repo-agent-größe-1").join("a plant")));
    ProjectFolder::open(&made.folder.join(&b.entry)).unwrap().load().unwrap();
    // The open project stays, and what is not committed stays with it.
    assert!(b.git(&["symbolic-ref", "--short", "HEAD"]) == "start" && b.dir().join("mine.txt").exists() && !made.folder.join("mine.txt").exists());
    let all = b.trees();
    assert!(all.len() == 1 && all[0].folder == made.folder && all[0].branch.as_deref() == Some("agent/größe-1") && !all[0].main, "{all:?}");
    // Seen from there, the one of the repository is the main one, and a new one lies beside it too.
    let there = trees(&made.folder).unwrap();
    assert!(there.len() == 1 && there[0].main);
    assert!(b.create("agent/größe-1").unwrap_err().contains("already"));
    assert!(b.create("agent-größe-1").unwrap_err().contains("another name"), "its folder is taken");
    assert!(b.create("-f").is_err() && b.create("a b").is_err());
    assert_eq!(b.trees().len(), 1);
}

/// git names the git folder of a submodule as its main work tree, which lies within the one of the repository around it.
#[test]
fn a_submodule_gets_the_folder_beside_its_own() {
    let Some(mut b) = Beside::new("tree-submodule") else { return };
    let outer = b.around.join("outer");
    git(&b.around, &["init", "-q", "outer"], None).unwrap();
    git(&outer, &["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", "../repo", "sub"], None).unwrap();
    b.repo = outer.join("sub");
    b.git(&["config", "core.hooksPath", "no-hooks"]);
    assert!(b.repo.join(".git").is_file() && b.trees().is_empty());
    let made = b.create("agent").unwrap();
    assert_eq!(resolved_path(&made.folder), resolved_path(&outer.join("sub-agent").join("a plant")));
    let there = trees(&made.folder).unwrap();
    assert!(there.len() == 1 && there[0].main && resolved_path(&there[0].folder) == resolved_path(&b.dir()), "{there:?}");
    b.remove(&b.trees()[0].top).unwrap();
    assert!(b.trees().is_empty() && b.dir().join(&b.entry).exists());
}

/// With a git folder elsewhere nothing leads from another work tree to the main one.
#[test]
fn a_main_work_tree_nobody_knows_is_not_listed() {
    let Some(b) = Beside::new("tree-separate") else { return };
    b.git(&["init", "-q", "--separate-git-dir=../apart.git"]);
    assert!(b.trees().is_empty());
    let made = b.create("agent").unwrap();
    assert_eq!(resolved_path(&made.folder), resolved_path(&b.around.join("repo-agent").join("a plant")));
    assert!(trees(&made.folder).unwrap().is_empty());
    assert_eq!(beside(&made.folder, "more").unwrap().file_name().unwrap(), "repo-agent-more");
}

#[test]
fn only_a_work_tree_with_nothing_to_lose_is_removed() {
    let Some(b) = Beside::new("tree-remove") else { return };
    let folder = b.create("agent").unwrap().folder;
    let top = b.trees()[0].top.clone();
    let refused = |what: &str| {
        let e = b.remove(&top).unwrap_err();
        assert!(e.contains(what) && folder.join(&b.entry).exists(), "{what}: {e}");
    };
    // The main one, that of the project and one that is none.
    assert!(b.remove(&b.repo).is_err() && b.remove(&b.around).is_err() && b.repo.exists());
    let file = folder.join("notes.txt");
    std::fs::write(&file, "1").unwrap();
    refused("not committed (a plant/notes.txt)");
    std::fs::remove_file(&file).unwrap();
    // git would delete these without a word.
    std::fs::create_dir_all(folder.join("output")).unwrap();
    std::fs::write(folder.join("output/plan.pdf"), "1").unwrap();
    refused("output/plan.pdf");
    std::fs::remove_dir_all(folder.join("output")).unwrap();
    // A journal that holds what the files lack, or that cannot be read.
    let line = folder.join(journal::DIR);
    std::fs::create_dir_all(&line).unwrap();
    let segment = line.join("1-2026-12-03-aaaa.jsonl");
    let edit = r#"{"v":1,"seq":1,"client":"1","session":"aaaa","time":"2026-12-03T14:05:09.120Z","front_end":"editor","command":"x","ops":["replace_project"]}"#;
    for content in [format!("{edit}\n"), "{ broken\n{ broken\n".to_string()] {
        std::fs::write(&segment, content).unwrap();
        refused("journal");
    }
    std::fs::remove_dir_all(&line).unwrap();
    git(&top, &["switch", "-q", "--detach"], None).unwrap();
    git(&top, &["commit", "-q", "--allow-empty", "-m", "loose"], None).unwrap();
    refused("on no branch");
    git(&top, &["switch", "-q", "agent"], None).unwrap();
    b.git(&["worktree", "lock", &top.to_string_lossy()]);
    refused("locked");
    b.git(&["worktree", "unlock", &top.to_string_lossy()]);
    // What the programs make again is no reason to keep it.
    std::fs::create_dir_all(folder.join(".cache")).unwrap();
    std::fs::write(folder.join(".cache/x"), "1").unwrap();
    b.remove(&top).unwrap();
    assert!(!top.exists() && b.trees().is_empty() && !b.git(&["rev-parse", "agent"]).is_empty(), "the branch stays");
}

/// A hook that fails is told; one that is stopped leaves the work tree, one git refuses to make leaves nothing.
#[test]
fn hooks_are_asked_about_and_a_failure_leaves_nothing() {
    let Some(b) = Beside::new("tree-hook") else { return };
    let hooks = b.repo.join(".git").join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    b.git(&["config", "core.hooksPath", &hooks.to_string_lossy()]);
    let hook = hooks.join("post-checkout");
    std::fs::write(&hook, "#!/bin/sh\necho no >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (dir, answers) = (b.dir(), Answers::new());
    let order = Order { dir: &dir, entry: &b.entry, program: None, answers: &answers };
    assert!(matches!(create(&order, "agent", &|| false), Ok(Asked::Asks(_))) && b.trees().is_empty());
    assert!(b.create("agent").unwrap().note.is_some_and(|note| note.contains("no")));
    let top = b.trees()[0].top.clone();
    assert!(matches!(remove(&order, &top, &|| false), Ok(Asked::Asks(_))) && top.exists());
    // Stopped while it writes the files.
    std::fs::remove_file(&hook).unwrap();
    std::fs::write(b.repo.join(".gitattributes"), "slow.txt filter=slow\n").unwrap();
    std::fs::write(b.repo.join("slow.txt"), "1").unwrap();
    b.git(&["add", "-A"]);
    b.git(&["commit", "-q", "-m", "slow"]);
    let started = b.repo.join(".git/started");
    b.git(&["config", "filter.slow.smudge", &format!("touch '{}'; sleep 60", started.to_string_lossy().replace('\\', "/"))]);
    let e = b.with(|order| create(order, "stopped", &|| started.exists())).unwrap_err();
    assert_eq!(e, "Cancelled");
    assert!(!b.around.join("repo-stopped").exists() && b.trees().len() == 1 && git(&b.repo, &["rev-parse", "--verify", "-q", "refs/heads/stopped"], None).is_err());
}

/// The commit has another hook than the folder, which was allowed.
#[test]
fn a_hook_of_the_commit_is_not_run_unasked() {
    let Some(b) = Beside::new("tree-late") else { return };
    b.git(&["config", "core.hooksPath", ".githooks"]);
    std::fs::create_dir_all(b.repo.join(".githooks")).unwrap();
    let ran = b.around.join("ran");
    std::fs::write(b.repo.join(".githooks/post-checkout"), format!("#!/bin/sh\ntouch '{}'\n", ran.to_string_lossy().replace('\\', "/"))).unwrap();
    b.git(&["add", "-A"]);
    b.git(&["add", "--chmod=+x", ".githooks"]);
    b.git(&["commit", "-q", "-m", "hook"]);
    std::fs::write(b.repo.join(".githooks/post-checkout"), "#!/bin/sh\n").unwrap();
    let made = b.create("agent").unwrap();
    assert!(made.note.is_some() && !ran.exists());
}
