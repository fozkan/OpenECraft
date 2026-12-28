use super::*;
use crate::setup::register_settings;
use crate::testing::Repo;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};

/// A merge driver that fails: every file it is asked for is a conflict and keeps our side.
fn driver() -> Program {
    Program::named("false")
}

/// A repository with the project in its first commit on `start`, whose upstream branch is the local branch `other`.
fn repo(name: &str) -> Option<(Repo, String)> {
    let repo = Repo::new(name)?;
    ProjectFolder::create(&repo.folder(), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    repo.commit("first");
    repo.git(&["branch", "other"]);
    repo.git(&["branch", "-q", "--set-upstream-to=other"]);
    register_settings(&repo.folder(), &driver()).unwrap();
    Some((repo, manifest.file_name().unwrap().to_str().unwrap().to_string()))
}

fn load(dir: &Path, entry: &str) -> Project {
    ProjectFolder::open(&dir.join(entry)).unwrap().load().unwrap().project
}

fn describe(dir: &Path, entry: &str, page: usize, text: &str) {
    let folder = ProjectFolder::open(&dir.join(entry)).unwrap();
    let mut prj = folder.load().unwrap().project;
    prj.pages[page].description = text.into();
    folder.save(&prj).unwrap();
}

/// A commit on `branch` with the description of a page; `start` is checked out afterwards.
fn commit_on(repo: &Repo, entry: &str, branch: &str, page: usize, text: &str) -> String {
    repo.git(&["checkout", "-q", branch]);
    describe(&repo.folder(), entry, page, text);
    let commit = repo.commit(text);
    repo.git(&["checkout", "-q", "start"]);
    commit
}

fn yes(dir: &Path) -> Answers {
    let mut answers = Answers::new();
    foreign(dir, Some(&driver())).unwrap().allow(&mut answers);
    answers
}

/// Runs `step` with every program allowed.
fn with<T>(dir: &Path, entry: &str, step: impl FnOnce(&Order) -> Result<Asked<T>, String>) -> Result<T, String> {
    let (program, answers) = (driver(), yes(dir));
    match step(&Order { dir, entry, program: Some(&program), answers: &answers })? {
        Asked::Done(done) => Ok(done),
        Asked::Asks(question) => panic!("asks {:?}", question.items),
    }
}

fn prepared(dir: &Path, entry: &str) -> Ready {
    match with(dir, entry, |order| prepare(order, &|| false)).unwrap() {
        Pull::Ready(ready) => ready,
        Pull::UpToDate => panic!("nothing to pull"),
    }
}

fn merged(dir: &Path, entry: &str, ready: &Ready, cancelled: &dyn Fn() -> bool) -> Result<Merged, String> {
    with(dir, entry, |order| merge(order, ready, cancelled))
}

fn scratches(repo: &Repo) -> usize {
    std::fs::read_dir(repo.0.join(".git")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("openecraft-run")).count()
}

#[test]
fn a_pull_that_changes_another_open_project_is_refused() {
    let Some((repo, entry)) = repo("sync-beside") else { return };
    let dir = repo.folder();
    commit_on(&repo, &entry, "other", 1, "Theirs");
    let ready = prepared(&dir, &entry);
    let e = ready.free_of(&dir, &[dir.join(&entry)]).unwrap_err();
    assert!(e.contains(&entry), "{e}");
    // One it does not change, and one outside the repository.
    assert_eq!(ready.free_of(&dir, &[dir.join("second").join("P.oecproj"), std::env::temp_dir().join("P.oecproj")]), Ok(()));
}

#[test]
fn a_branch_that_is_only_behind_moves_on() {
    let Some((repo, entry)) = repo("sync-behind") else { return };
    let dir = repo.folder();
    assert!(matches!(with(&dir, &entry, |order| prepare(order, &|| false)).unwrap(), Pull::UpToDate));
    let theirs = commit_on(&repo, &entry, "other", 1, "Theirs");
    // A file of the user that is in no commit stays.
    repo.write("mine.txt", "1");
    let ready = prepared(&dir, &entry);
    assert!(ready.check.is_none() && ready.theirs == theirs && ready.upstream == "other");
    assert_eq!(merged(&dir, &entry, &ready, &|| false).unwrap(), Merged::Done { commit: theirs[..8].into(), note: None });
    assert_eq!((repo.git(&["rev-parse", "HEAD"]), load(&dir, &entry).pages[1].description.as_str()), (theirs, "Theirs"));
    assert_eq!(repo.files(), [("mine.txt".to_string(), FileChange::Added)]);
    assert_eq!(scratches(&repo), 0);
}

#[test]
fn both_sides_are_checked_and_merged_into_one_commit_of_two() {
    let Some((repo, entry)) = repo("sync-both") else { return };
    let dir = repo.folder();
    let theirs = commit_on(&repo, &entry, "other", 1, "Theirs");
    let ours = commit_on(&repo, &entry, "start", 2, "Ours");
    let ready = prepared(&dir, &entry);
    assert_eq!(ready.check, Some(Ok(Vec::new())));
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), ours, "nothing changed yet");
    assert!(matches!(merged(&dir, &entry, &ready, &|| false).unwrap(), Merged::Done { note: None, .. }));
    assert_eq!(repo.git(&["rev-parse", "HEAD^1", "HEAD^2"]), format!("{ours}\n{theirs}"));
    let prj = load(&dir, &entry);
    assert_eq!((prj.pages[1].description.as_str(), prj.pages[2].description.as_str()), ("Theirs", "Ours"));
    // Checked against a commit that is not the last one any more.
    let e = merged(&dir, &entry, &ready, &|| false).unwrap_err();
    assert!(e.contains("another commit"), "{e}");
}

#[test]
fn a_conflict_leaves_the_merge_under_way_and_it_can_be_taken_back() {
    let Some((repo, entry)) = repo("sync-conflict") else { return };
    let dir = repo.folder();
    commit_on(&repo, &entry, "other", 1, "Theirs");
    let ours = commit_on(&repo, &entry, "start", 1, "Ours");
    let ready = prepared(&dir, &entry);
    let found = ready.check.clone().unwrap().unwrap();
    assert!(found.len() == 1 && found[0].conflict && !found[0].client, "{found:?}");
    let Merged::Stopped { files, until, .. } = merged(&dir, &entry, &ready, &|| false).unwrap() else { panic!("a conflict") };
    assert!(files.len() == 1 && files[0].starts_with("pages/"), "{files:?}");
    assert!(repo.status().under_way == Some(UnderWay::Merge) && until.is_file());
    // No second pull into it.
    assert!(with(&dir, &entry, |order| prepare(order, &|| false)).is_err_and(|e| e.contains("under way")));
    // A change since would be lost.
    let page = dir.join(&files[0]);
    let text = std::fs::read(&page).unwrap();
    std::fs::write(&page, "{}").unwrap();
    assert!(!can_take_back(&dir).unwrap());
    let e = with(&dir, &entry, take_back).unwrap_err();
    assert_eq!(e, changed_since());
    std::fs::write(&page, text).unwrap();
    assert!(can_take_back(&dir).unwrap());
    with(&dir, &entry, take_back).unwrap();
    assert_eq!((repo.git(&["rev-parse", "HEAD"]), repo.status().under_way, repo.files(), until.exists()), (ours, None, Vec::new(), false));
    assert_eq!(load(&dir, &entry).pages[1].description, "Ours");
    assert!(with(&dir, &entry, take_back).is_err());
}

#[test]
fn a_pull_is_refused_with_the_reason_and_changes_nothing() {
    let Some((repo, entry)) = repo("sync-refused") else { return };
    let dir = repo.folder();
    commit_on(&repo, &entry, "other", 1, "Theirs");
    let refused = || with(&dir, &entry, |order| prepare(order, &|| false)).map(|_| ()).unwrap_err();
    describe(&dir, &entry, 1, "Not committed");
    assert!(refused().contains("not committed"));
    assert_eq!(load(&dir, &entry).pages[1].description, "Not committed");
    repo.commit("ours");
    // Without the driver git would merge line by line.
    for (key, _) in driver().settings() {
        repo.git(&["config", "--unset-all", key]);
    }
    assert!(refused().contains("merge driver"));
    repo.git(&["checkout", "-q", "--detach"]);
    assert!(refused().contains("Without a branch"));
    repo.git(&["checkout", "-q", "start"]);
    repo.git(&["branch", "--unset-upstream"]);
    assert!(refused().contains("no upstream branch"));
    assert!(with(&dir, &entry, |order| push(order, None, &|| false)).unwrap_err().contains("no remote"));
    assert!(with(&dir, &entry, |order| fetch(order, None, &|| false)).unwrap_err().contains("no remote"));
}

/// A file git would write over: git refuses the merge, and the file stays.
#[test]
fn a_file_in_the_way_is_kept() {
    let Some((repo, entry)) = repo("sync-in-the-way") else { return };
    let dir = repo.folder();
    repo.git(&["checkout", "-q", "other"]);
    repo.write("notes.txt", "theirs");
    repo.commit("notes");
    repo.git(&["checkout", "-q", "start"]);
    repo.write("notes.txt", "mine");
    let ready = prepared(&dir, &entry);
    // An ignored one too, which git writes over by itself.
    for ignored in ["", "notes.txt"] {
        std::fs::create_dir_all(repo.0.join(".git/info")).unwrap();
        std::fs::write(repo.0.join(".git/info/exclude"), ignored).unwrap();
        let e = merged(&dir, &entry, &ready, &|| false).unwrap_err();
        assert!(e.contains("notes.txt"), "{e}");
        assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "mine");
    }
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), ready.head);
}

#[test]
fn a_hook_of_the_repository_is_asked_about_first() {
    let Some((repo, entry)) = repo("sync-asks") else { return };
    let dir = repo.folder();
    commit_on(&repo, &entry, "other", 1, "Theirs");
    let ready = prepared(&dir, &entry);
    let answers = yes(&dir);
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-push"), "#!/bin/sh\n").unwrap();
    let program = driver();
    let order = Order { dir: &dir, entry: &entry, program: Some(&program), answers: &answers };
    assert!(matches!(prepare(&order, &|| false), Ok(Asked::Asks(_))));
    assert!(matches!(merge(&order, &ready, &|| false), Ok(Asked::Asks(_))));
    assert!(matches!(fetch(&order, None, &|| false), Ok(Asked::Asks(_))));
    assert!(matches!(push(&order, None, &|| false), Ok(Asked::Asks(_))));
    assert!(matches!(take_back(&order), Ok(Asked::Asks(_))));
}

/// A file the user had changed before the merge is not of it: it is no reason to keep the merge, and it stays.
#[test]
fn a_merge_is_taken_back_beside_a_file_of_the_user() {
    let Some((repo, entry)) = repo("sync-beside-file") else { return };
    let dir = repo.folder();
    repo.write("notes.txt", "1");
    repo.commit("notes");
    commit_on(&repo, &entry, "other", 1, "Theirs");
    commit_on(&repo, &entry, "start", 1, "Ours");
    repo.write("notes.txt", "mine");
    let ready = prepared(&dir, &entry);
    assert!(matches!(merged(&dir, &entry, &ready, &|| false).unwrap(), Merged::Stopped { .. }));
    assert!(can_take_back(&dir).unwrap());
    // Staged, git would put it back.
    repo.git(&["add", "a plant/notes.txt"]);
    assert!(!can_take_back(&dir).unwrap());
    repo.git(&["reset", "-q", "--", "a plant/notes.txt"]);
    with(&dir, &entry, take_back).unwrap();
    assert_eq!(repo.files(), [("notes.txt".to_string(), FileChange::Changed)]);
    assert_eq!((repo.status().under_way, std::fs::read_to_string(dir.join("notes.txt")).unwrap().as_str()), (None, "mine"));
}

/// A hook that does not end is stopped, and the folder is as before the pull.
#[test]
fn a_cancelled_merge_leaves_nothing_behind() {
    let Some((repo, entry)) = repo("sync-cancel") else { return };
    let dir = repo.folder();
    commit_on(&repo, &entry, "other", 1, "Theirs");
    let ours = commit_on(&repo, &entry, "start", 2, "Ours");
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("commit-msg");
    std::fs::write(&hook, "#!/bin/sh\necho 1 > .git/started\nsleep 900\n").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let ready = prepared(&dir, &entry);
    let started = repo.0.join(".git/started");
    let start = Instant::now();
    let e = merged(&dir, &entry, &ready, &|| started.exists() || start.elapsed() > Duration::from_secs(400)).unwrap_err();
    assert!(started.exists() && e == cancelled_text(), "{e}");
    assert_eq!((repo.git(&["rev-parse", "HEAD"]), repo.status().under_way, repo.files()), (ours, None, Vec::new()));
    assert_eq!(load(&dir, &entry).pages[1].description, demo_project().pages[1].description);
    assert_eq!(scratches(&repo), 0);
}

/// git was stopped while it wrote the files: some are changed, some new, and the branch has not moved.
#[test]
fn files_half_changed_are_put_back_and_those_of_the_user_stay() {
    let Some((repo, _)) = repo("sync-half") else { return };
    repo.git(&["checkout", "-q", "other"]);
    for (name, text) in [("changed.txt", "2"), ("new.txt", "2"), ("staged.txt", "2")] {
        repo.write(name, text);
    }
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "start"]);
    repo.write("changed.txt", "1");
    repo.commit("ours");
    repo.write("mine.txt", "1");
    let before = status(&repo.0).unwrap().files;
    let names: BTreeSet<String> = ["changed.txt", "new.txt", "staged.txt"].iter().map(|n| format!("a plant/{n}")).collect();
    for name in ["changed.txt", "new.txt", "staged.txt"] {
        repo.write(name, "2");
    }
    repo.git(&["add", "a plant/staged.txt"]);
    restore(&repo.0, &names, &before).unwrap();
    assert_eq!(repo.files(), [("mine.txt".to_string(), FileChange::Added)]);
    assert_eq!(std::fs::read_to_string(repo.folder().join("changed.txt")).unwrap(), "1");
}

/// Neither ends in a wait: no server, and an address that names a command or looks like an option.
#[test]
fn no_network_and_no_command_of_an_address() {
    let Some(repo) = Repo::new("sync-address") else { return };
    let e = fetch_from(&repo.0, "http://me:secret@127.0.0.1:1/x.git", &|| false).unwrap_err();
    assert!(!e.contains("secret") && e.contains("127.0.0.1"), "{e}");
    repo.git(&["config", "protocol.ext.allow", "always"]);
    fetch_from(&repo.0, "ext::sh -c echo% 1% >% run.txt", &|| false).unwrap_err();
    fetch_from(&repo.0, "--upload-pack=echo 1 > run.txt", &|| false).unwrap_err();
    assert!(!repo.0.join("run.txt").exists());
}

#[test]
fn a_push_goes_to_the_branch_of_the_same_name() {
    let of = |names: &[&str], upstream: Option<(&str, &str)>, push: Option<&str>| Remotes { names: names.iter().map(|n| n.to_string()).collect(), upstream: upstream.map(|(r, b)| (r.into(), b.into())), push: push.map(Into::into), unused: false };
    let go = |remote: &str, new| Ok((remote.to_string(), new));
    assert_eq!(of(&["origin"], Some(("origin", "refs/heads/a/b")), None).target("a/b", None), go("origin", false));
    assert_eq!(of(&["origin"], None, None).target("a", None), go("origin", true));
    // Several: the user chooses, and only one that is there.
    let two = of(&["fork", "origin"], None, None);
    assert!(two.target("a", None).is_err_and(|e| e.contains("choose")) && two.target("a", Some("-x")).is_err());
    assert_eq!(two.target("a", Some("origin")), go("origin", true));
    assert_eq!(of(&["fork", "origin"], Some(("origin", "refs/heads/a")), Some("fork")).target("a", None), go("fork", false));
    assert!(of(&["origin"], Some(("origin", "refs/heads/main")), None).target("a", None).is_err_and(|e| e.contains("main")));
    assert!(of(&["origin"], Some((".", "refs/heads/a")), None).target("a", None).is_err());
    assert!(of(&[], None, None).target("a", Some("origin")).is_err_and(|e| e.contains("no remote")));
}

#[test]
fn a_refusal_for_missing_commits_is_told_from_one_of_the_remote() {
    assert!(is_refused("To x\n!\trefs/heads/a:refs/heads/a\t[rejected] (fetch first)\nDone\n"));
    assert!(!is_refused("To x\n!\trefs/heads/a:refs/heads/a\t[remote rejected] (pre-receive hook declined)\nDone\n"));
    assert!(!is_refused("To x\n*\trefs/heads/a:refs/heads/a\t[new branch]\nDone\n"));
}

/// A repository whose upstream branch `start` is in the bare repository `shared.git` beside it, and a second copy of it.
struct Shared {
    repo: Repo,
    entry: String,
}

impl Shared {
    fn new(name: &str) -> Option<Shared> {
        let (repo, entry) = repo(name)?;
        for (from, to) in [(".", "shared.git"), ("shared.git", "mine"), ("shared.git", "colleague")] {
            let mut args = vec!["clone", "-q", "-c", "core.autocrlf=false", "--branch", "start"];
            if to == "shared.git" {
                args.push("--bare");
            }
            repo.git(&[&args[..], &["--", from, to]].concat());
        }
        let shared = Shared { repo, entry };
        for copy in ["mine", "colleague"] {
            for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
                shared.git(copy, &["config", key, value]);
            }
            register_settings(&shared.dir(copy), &driver()).unwrap();
        }
        Some(shared)
    }

    fn dir(&self, copy: &str) -> PathBuf {
        self.repo.0.join(copy).join("a plant")
    }

    fn git(&self, copy: &str, args: &[&str]) -> String {
        String::from_utf8_lossy(&git(&self.repo.0.join(copy), args, None).unwrap()).trim().to_string()
    }

    fn commit(&self, copy: &str, page: usize, text: &str) -> String {
        describe(&self.dir(copy), &self.entry, page, text);
        self.git(copy, &["add", "-A"]);
        self.git(copy, &["commit", "-q", "-m", text]);
        self.git(copy, &["rev-parse", "HEAD"])
    }

    fn push(&self, copy: &str) -> Pushed {
        with(&self.dir(copy), &self.entry, |order| push(order, None, &|| false)).unwrap()
    }

    fn state(&self) -> Option<(u64, u64)> {
        status(&self.dir("mine")).unwrap().ahead_behind
    }
}

#[test]
fn a_remote_in_use_keeps_its_address() {
    let Some(shared) = Shared::new("sync-address-used") else { return };
    let before = shared.git("mine", &["remote", "get-url", "origin"]);
    let address = Address::parse("https://example.com/plant.git").ok().unwrap();
    let change = |order: &Order| set_remote(order, &address, true);
    assert!(with(&shared.dir("mine"), &shared.entry, change).unwrap_err().contains("meanwhile"));
    assert_eq!(shared.git("mine", &["remote", "get-url", "origin"]), before);
}

#[test]
fn a_push_sends_what_is_ahead() {
    let Some(shared) = Shared::new("sync-push") else { return };
    let ours = shared.commit("mine", 1, "Ours");
    assert_eq!(shared.state(), Some((1, 0)));
    assert_eq!(shared.push("mine"), Pushed::Done("origin".into()));
    assert_eq!((shared.state(), shared.git("shared.git", &["rev-parse", "start"])), (Some((0, 0)), ours));
}

/// The hooks of a remote in a folder run on this computer: nothing is sent before the user said yes.
#[test]
fn a_push_into_a_folder_is_asked_about() {
    let Some(shared) = Shared::new("sync-folder") else { return };
    let dir = shared.dir("mine");
    // All it names but the remote is allowed.
    let address = shared.git("mine", &["config", "remote.origin.url"]);
    shared.git("mine", &["config", "remote.origin.url", "https://example.com/x.git"]);
    let answers = yes(&dir);
    shared.git("mine", &["config", "remote.origin.url", &address]);
    shared.commit("mine", 1, "Ours");
    let program = driver();
    let order = Order { dir: &dir, entry: &shared.entry, program: Some(&program), answers: &answers };
    let Ok(Asked::Asks(question)) = push(&order, None, &|| false) else { panic!("asks") };
    assert!(question.items.iter().any(|item| item.text.starts_with("remote.origin.url = ")), "{:?}", question.items);
    assert_eq!(shared.state(), Some((1, 0)));
}

#[test]
fn a_fetch_tells_what_is_behind_and_a_pull_takes_it() {
    let Some(shared) = Shared::new("sync-fetch") else { return };
    let theirs = shared.commit("colleague", 1, "Theirs");
    shared.push("colleague");
    assert_eq!(shared.state(), Some((0, 0)), "as of the last fetch");
    let dir = shared.dir("mine");
    with(&dir, &shared.entry, |order| fetch(order, None, &|| false)).unwrap();
    assert_eq!(shared.state(), Some((0, 1)));
    let ready = prepared(&dir, &shared.entry);
    assert!(matches!(merged(&dir, &shared.entry, &ready, &|| false).unwrap(), Merged::Done { .. }));
    assert_eq!((shared.git("mine", &["rev-parse", "HEAD"]), load(&dir, &shared.entry).pages[1].description.as_str()), (theirs, "Theirs"));
}

#[test]
fn a_refused_push_goes_after_a_pull_that_merges() {
    let Some(shared) = Shared::new("sync-diverged") else { return };
    let theirs = shared.commit("colleague", 1, "Theirs");
    shared.push("colleague");
    shared.commit("mine", 2, "Ours");
    assert!(matches!(shared.push("mine"), Pushed::Refused(_)));
    assert_eq!(shared.git("shared.git", &["rev-parse", "start"]), theirs, "nothing was forced");
    let dir = shared.dir("mine");
    let ready = prepared(&dir, &shared.entry);
    assert_eq!(ready.check, Some(Ok(Vec::new())));
    merged(&dir, &shared.entry, &ready, &|| false).unwrap();
    assert_eq!(shared.push("mine"), Pushed::Done("origin".into()));
    let prj = load(&dir, &shared.entry);
    assert_eq!((prj.pages[1].description.as_str(), prj.pages[2].description.as_str()), ("Theirs", "Ours"));
}

#[test]
fn the_first_push_of_a_branch_sets_its_upstream_branch() {
    let Some(shared) = Shared::new("sync-first") else { return };
    shared.git("mine", &["checkout", "-q", "-b", "new/one"]);
    assert_eq!(shared.push("mine"), Pushed::Done("origin".into()));
    assert_eq!(status(&shared.dir("mine")).unwrap().upstream.as_deref(), Some("origin/new/one"));
}

/// The remote is gone, as without a network: a message, and nothing changed.
#[test]
fn a_remote_that_cannot_be_reached_changes_nothing() {
    let Some(shared) = Shared::new("sync-gone") else { return };
    let ours = shared.commit("mine", 1, "Ours");
    std::fs::rename(shared.repo.0.join("shared.git"), shared.repo.0.join("moved.git")).unwrap();
    let (dir, entry) = (shared.dir("mine"), &shared.entry);
    assert!(with(&dir, entry, |order| fetch(order, None, &|| false)).is_err());
    assert!(with(&dir, entry, |order| prepare(order, &|| false)).is_err());
    assert!(with(&dir, entry, |order| push(order, None, &|| false)).is_err());
    assert_eq!((shared.git("mine", &["rev-parse", "HEAD"]), shared.state()), (ours, Some((1, 0))));
}

/// Commits an executable hook in the folder `.githooks` of the work tree.
fn commit_hook(repo: &Repo, name: &str, text: &str) -> String {
    std::fs::create_dir_all(repo.0.join(".githooks")).unwrap();
    let hook = repo.0.join(".githooks").join(name);
    std::fs::write(&hook, text).unwrap();
    // git on Unix runs only executable hooks, and the index alone does not change the file.
    #[cfg(unix)]
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["add", "--chmod=+x", ".githooks"]);
    repo.commit(name)
}

/// Hooks among the files of the repository, of which `other` brings `hooks`; each of them notes that it ran.
fn repo_with_hooks(name: &str, hooks: &[&str]) -> Option<(Repo, String)> {
    let (repo, entry) = repo(name)?;
    std::fs::write(repo.0.join(".git/info/exclude"), "ran").unwrap();
    repo.git(&["config", "core.hooksPath", ".githooks"]);
    repo.git(&["checkout", "-q", "other"]);
    describe(&repo.folder(), &entry, 1, "Theirs");
    repo.commit("theirs");
    for hook in hooks {
        commit_hook(&repo, hook, &format!("#!/bin/sh\necho {hook} >> ran\n"));
    }
    repo.git(&["checkout", "-q", "start"]);
    let _ = std::fs::remove_file(repo.0.join("ran"));
    Some((repo, entry))
}

fn ran(repo: &Repo) -> Vec<String> {
    std::fs::read_to_string(repo.0.join("ran")).unwrap_or_default().lines().map(str::to_string).collect()
}

/// Pulls with `answers`, and with a yes after the question; before it nothing ran and nothing changed.
fn asked_then_merged(repo: &Repo, entry: &str, hooks: &[&str]) -> Merged {
    let (dir, program, mut answers) = (repo.folder(), driver(), yes(&repo.folder()));
    let ready = prepared(&dir, entry);
    repo.write("mine.txt", "1");
    let before = (repo.git(&["rev-parse", "HEAD"]), repo.files());
    let Ok(Asked::Asks(question)) = merge(&Order { dir: &dir, entry, program: Some(&program), answers: &answers }, &ready, &|| false) else { panic!("asks") };
    for hook in hooks {
        assert!(question.items.iter().any(|item| item.text.contains(&format!("{hook} (as the pull brings it")) && item.text.contains(&ready.theirs[..8])), "{hook}: {:?}", question.items);
    }
    assert_eq!((ran(repo), repo.status().under_way), (Vec::new(), None));
    assert_eq!((repo.git(&["rev-parse", "HEAD"]), repo.files()), before);
    assert!(!repo.0.join(".githooks").join(hooks[0]).exists());
    question.allow(&mut answers);
    match merge(&Order { dir: &dir, entry, program: Some(&program), answers: &answers }, &ready, &|| false).unwrap() {
        Asked::Done(done) => done,
        Asked::Asks(question) => panic!("asks again {:?}", question.items),
    }
}

/// A branch that only moves on: `post-merge` comes with the files.
#[test]
fn a_hook_a_pull_brings_is_asked_about_before_it_runs() {
    let hooks = ["post-merge"];
    let Some((repo, entry)) = repo_with_hooks("sync-tree-hook", &hooks) else { return };
    let theirs = repo.git(&["rev-parse", "other"]);
    assert_eq!(asked_then_merged(&repo, &entry, &hooks), Merged::Done { commit: theirs[..8].into(), note: None });
    assert_eq!((ran(&repo), repo.git(&["rev-parse", "HEAD"])), (vec!["post-merge".to_string()], theirs));
}

/// The hook is a link in the folder of git to a file only the other side has.
#[test]
fn a_hook_that_links_to_a_file_a_pull_brings_is_asked_about() {
    let hooks = ["post-merge"];
    let Some((repo, entry)) = repo_with_hooks("sync-link-hook", &hooks) else { return };
    let own = repo.own_hooks();
    std::fs::create_dir_all(&own).unwrap();
    let (target, link) = (Path::new("../../.githooks/post-merge"), own.join("post-merge"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    // Windows follows a link only by `\`.
    if std::os::windows::fs::symlink_file(target.components().collect::<std::path::PathBuf>(), link).is_err() {
        eprintln!("skipped: no right to make links on this computer");
        return;
    }
    assert!(matches!(asked_then_merged(&repo, &entry, &hooks), Merged::Done { note: None, .. }));
    assert_eq!(ran(&repo), hooks);
}

/// A merge with a commit: all of its hooks run, once, after the yes.
#[test]
fn the_hooks_of_a_merge_are_asked_about_and_none_is_left_out() {
    let hooks = ["pre-merge-commit", "prepare-commit-msg", "commit-msg", "post-merge"];
    let Some((repo, entry)) = repo_with_hooks("sync-tree-hooks", &hooks) else { return };
    let ours = commit_on(&repo, &entry, "start", 2, "Ours");
    let done = asked_then_merged(&repo, &entry, &hooks);
    assert!(matches!(done, Merged::Done { note: None, .. }), "{done:?}");
    assert_eq!(ran(&repo), hooks);
    assert_eq!(repo.git(&["rev-parse", "HEAD^1", "HEAD^2"]), format!("{ours}\n{}", repo.git(&["rev-parse", "other"])));
}

/// The check of a hook that was allowed still refuses the merge.
#[test]
fn an_allowed_hook_of_the_work_tree_still_checks_the_merge() {
    let Some((repo, entry)) = repo_with_hooks("sync-tree-check", &[]) else { return };
    commit_hook(&repo, "commit-msg", "#!/bin/sh\n[ ! -f .git/MERGE_HEAD ] || { echo refused >&2; exit 1; }\n");
    let dir = repo.folder();
    let ready = prepared(&dir, &entry);
    let Merged::Stopped { files, said, .. } = merged(&dir, &entry, &ready, &|| false).unwrap() else { panic!("refused") };
    assert!(files.is_empty() && said.contains("refused"), "{said}");
}

/// With conflicts git runs no hook, and to take the merge back none has to be allowed that it brought.
#[test]
fn a_merge_with_conflicts_runs_no_hook_it_brings() {
    let Some((repo, entry)) = repo_with_hooks("sync-tree-conflict", &["post-merge", "post-index-change", "reference-transaction"]) else { return };
    let ours = commit_on(&repo, &entry, "start", 1, "Ours");
    let (dir, program, answers) = (repo.folder(), driver(), yes(&repo.folder()));
    let ready = prepared(&dir, &entry);
    let order = Order { dir: &dir, entry: &entry, program: Some(&program), answers: &answers };
    assert!(matches!(merge(&order, &ready, &|| false), Ok(Asked::Done(Merged::Stopped { .. }))));
    assert!(matches!(take_back(&order), Ok(Asked::Done(()))));
    assert_eq!((ran(&repo), repo.git(&["rev-parse", "HEAD"]), repo.files()), (Vec::new(), ours, Vec::new()));
}

/// A settings file of the work tree can name any program: a pull does not change it.
#[test]
fn a_pull_brings_no_settings() {
    let Some((repo, entry)) = repo("sync-settings") else { return };
    let dir = repo.folder();
    repo.git(&["config", "include.path", "../team.cfg"]);
    repo.git(&["checkout", "-q", "other"]);
    std::fs::write(repo.0.join("team.cfg"), "[filter \"x\"]\n\tsmudge = touch ran\n").unwrap();
    repo.commit("settings");
    repo.git(&["checkout", "-q", "start"]);
    let ready = prepared(&dir, &entry);
    assert!(merged(&dir, &entry, &ready, &|| false).unwrap_err().contains("team.cfg"));
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), ready.head);
    // One of this side stays, and holds nothing up.
    repo.git(&["merge", "-q", "--ff-only", "other"]);
    std::fs::write(repo.0.join("team.cfg"), "").unwrap();
    commit_on(&repo, &entry, "start", 2, "Ours");
    commit_on(&repo, &entry, "other", 1, "Theirs");
    let ready = prepared(&dir, &entry);
    assert!(matches!(merged(&dir, &entry, &ready, &|| false).unwrap(), Merged::Done { .. }));
}

/// A merge would write over a file git ignores.
#[test]
fn an_ignored_file_is_kept_from_a_merge_too() {
    let Some((repo, entry)) = repo("sync-ignored") else { return };
    let dir = repo.folder();
    repo.git(&["checkout", "-q", "other"]);
    repo.write("Notes.txt", "theirs");
    repo.commit("notes");
    repo.git(&["checkout", "-q", "start"]);
    commit_on(&repo, &entry, "start", 2, "Ours");
    std::fs::write(repo.0.join(".git/info/exclude"), "Notes.txt").unwrap();
    repo.write("Notes.txt", "mine");
    let ready = prepared(&dir, &entry);
    assert!(merged(&dir, &entry, &ready, &|| false).unwrap_err().contains("Notes.txt"));
    assert_eq!(std::fs::read_to_string(dir.join("Notes.txt")).unwrap(), "mine");
}

#[test]
fn two_repositories_of_one_name_have_a_folder_each() {
    let (Some(one), Some(two)) = (Repo::new("same"), Repo::new("same")) else { return };
    drop(two);
    assert!(one.folder().is_dir());
}
