use super::*;
use crate::foreign::{foreign, Answers};
use crate::testing::Repo;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, FolderStore, ProjectFolder, ProjectStore};

/// A repository with the project in its first commit on `start`.
fn repo(name: &str) -> Option<(Repo, String)> {
    let repo = Repo::new(name)?;
    let mut prj = demo_project();
    prj.info.id = Project::new_with_id().info.id;
    ProjectFolder::create(&repo.folder(), &prj).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    repo.commit("first");
    Some((repo, manifest.file_name().unwrap().to_str().unwrap().to_string()))
}

fn describe(repo: &Repo, entry: &str, text: &str) {
    let folder = ProjectFolder::open(&repo.folder().join(entry)).unwrap();
    let mut prj = folder.load().unwrap().project;
    prj.pages[1].description = text.into();
    folder.save(&prj).unwrap();
}

fn description(repo: &Repo, entry: &str) -> String {
    ProjectFolder::open(&repo.folder().join(entry)).unwrap().load().unwrap().project.pages[1].description.clone()
}

/// A branch with a page described as `text`; `start` is checked out afterwards.
fn branch_with(repo: &Repo, entry: &str, branch: &str, text: &str) -> String {
    repo.git(&["switch", "-q", "-c", branch]);
    describe(repo, entry, text);
    let commit = repo.commit(text);
    repo.git(&["switch", "-q", "start"]);
    commit
}

/// Runs `step` with every program of the repository allowed.
fn with<T>(repo: &Repo, entry: &str, step: impl FnOnce(&Order) -> Result<Asked<T>, String>) -> Result<T, String> {
    let (dir, mut answers) = (repo.folder(), Answers::new());
    foreign(&dir, None).unwrap().allow(&mut answers);
    match step(&Order { dir: &dir, entry, program: None, answers: &answers })? {
        Asked::Done(done) => Ok(done),
        Asked::Asks(question) => panic!("asks {:?}", question.items),
    }
}

fn local(name: &str) -> Branch {
    Branch { name: name.into(), remote: None, here: false, elsewhere: None }
}

fn switched(repo: &Repo, entry: &str, branch: &Branch) -> Result<Switched, String> {
    with(repo, entry, |order| switch(order, branch, &|| false))
}

#[test]
fn a_switch_that_changes_another_open_project_is_refused() {
    let Some((repo, entry)) = repo("switch-beside") else { return };
    branch_with(&repo, &entry, "other", "Other");
    let dir = repo.folder();
    let e = local("other").free_of(&dir, &[dir.join(&entry)]).unwrap_err();
    assert!(e.contains(&entry), "{e}");
    assert_eq!(local("other").free_of(&dir, &[dir.join("second").join("P.oecproj")]), Ok(()));
    assert_eq!(local("start").free_of(&dir, &[dir.join(&entry)]), Ok(()), "nothing changes");
}

fn created(repo: &Repo, entry: &str, name: &str) -> Result<Switched, String> {
    with(repo, entry, |order| create(order, name, &|| false))
}

fn deleted(repo: &Repo, entry: &str, name: &str) -> Result<String, String> {
    with(repo, entry, |order| delete(order, name, &|| false))
}

fn head(repo: &Repo) -> String {
    repo.git(&["symbolic-ref", "-q", "HEAD"]).trim_start_matches("refs/heads/").to_string()
}

const DONE: Result<Switched, String> = Ok(Switched::Done { note: None });

#[test]
fn a_switch_brings_the_project_of_the_other_branch_and_back() {
    let Some((repo, entry)) = repo("branch-switch") else { return };
    branch_with(&repo, &entry, "feature/größe", "Other");
    repo.write("mine.txt", "1");
    assert_eq!(switched(&repo, &entry, &local("feature/größe")), DONE);
    assert_eq!((head(&repo).as_str(), description(&repo, &entry).as_str()), ("feature/größe", "Other"));
    assert_eq!(repo.files(), [("mine.txt".to_string(), FileChange::Added)], "a file of the user stays");
    let names: Vec<(String, bool)> = branches(&repo.folder(), &[]).unwrap().into_iter().map(|b| (b.name, b.here)).collect();
    assert_eq!(names, [("feature/größe".to_string(), true), ("start".to_string(), false)]);
    assert_eq!(switched(&repo, &entry, &local("start")), DONE);
    assert_ne!(description(&repo, &entry), "Other");
}

#[test]
fn changes_that_are_not_committed_refuse_a_switch_and_go_to_a_new_branch() {
    let Some((repo, entry)) = repo("branch-dirty") else { return };
    branch_with(&repo, &entry, "other", "Other");
    describe(&repo, &entry, "Mine");
    assert_eq!(switched(&repo, &entry, &local("other")), Ok(Switched::NotCommitted));
    assert_eq!((head(&repo).as_str(), description(&repo, &entry).as_str()), ("start", "Mine"));
    assert_eq!(created(&repo, &entry, "mine"), DONE);
    assert_eq!((head(&repo).as_str(), description(&repo, &entry).as_str()), ("mine", "Mine"));
    assert!(!repo.files().is_empty(), "not committed still");
}

#[test]
fn names_are_checked_and_never_an_option() {
    let Some((repo, entry)) = repo("branch-names") else { return };
    repo.git(&["switch", "-q", "-c", "before"]);
    repo.git(&["switch", "-q", "start"]);
    for name in ["", "-f", "--orphan", "a b", "a..b", "a~1", "@{-1}", "@", "HEAD", "x.lock", "/x", "x/"] {
        let e = created(&repo, &entry, name).unwrap_err();
        assert!(e.contains("cannot be the name of a branch"), "{name}: {e}");
        assert!(switched(&repo, &entry, &local(name)).is_err() && deleted(&repo, &entry, name).is_err(), "{name}");
    }
    assert!(created(&repo, &entry, "Before").unwrap_err().contains("before already"));
    // Below a name that is a branch there is no other one: git says so.
    assert!(created(&repo, &entry, "before/x").is_err());
    for name in ["agent/größe-1", "ветка", "分支"] {
        assert_eq!(created(&repo, &entry, name), DONE);
        assert_eq!(head(&repo), name);
    }
    // A tag of the name does not take the place of the branch.
    describe(&repo, &entry, "Tagged");
    repo.commit("tagged");
    repo.git(&["tag", "before"]);
    assert_eq!(switched(&repo, &entry, &local("before")), DONE);
    assert_eq!(head(&repo), "before");
    assert_ne!(description(&repo, &entry), "Tagged");
}

#[test]
fn a_branch_of_the_remote_is_made_here_and_follows_it() {
    let Some((repo, entry)) = repo("branch-remote") else { return };
    branch_with(&repo, &entry, "team/theirs", "Theirs");
    let shared = repo.0.join(".git").join("shared.git");
    repo.git(&["init", "-q", "--bare", &shared.display().to_string()]);
    repo.git(&["remote", "add", "origin", &shared.display().to_string()]);
    repo.git(&["push", "-q", "origin", "team/theirs", "start"]);
    repo.git(&["branch", "-q", "-D", "team/theirs"]);
    repo.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/start"]);
    let found = branches(&repo.folder(), &["origin".into()]).unwrap();
    assert_eq!(found.iter().map(|b| (b.name.as_str(), b.remote.as_deref())).collect::<Vec<_>>(), [("start", None), ("team/theirs", Some("origin"))]);
    // One of this computer in another case would be taken for it.
    repo.git(&["branch", "-q", "Team/Theirs"]);
    assert!(switched(&repo, &entry, &found[1]).unwrap_err().contains("Team/Theirs already"));
    assert_eq!(head(&repo), "start");
    repo.git(&["branch", "-q", "-D", "Team/Theirs"]);
    // The name of a remote can hold a slash.
    let both = branches(&repo.folder(), &["origin".into(), "origin/team".into()]).unwrap();
    assert_eq!((both[1].name.as_str(), both[1].remote.as_deref()), ("theirs", Some("origin/team")), "the longest remote");
    assert_eq!(switched(&repo, &entry, &found[1]), DONE);
    assert_eq!(description(&repo, &entry), "Theirs");
    assert_eq!(repo.status().upstream.as_deref(), Some("origin/team/theirs"));
}

#[test]
fn a_branch_of_another_work_tree_stays_there() {
    let Some((repo, entry)) = repo("branch-tree") else { return };
    let tree = repo.0.join("tree");
    repo.git(&["worktree", "add", "-q", "-b", "agent", &tree.display().to_string()]);
    let agent = branches(&repo.folder(), &[]).unwrap().remove(0);
    assert!(agent.name == "agent" && !agent.here && agent.elsewhere.as_ref().is_some_and(|at| at.ends_with("/tree")), "{agent:?}");
    assert!(switched(&repo, &entry, &agent).is_err() && deleted(&repo, &entry, "agent").is_err());
    assert_eq!((head(&repo).as_str(), repo.git(&["rev-parse", "--verify", "agent"])), ("start", repo.git(&["rev-parse", "HEAD"])));
}

#[test]
fn a_branch_without_the_project_at_its_place_is_refused() {
    let Some((repo, entry)) = repo("branch-without") else { return };
    repo.git(&["switch", "-q", "-c", "moved"]);
    repo.git(&["mv", "a plant", "elsewhere"]);
    repo.commit("moved");
    repo.git(&["switch", "-q", "start"]);
    repo.git(&["switch", "-q", "--orphan", "empty"]);
    std::fs::write(repo.0.join("readme.txt"), "1").unwrap();
    repo.commit("nothing");
    repo.git(&["switch", "-q", "start"]);
    repo.git(&["switch", "-q", "-c", "broken"]);
    let pages = std::fs::read_dir(repo.folder().join("pages")).unwrap().flatten().map(|e| e.path()).find(|p| p.is_file()).unwrap();
    std::fs::write(pages, "{").unwrap();
    repo.commit("broken");
    repo.git(&["switch", "-q", "start"]);
    let e = |branch: &str| switched(&repo, &entry, &local(branch)).unwrap_err();
    assert!(e("moved").contains(&format!("(elsewhere/{entry})")), "{}", e("moved"));
    assert!(e("empty").contains("does not have this project"), "{}", e("empty"));
    assert!(e("broken").contains("cannot be opened"), "{}", e("broken"));
    assert!(e("gone").contains("Not a git revision"));
    assert!(head(&repo) == "start" && repo.files().is_empty());
}

#[test]
fn a_commit_on_no_branch_is_not_left_behind() {
    let Some((repo, entry)) = repo("branch-detached") else { return };
    repo.git(&["switch", "-q", "--detach"]);
    // The commit is that of a branch: nothing gets lost.
    assert_eq!(switched(&repo, &entry, &local("start")), DONE);
    repo.git(&["switch", "-q", "--detach"]);
    describe(&repo, &entry, "Loose");
    let loose = repo.commit("loose");
    assert!(switched(&repo, &entry, &local("start")).unwrap_err().contains("on no branch"));
    assert_eq!(created(&repo, &entry, "kept"), DONE);
    assert_eq!(repo.git(&["rev-parse", "kept"]), loose);
    assert_eq!(switched(&repo, &entry, &local("start")), DONE);
}

#[test]
fn a_merge_or_rebase_under_way_refuses_both() {
    let Some((repo, entry)) = repo("branch-merge") else { return };
    branch_with(&repo, &entry, "other", "Other");
    describe(&repo, &entry, "Mine");
    repo.commit("mine");
    for args in [["merge", "-q", "other"], ["rebase", "-q", "other"]] {
        assert!(crate::git(&repo.0, &args, None).is_err(), "a conflict");
        for e in [switched(&repo, &entry, &local("other")), created(&repo, &entry, "new")] {
            assert!(e.unwrap_err().contains("under way"));
        }
        repo.git(&[args[0], "--abort"]);
    }
}

#[test]
fn only_a_merged_branch_is_deleted() {
    let Some((repo, entry)) = repo("branch-delete") else { return };
    let commit = branch_with(&repo, &entry, "other", "Other");
    assert!(deleted(&repo, &entry, "other").unwrap_err().contains("not merged"));
    assert_eq!(repo.git(&["rev-parse", "other"]), commit);
    // Merged into the branch checked out, but not into its own upstream branch.
    repo.git(&["branch", "-q", "before"]);
    repo.git(&["merge", "-q", "--ff-only", "other"]);
    repo.git(&["branch", "-q", "--set-upstream-to=before", "other"]);
    assert!(deleted(&repo, &entry, "other").is_err());
    repo.git(&["branch", "-q", "--unset-upstream", "other"]);
    assert_eq!(deleted(&repo, &entry, "other").unwrap(), commit[..8]);
    assert!(deleted(&repo, &entry, "start").is_err(), "checked out");
    assert_eq!(branches(&repo.folder(), &[]).unwrap().len(), 2);
}

/// Files of the user are never written over, those git ignores included.
#[test]
fn a_file_in_the_way_refuses_the_switch() {
    let Some((repo, entry)) = repo("branch-way") else { return };
    repo.git(&["switch", "-q", "-c", "other"]);
    repo.write("notes.txt", "theirs");
    repo.write("ignored.txt", "theirs");
    repo.commit("notes");
    repo.git(&["switch", "-q", "start"]);
    std::fs::write(repo.0.join(".git/info/exclude"), "ignored.txt").unwrap();
    for name in ["notes.txt", "ignored.txt"] {
        repo.write(name, "mine");
        assert!(switched(&repo, &entry, &local("other")).unwrap_err().contains(name), "{name}");
        assert_eq!(std::fs::read_to_string(repo.folder().join(name)).unwrap(), "mine");
        std::fs::remove_file(repo.folder().join(name)).unwrap();
    }
    assert_eq!(switched(&repo, &entry, &local("other")), DONE);
}

/// A hook of the repository is asked about; one that fails after the switch is told with it, and Cancel ends it.
#[test]
fn a_hook_is_asked_about_and_does_not_undo_the_switch() {
    let Some((repo, entry)) = repo("branch-hook") else { return };
    branch_with(&repo, &entry, "other", "Other");
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = |text: &str| {
        let file = hooks.join("post-checkout");
        std::fs::write(&file, text).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    };
    hook("#!/bin/sh\necho no >&2\nexit 1\n");
    let (dir, answers) = (repo.folder(), Answers::new());
    let order = Order { dir: &dir, entry: &entry, program: None, answers: &answers };
    assert!(matches!(switch(&order, &local("other"), &|| false), Ok(Asked::Asks(_))));
    assert!(matches!(create(&order, "new", &|| false), Ok(Asked::Asks(_))) && matches!(delete(&order, "other", &|| false), Ok(Asked::Asks(_))));
    assert_eq!(head(&repo), "start", "nothing ran");
    let Switched::Done { note: Some(note) } = switched(&repo, &entry, &local("other")).unwrap() else { panic!("a note") };
    assert!(note.contains("no") && description(&repo, &entry) == "Other");
    hook("#!/bin/sh\ntouch started\nsleep 60\n");
    let started = repo.0.join("started");
    let done = with(&repo, &entry, |order| switch(order, &local("start"), &|| started.exists())).unwrap();
    assert!(matches!(done, Switched::Done { note: Some(_) }) && head(&repo) == "start" && description(&repo, &entry) != "Other");
}

/// Commits an executable hook in the folder `.githooks` of the work tree.
fn commit_hook(repo: &Repo, name: &str, text: &str) {
    std::fs::create_dir_all(repo.0.join(".githooks")).unwrap();
    std::fs::write(repo.0.join(".githooks").join(name), text).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["add", "--chmod=+x", ".githooks"]);
    repo.commit(name);
}

/// Hooks among the files of the branches: one that comes with the other branch does not run before it was asked about.
#[test]
fn a_hook_of_the_other_branch_is_asked_about_before_it_runs() {
    let Some((repo, entry)) = repo("branch-tree-hook") else { return };
    std::fs::write(repo.0.join(".git/info/exclude"), "ran*").unwrap();
    repo.git(&["config", "core.hooksPath", ".githooks"]);
    commit_hook(&repo, "pre-push", "#!/bin/sh\n");
    repo.git(&["switch", "-q", "-c", "other"]);
    commit_hook(&repo, "post-checkout", "#!/bin/sh\necho \"$@\" >> ran\n");
    repo.git(&["switch", "-q", "start"]);
    // One the settings name is asked about with them, and runs once.
    repo.git(&["config", "hook.named.command", "echo 1 >> ran-named; :"]);
    repo.git(&["config", "hook.named.event", "post-checkout"]);
    let read = |name: &str| std::fs::read_to_string(repo.0.join(name)).unwrap_or_default();
    let clear = || ["ran", "ran-named"].map(|name| std::fs::remove_file(repo.0.join(name)));
    let _ = clear();
    let Switched::Done { note: Some(note) } = switched(&repo, &entry, &local("other")).unwrap() else { panic!("a note") };
    assert!(note.contains("post-checkout was not run"), "{note}");
    assert_eq!((head(&repo).as_str(), read("ran").as_str()), ("other", ""));
    let mut answers = Answers::new();
    foreign(&repo.folder(), None).unwrap().allow(&mut answers);
    // There the hook is gone, and back it is known.
    assert_eq!(switched(&repo, &entry, &local("start")), DONE);
    assert_eq!(read("ran"), "");
    let _ = clear();
    let dir = repo.folder();
    let order = Order { dir: &dir, entry: &entry, program: None, answers: &answers };
    let Asked::Done(done) = switch(&order, &local("other"), &|| false).unwrap() else { panic!("asks") };
    assert_eq!(done, Switched::Done { note: None });
    assert_eq!(read("ran").trim(), format!("{} {} 1", repo.git(&["rev-parse", "start"]), repo.git(&["rev-parse", "other"])));
    assert!(read("ran-named").lines().count() <= 1, "git before 2.54 knows none");
}

/// A hook that a stopped switch brought does not run while the files are put back.
#[test]
fn putting_the_files_back_runs_no_hook() {
    let Some((repo, entry)) = repo("branch-back-hook") else { return };
    std::fs::write(repo.0.join(".git/info/exclude"), "ran").unwrap();
    repo.git(&["config", "core.hooksPath", ".githooks"]);
    // git writes in the order of the names: this file is changed before it is stopped, so it is checked out again.
    std::fs::write(repo.0.join(".early"), "1").unwrap();
    repo.commit("early");
    repo.git(&["switch", "-q", "-c", "other"]);
    std::fs::write(repo.0.join(".early"), "2").unwrap();
    repo.write("late.txt", "slow");
    std::fs::write(repo.0.join(".gitattributes"), "late.txt filter=slow\n").unwrap();
    commit_hook(&repo, "post-checkout", "#!/bin/sh\ntouch ran\n");
    repo.git(&["switch", "-q", "start"]);
    let _ = std::fs::remove_file(repo.0.join("ran"));
    let started = repo.0.join(".git/started");
    repo.git(&["config", "filter.slow.smudge", "touch .git/started; sleep 60"]);
    let e = with(&repo, &entry, |order| switch(order, &local("other"), &|| started.exists())).unwrap_err();
    assert_eq!(e, "Cancelled");
    assert!(repo.files().is_empty() && !repo.0.join("ran").exists(), "{:?}", repo.files());
}

/// Stopped halfway through its files, a switch is taken back.
#[test]
fn a_switch_stopped_in_the_files_puts_them_back() {
    let Some((repo, entry)) = repo("branch-stopped") else { return };
    branch_with(&repo, &entry, "other", "Other");
    repo.git(&["switch", "-q", "other"]);
    repo.write("late.txt", "slow");
    std::fs::write(repo.0.join(".gitattributes"), "late.txt filter=slow\n").unwrap();
    repo.commit("late");
    repo.git(&["switch", "-q", "start"]);
    let started = repo.0.join(".git/started");
    repo.git(&["config", "filter.slow.smudge", "touch .git/started; sleep 60"]);
    let e = with(&repo, &entry, |order| switch(order, &local("other"), &|| started.exists())).unwrap_err();
    assert_eq!(e, "Cancelled");
    assert!(head(&repo) == "start" && repo.files().is_empty() && description(&repo, &entry) != "Other", "{:?}", repo.files());
    assert!(!repo.0.join(".git/index.lock").exists());
}

#[test]
fn a_split_project_is_switched_too() {
    let Some(repo) = Repo::new("branch-split") else { return };
    let index = repo.folder().join("p.oecp");
    let mut prj = demo_project();
    FolderStore::create(&index, &prj).unwrap();
    repo.commit("first");
    repo.git(&["switch", "-q", "-c", "other"]);
    prj.pages[1].description = "Other".into();
    FolderStore::open(&index).unwrap().save(&prj).unwrap();
    repo.commit("other");
    assert_eq!(switched(&repo, "p.oecp", &local("start")), DONE);
    assert_ne!(FolderStore::open(&index).unwrap().load().unwrap().project.pages[1].description, "Other");
}
