use super::*;
use crate::setup::WORKFLOW_FILE;
use crate::testing::Repo;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{fold, ProjectFolder};

/// A project folder in the folder of the repository, in no commit yet: its manifest.
fn project(repo: &Repo) -> String {
    ProjectFolder::create(&repo.folder(), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    manifest.file_name().unwrap().to_str().unwrap().to_string()
}

/// A repository with the project in its first commit.
fn committed(name: &str) -> Option<(Repo, String)> {
    let repo = Repo::new(name)?;
    let entry = project(&repo);
    repo.commit("first");
    Some((repo, entry))
}

fn edit(repo: &Repo, entry: &str, change: &dyn Fn(&mut Project)) {
    let folder = ProjectFolder::open(&repo.folder().join(entry)).unwrap();
    let mut prj = folder.load().unwrap().project;
    change(&mut prj);
    folder.save(&prj).unwrap();
}

fn describe(repo: &Repo, entry: &str, text: &str) {
    edit(repo, entry, &|prj| prj.pages[1].description = text.into());
}

/// The user allowed what the repository names now: also the settings of the test are its own.
fn yes(dir: &Path) -> Answers {
    let mut answers = Answers::new();
    foreign(dir, None).unwrap().allow(&mut answers);
    answers
}

fn try_commit(repo: &Repo, entry: &str, message: &str, others: &[&str], cancelled: &dyn Fn() -> bool) -> Result<Done, String> {
    let others: Vec<String> = others.iter().map(|o| o.to_string()).collect();
    let answers = yes(&repo.folder());
    let order = Order { dir: &repo.folder(), entry, program: None, answers: &answers, message, others: &others, author: None };
    match commit(&order, cancelled)? {
        Committed::Done(done) => Ok(done),
        Committed::Asks(question) => panic!("asks {:?}", question.items),
        Committed::NoAuthor => panic!("no author"),
    }
}

fn commit_ok(repo: &Repo, entry: &str, others: &[&str]) {
    assert_eq!(try_commit(repo, entry, "work", others, &|| false).unwrap().note, None);
    assert_eq!(scratches(repo), 0);
}

/// The files of the last commit, from the top of the repository.
fn in_commit(repo: &Repo) -> Vec<String> {
    let out = repo.git(&["show", "--format=", "--name-only", "--no-renames", "-z", "HEAD"]);
    let mut names: Vec<String> = out.split('\0').filter(|n| !n.is_empty()).map(str::to_string).collect();
    names.sort();
    names
}

/// What a commit leaves behind in the folder of git.
fn scratches(repo: &Repo) -> usize {
    std::fs::read_dir(repo.0.join(".git")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("openecraft-commit")).count()
}

fn hook(repo: &Repo, name: &str, script: &str) {
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    let file = hooks.join(name);
    std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

#[test]
fn an_edit_is_one_commit_and_other_files_stay_as_they_are() {
    let Some((repo, entry)) = committed("commit-edit") else { return };
    let before = repo.git(&["rev-parse", "HEAD"]);
    describe(&repo, &entry, "Edited");
    let page = repo.files().into_iter().map(|(path, _)| path).find(|path| path.starts_with("pages/")).unwrap();
    // Staged elsewhere, in the folder and beside it, one of them changed again since.
    repo.write("staged.txt", "1");
    std::fs::write(repo.0.join("outside.txt"), "1").unwrap();
    repo.git(&["add", "a plant/staged.txt", "outside.txt"]);
    repo.write("staged.txt", "2");
    repo.write("new.txt", "1");
    let index = || repo.git(&["diff", "--cached", "--name-only"]);
    let staged = index();
    let message = "Größe \"1\"\n\n# no comment\n-F x";
    let done = try_commit(&repo, &entry, message, &[], &|| false).unwrap();
    assert_eq!(done.note, None);
    assert!(repo.git(&["rev-parse", "HEAD"]).starts_with(&done.commit));
    assert_eq!(repo.git(&["rev-parse", "HEAD^"]), before);
    assert_eq!(repo.git(&["log", "-1", "--format=%B"]), message);
    let names = in_commit(&repo);
    assert!(names.contains(&format!("a plant/{page}")) && names.iter().all(|n| of_project(&entry, n.strip_prefix("a plant/").unwrap())), "{names:?}");
    assert_eq!((index(), repo.git(&["show", ":a plant/staged.txt"])), (staged, "1".to_string()), "staged as before");
    assert_eq!(repo.files(), ["new.txt", "staged.txt"].map(|n| (n.to_string(), FileChange::Added)));
    assert_eq!(scratches(&repo), 0);
    // Nothing is left of the project.
    assert!(try_commit(&repo, &entry, "again", &[], &|| false).unwrap_err().contains("Nothing changed"));
    assert!(try_commit(&repo, &entry, " \n", &["new.txt"], &|| false).unwrap_err().contains("message"));
}

#[test]
fn the_first_commit_takes_the_project_and_the_ticked_files() {
    let Some(repo) = Repo::new("commit-first") else { return };
    let entry = project(&repo);
    repo.write("secret.txt", "1");
    repo.write("staged.txt", "1");
    repo.git(&["add", "a plant/staged.txt"]);
    assert_eq!(others(&repo.folder(), &entry, &repo.status(), None).unwrap(), [".gitattributes", ".gitignore", "secret.txt", "staged.txt"]);
    commit_ok(&repo, &entry, &[".gitattributes", ".gitignore"]);
    assert_eq!(repo.files(), ["secret.txt", "staged.txt"].map(|n| (n.to_string(), FileChange::Added)));
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "a plant/staged.txt");
    assert!(crate::project_at(&repo.folder(), &entry, "HEAD", false).unwrap().is_some());
}

#[test]
fn names_are_taken_literally() {
    let Some((repo, entry)) = committed("commit-names") else { return };
    let mut names = vec!["-n.txt", "with space.txt", "it's [a].txt", "Größe 电.txt", "#1.txt"];
    if cfg!(unix) {
        names.extend(["\"quoted\"", "*.txt", ":(top)outside", "two\nlines"]);
    }
    for name in names.iter().chain(&["it's a.txt", "other.txt"]) {
        repo.write(name, "1");
    }
    commit_ok(&repo, &entry, &names);
    let mut expected: Vec<String> = names.iter().map(|n| format!("a plant/{n}")).collect();
    expected.sort();
    assert_eq!(in_commit(&repo), expected);
    assert_eq!(repo.files(), ["it's a.txt", "other.txt"].map(|n| (n.to_string(), FileChange::Added)));
    // Gone again: a removal by such a name.
    std::fs::remove_file(repo.folder().join("-n.txt")).unwrap();
    std::fs::remove_file(repo.folder().join("#1.txt")).unwrap();
    commit_ok(&repo, &entry, &["-n.txt"]);
    assert_eq!(in_commit(&repo), ["a plant/-n.txt"]);
    assert_eq!(repo.files()[0], ("#1.txt".to_string(), FileChange::Removed));
}

#[test]
fn removed_and_renamed_files_are_committed() {
    let Some((repo, entry)) = committed("commit-renamed") else { return };
    edit(&repo, &entry, &|prj| _ = prj.pages.pop());
    assert!(repo.files().iter().any(|(path, change)| path.starts_with("pages/") && *change == FileChange::Removed));
    commit_ok(&repo, &entry, &[]);
    assert_eq!(repo.files(), []);

    // A new name of the manifest: the old one goes with it, and is no other file.
    std::fs::rename(repo.folder().join(&entry), repo.folder().join("New.oecproj")).unwrap();
    assert_eq!(others(&repo.folder(), "New.oecproj", &repo.status(), Some(&format!("a plant/{entry}"))).unwrap(), Vec::<String>::new());
    commit_ok(&repo, "New.oecproj", &[]);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    // A new name of the folder.
    let moved = repo.0.join("moved");
    std::fs::rename(repo.folder(), &moved).unwrap();
    let answers = yes(&moved);
    let order = Order { dir: &moved, entry: "New.oecproj", program: None, answers: &answers, message: "moved", others: &[], author: None };
    assert!(matches!(commit(&order, &|| false).unwrap(), Committed::Done(_)));
    let left = repo.git(&["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(left.lines().filter(|l| l.starts_with("a plant/")).collect::<Vec<_>>(), ["a plant/.gitattributes", "a plant/.gitignore"], "other files are ticked");
}

/// `git rm --cached`: the file is in the folder still, but git is to have it no longer.
#[test]
fn a_file_taken_out_of_git_is_removed_and_stays_in_the_folder() {
    let Some((repo, entry)) = committed("commit-untracked") else { return };
    repo.write("secret.env", "1");
    repo.commit("secret");
    repo.git(&["rm", "-q", "--cached", "a plant/secret.env"]);
    let ignored = std::fs::read_to_string(repo.folder().join(".gitignore")).unwrap() + "secret.env\n";
    repo.write(".gitignore", &ignored);
    repo.write("secret.env", "2");
    assert_eq!(repo.files(), [(".gitignore".to_string(), FileChange::Changed), ("secret.env".to_string(), FileChange::Removed)]);
    commit_ok(&repo, &entry, &["secret.env"]);
    assert_eq!(repo.git(&["show", "--format=", "--name-status", "HEAD"]), "D\ta plant/secret.env");
    assert_eq!(repo.git(&["ls-files", "--", "a plant/secret.env"]), "", "not back in the index");
    assert_eq!(std::fs::read_to_string(repo.folder().join("secret.env")).unwrap(), "2");
    assert_eq!(repo.files(), [(".gitignore".to_string(), FileChange::Changed)]);
}

/// The set-up writes the workflow at the top of the repository, outside the folder of the project.
#[test]
fn the_workflow_above_the_project_is_listed_and_committed() {
    let Some((repo, entry)) = committed("commit-workflow") else { return };
    crate::setup::write_workflow(&repo.folder(), &entry).unwrap();
    std::fs::write(repo.0.join("outside.txt"), "1").unwrap();
    let workflow = format!("../{WORKFLOW_FILE}");
    let listed = || status_with_workflow(&repo.folder()).unwrap();
    assert_eq!(listed().files.into_iter().collect::<Vec<_>>(), [(workflow.clone(), FileChange::Added)]);
    assert_eq!(others(&repo.folder(), &entry, &listed(), None).unwrap(), [workflow.as_str()]);
    commit_ok(&repo, &entry, &[&workflow]);
    assert_eq!(in_commit(&repo), [WORKFLOW_FILE]);
    std::fs::remove_file(repo.0.join(WORKFLOW_FILE)).unwrap();
    assert_eq!(listed().files.into_iter().collect::<Vec<_>>(), [(workflow.clone(), FileChange::Removed)]);
    commit_ok(&repo, &entry, &[&workflow]);
    assert_eq!(repo.git(&["status", "--porcelain"]), "?? outside.txt");
    // At the top itself it is a file of the folder.
    crate::setup::write_workflow(&repo.folder(), &entry).unwrap();
    assert_eq!(status_with_workflow(&repo.0).unwrap(), crate::status::status(&repo.0).unwrap());
}

#[test]
fn a_broken_file_refuses_the_commit() {
    let Some((repo, entry)) = committed("commit-broken") else { return };
    let head = repo.git(&["rev-parse", "HEAD"]);
    describe(&repo, &entry, "Edited");
    let page = repo.files().into_iter().map(|(path, _)| path).find(|path| path.starts_with("pages/")).unwrap();
    let good = std::fs::read(repo.folder().join(&page)).unwrap();
    repo.write(&page, "{\n\"id\": }");
    let error = try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err();
    assert!(error.contains(&format!("{page}:2:")), "{error}");
    std::fs::write(repo.folder().join(&page), good).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    commit_ok(&repo, &entry, &[]);
}

#[test]
fn a_project_git_ignores_is_not_committed_without_it() {
    let Some(repo) = Repo::new("commit-ignored") else { return };
    let entry = project(&repo);
    let exclude = repo.0.join(".git/info/exclude");
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(&exclude, "*.oecproj\n").unwrap();
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err().contains("Git ignores"));
    std::fs::write(&exclude, "project.json\n").unwrap();
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).is_err());
    assert_eq!(repo.status().commit, None);
}

#[test]
fn a_refused_hook_shows_its_message_and_loses_nothing() {
    let Some((repo, entry)) = committed("commit-hook") else { return };
    describe(&repo, &entry, "Edited");
    repo.write("staged.txt", "1");
    repo.git(&["add", "a plant/staged.txt"]);
    let state = || (repo.git(&["rev-parse", "HEAD"]), repo.git(&["status", "--porcelain", "-uall"]), repo.git(&["ls-files", "-s"]));
    for name in ["pre-commit", "commit-msg"] {
        let before = state();
        hook(&repo, name, "echo to the output\necho 'no: äöü' >&2\nexit 1");
        let error = try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err();
        assert!(error.contains("no: äöü") && error.contains("to the output"), "{error}");
        assert_eq!(state(), before, "{name}");
        assert_eq!(scratches(&repo), 0);
        std::fs::remove_file(repo.own_hooks().join(name)).unwrap();
    }
    // Not without a question.
    hook(&repo, "pre-commit", "echo ran > ran");
    let order = Order { dir: &repo.folder(), entry: &entry, program: None, answers: &Answers::new(), message: "work", others: &[], author: None };
    assert!(matches!(commit(&order, &|| false).unwrap(), Committed::Asks(_)));
    assert!(!repo.0.join("ran").exists());
    commit_ok(&repo, &entry, &[]);
    assert!(repo.0.join("ran").exists());
}

#[test]
fn a_hook_that_waits_is_stopped() {
    let Some((repo, entry)) = committed("commit-waits") else { return };
    describe(&repo, &entry, "Edited");
    let head = repo.git(&["rev-parse", "HEAD"]);
    // One that asks finds the end of the input.
    hook(&repo, "pre-commit", "read answer\necho \"answer: $answer.\" >&2\nexit 1");
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err().contains("answer: ."));
    hook(&repo, "pre-commit", "echo started > started\nsleep 900");
    let start = Instant::now();
    let started = repo.0.join("started");
    let error = try_commit(&repo, &entry, "work", &[], &|| started.exists()).unwrap_err();
    assert!(error.contains("cancelled"), "{error}");
    assert!(start.elapsed() < openecraft_base::timing::limit(Duration::from_secs(400)));
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    // Stopped after the commit was made: it is there, and told so.
    std::fs::remove_file(repo.own_hooks().join("pre-commit")).unwrap();
    std::fs::remove_file(&started).unwrap();
    hook(&repo, "post-commit", "echo started > started\nsleep 900");
    let done = try_commit(&repo, &entry, "work", &[], &|| started.exists()).unwrap();
    assert!(done.note.is_some() && repo.git(&["rev-parse", "HEAD^"]) == head);
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");
    // A program left behind by a hook holds up nothing.
    std::fs::remove_file(repo.own_hooks().join("post-commit")).unwrap();
    hook(&repo, "pre-commit", "sleep 300 &");
    describe(&repo, &entry, "Edited again");
    let start = Instant::now();
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).is_ok());
    assert!(start.elapsed() < openecraft_base::timing::limit(Duration::from_secs(200)));
}

#[test]
fn a_commit_with_a_file_of_a_hook_is_told_when_it_is_stopped_after_it() {
    let Some((repo, entry)) = committed("commit-hook-adds") else { return };
    describe(&repo, &entry, "Edited");
    let head = repo.git(&["rev-parse", "HEAD"]);
    hook(&repo, "pre-commit", "echo 1 > made.txt\ngit add made.txt");
    hook(&repo, "post-commit", "echo started > started\nsleep 900");
    let started = repo.0.join("started");
    let done = try_commit(&repo, &entry, "work", &[], &|| started.exists()).unwrap();
    assert!(done.note.is_some() && repo.git(&["rev-parse", "HEAD^"]) == head);
    assert!(in_commit(&repo).contains(&"made.txt".to_string()));
    // The index has the project of the commit.
    assert_eq!(repo.files(), []);
}

#[test]
fn an_edit_while_the_commit_runs_is_left_for_the_next() {
    let Some((repo, entry)) = committed("commit-meanwhile") else { return };
    describe(&repo, &entry, "Edited");
    let page = repo.files().into_iter().map(|(path, _)| path).find(|path| path.starts_with("pages/")).unwrap();
    // As the hook that has the editor write its last changes.
    hook(&repo, "pre-commit", &format!("printf ' ' >> 'a plant/{page}'"));
    commit_ok(&repo, &entry, &[]);
    assert_eq!(repo.files(), [(page.clone(), FileChange::Changed)]);
    assert!(!repo.git(&["show", &format!("HEAD:a plant/{page}")]).is_empty());
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");
    // Half of a save is not staged.
    std::fs::create_dir_all(repo.folder().join(".save")).unwrap();
    std::fs::write(repo.folder().join(fold::JOURNAL), "{}").unwrap();
    let ends = {
        let journal = repo.folder().join(fold::JOURNAL);
        std::thread::spawn(move || {
            std::thread::sleep(WAIT);
            std::fs::remove_file(journal).unwrap();
        })
    };
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).is_ok());
    ends.join().unwrap();
    // One that never ends.
    std::fs::write(repo.folder().join(fold::JOURNAL), "{}").unwrap();
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err().contains("stopped"));
}

#[test]
fn a_commit_is_refused_while_git_is_in_another_step_or_on_no_branch() {
    let Some((repo, entry)) = committed("commit-refused") else { return };
    describe(&repo, &entry, "Edited");
    let refused = |what: &str| {
        let error = try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err();
        assert_eq!(Some(error.as_str()), refusal(&repo.status()), "{what}");
        error
    };
    repo.git(&["checkout", "-q", "--detach"]);
    assert!(refused("detached").contains("Without a branch"));
    repo.git(&["checkout", "-q", "start"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    for name in ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "SQUASH_MSG"] {
        std::fs::write(repo.0.join(".git").join(name), format!("{head}\n")).unwrap();
        assert!(refused(name).contains("under way"));
        std::fs::remove_file(repo.0.join(".git").join(name)).unwrap();
    }
    std::fs::create_dir_all(repo.0.join(".git/rebase-merge")).unwrap();
    assert!(refused("rebase").contains("under way"));
    std::fs::remove_dir_all(repo.0.join(".git/rebase-merge")).unwrap();
    // Another git at work.
    let lock = repo.0.join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err().contains("index.lock"));
    std::fs::remove_file(lock).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    commit_ok(&repo, &entry, &[]);
}

/// The name of the author comes from nowhere: the test runs itself again without the settings of the user.
#[test]
fn a_commit_asks_for_the_author() {
    let again = std::env::var_os("OPENECRAFT_TEST_AUTHOR").is_some();
    let Some((repo, entry)) = committed(if again { "commit-author-again" } else { "commit-author" }) else { return };
    if !again {
        let settings = repo.0.join("none");
        std::fs::write(&settings, "").unwrap();
        let mut test = std::process::Command::new(std::env::current_exe().unwrap());
        for name in ["EMAIL", "GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "GIT_COMMITTER_NAME", "GIT_COMMITTER_EMAIL"] {
            test.env_remove(name);
        }
        test.args(["--exact", "commit::tests::a_commit_asks_for_the_author"]).envs([("OPENECRAFT_TEST_AUTHOR", "1"), ("GIT_CONFIG_NOSYSTEM", "1")]).env("GIT_CONFIG_GLOBAL", settings);
        let out = test.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        return;
    }
    describe(&repo, &entry, "Edited");
    let head = repo.git(&["rev-parse", "HEAD"]);
    let (dir, answers) = (repo.folder(), yes(&repo.folder()));
    let order = |author| Order { dir: &dir, entry: &entry, program: None, answers: &answers, message: "work", others: &[], author };
    for key in ["user.name", "user.email"] {
        repo.git(&["config", "--unset", key]);
        assert!(matches!(commit(&order(None), &|| false).unwrap(), Committed::NoAuthor), "{key}");
    }
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    assert!(matches!(commit(&order(Some(("-x Größe", "a@example.com"))), &|| false).unwrap(), Committed::Done(_)));
    assert_eq!(repo.git(&["log", "-1", "--format=%an <%ae>"]), "-x Größe <a@example.com>");
}

/// A signature that cannot be made is no commit.
#[test]
fn a_failed_signature_loses_nothing() {
    let Some((repo, entry)) = committed("commit-signed") else { return };
    describe(&repo, &entry, "Edited");
    let head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["config", "commit.gpgsign", "true"]);
    repo.git(&["config", "gpg.program", "no-such-program"]);
    let before = repo.files();
    assert!(try_commit(&repo, &entry, "work", &[], &|| false).unwrap_err().contains("no-such-program"));
    assert_eq!((repo.git(&["rev-parse", "HEAD"]), repo.files()), (head, before));
}
