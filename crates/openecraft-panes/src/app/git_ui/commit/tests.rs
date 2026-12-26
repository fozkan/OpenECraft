use super::super::tests::Pane;
use super::*;
use openecraft_core::model::Project;
use openecraft_core::store::ProjectFolder;
use openecraft_jobs::{Runner, Work};
use std::sync::Mutex;

/// A pane on a committed project, with git's hooks in the repository.
fn pane(tag: &str) -> Option<Pane> {
    let p = Pane::new(tag);
    if !p.commit() {
        return None;
    }
    p.git(&["config", "core.hooksPath", &p.folder().join(".git/hooks").display().to_string()]);
    _ = std::fs::remove_dir_all(p.folder().join(".git/hooks"));
    Some(p)
}

fn hook(p: &Pane, name: &str, script: &str) {
    let hooks = p.folder().join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join(name), format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(hooks.join(name), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

/// The user allowed what the repository names now.
fn allow(p: &mut Pane) {
    openecraft_git::foreign::foreign(&p.folder(), None).unwrap().allow(&mut p.st.answers);
}

fn said(p: &Pane, args: &[&str]) -> String {
    String::from_utf8(openecraft_git::git(&p.folder(), args, None).unwrap()).unwrap().trim().to_string()
}

fn describe(p: &mut Pane, page: usize, text: &str) {
    p.edit(|prj: &mut Project| prj.pages[page].description = text.into());
}

#[test]
fn an_edit_is_committed_with_the_proposed_message() {
    let Some(mut p) = pane("commit") else { return };
    allow(&mut p);
    std::fs::write(p.folder().join("-other.txt"), "1").unwrap();
    std::fs::write(p.folder().join("more.txt"), "1").unwrap();
    describe(&mut p, 1, "Edited");
    p.click("Refresh");
    let proposed = p.st.commit.message.clone();
    assert!(proposed.starts_with("Page ") && proposed.contains("Description"), "{proposed}");
    // One more edit, which no Save and no reading of the pane has written to the files yet.
    describe(&mut p, 2, "Edited too");
    assert!(p.shows("Other files: 0 of 2 ticked"));
    p.click("-other.txt");
    assert!(p.shows("Other files: 1 of 2 ticked"));
    p.click("Commit");
    assert!(p.shows(&format!("Committed as {}", &said(&p, &["rev-parse", "HEAD"])[..8])));
    assert_eq!(said(&p, &["log", "-1", "--format=%B"]), proposed);
    let names = said(&p, &["show", "--format=", "--name-only", "HEAD"]);
    assert_eq!(names.lines().filter(|name| name.starts_with("pages/")).count(), 2, "{names}");
    assert!(names.contains("-other.txt") && !names.contains("more.txt"));
    // What is left has a tick again, and no message.
    assert!(p.shows("Other files: 0 of 1 ticked") && p.st.commit.message.is_empty());
    assert_eq!(p.lines().len(), 2, "{:?}", p.lines());
}

#[test]
fn a_refused_hook_shows_its_message_and_keeps_the_text() {
    let Some(mut p) = pane("commit-hook") else { return };
    hook(&p, "pre-commit", "echo 'not today' >&2\nexit 1");
    describe(&mut p, 1, "Edited");
    p.click("Refresh");
    p.st.commit.message = "mine".into();
    p.st.commit.edited = true;
    let head = said(&p, &["rev-parse", "HEAD"]);
    // The question comes first, and a no changes nothing.
    p.click("Commit");
    assert!(p.shows("Allow these programs"));
    p.click("Cancel");
    assert!(!p.shows("Allow these programs") && p.st.answers.is_empty() && p.st.commit.result.is_none());
    p.click("Commit");
    p.click("Allow these programs");
    assert!(p.shows("Nothing was committed"));
    let Some(Err(e)) = &p.st.commit.result else { panic!("an error") };
    assert!(e.contains("not today"), "{e}");
    assert_eq!((said(&p, &["rev-parse", "HEAD"]), p.st.commit.message.as_str()), (head, "mine"));
    assert!(p.s.prj.pages[1].description == "Edited" && !p.lines().is_empty());
}

#[test]
fn a_running_commit_can_be_cancelled_and_leaves_the_window_alone() {
    let Some(mut p) = pane("commit-cancel") else { return };
    hook(&p, "pre-commit", "echo started > started\nsleep 900");
    describe(&mut p, 1, "Edited");
    p.click("Refresh");
    p.st.runner = Some(Runner::new(|work| _ = std::thread::spawn(work), || {}));
    allow(&mut p);
    let head = said(&p, &["rev-parse", "HEAD"]);
    p.click("Commit");
    let start = std::time::Instant::now();
    while !p.folder().join("started").exists() {
        assert!(start.elapsed() < std::time::Duration::from_secs(400), "the hook starts");
        // The window goes on, and so does the work in it.
        assert!(p.shows("Committing"));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    describe(&mut p, 2, "Edited meanwhile");
    p.click("Cancel");
    while p.st.commit.busy() {
        assert!(start.elapsed() < std::time::Duration::from_secs(400), "the hook is stopped");
        p.shows("");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(p.shows("The commit was cancelled"), "{:?}", p.st.commit.result);
    assert_eq!(said(&p, &["rev-parse", "HEAD"]), head);
}

#[test]
fn a_commit_goes_on_beside_another_project_and_can_be_cancelled_there() {
    let Some(mut p) = pane("commit-left") else { return };
    hook(&p, "pre-commit", "echo started > started\nsleep 900");
    describe(&mut p, 1, "Edited");
    p.click("Refresh");
    p.st.runner = Some(Runner::new(|work| _ = std::thread::spawn(work), || {}));
    allow(&mut p);
    (p.st.commit.message, p.st.commit.edited) = ("mine".into(), true);
    p.click("Commit");
    let start = std::time::Instant::now();
    while !p.folder().join("started").exists() {
        assert!(start.elapsed() < std::time::Duration::from_secs(400), "the hook starts");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // Another project, one git cannot have.
    let file = PathBuf::from(p.s.file_name.clone().unwrap());
    let first = std::mem::replace(&mut p.s, Session::new(Project::default(), Some("other.oec".into())));
    let line = tr_fmt!("The commit of {} is still running", name(&file));
    assert!(p.shows(&line) && !p.st.commit.busy());
    let mut told = p.click("Cancel").error;
    while told.is_none() {
        assert!(start.elapsed() < std::time::Duration::from_secs(400), "the hook is stopped");
        told = p.draw().error;
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(told, Some(not_committed(&file)));
    assert!(!p.shows(&line));
    // Back again: the reason and the message are there.
    p.s = first;
    p.shows("");
    assert_eq!(p.st.commit.message, "mine");
    assert!(matches!(&p.st.commit.result, Some(Err(e)) if e.contains("cancelled")), "{:?}", p.st.commit.result);
}

#[test]
fn a_commit_that_waits_for_the_host_ends_with_another_project() {
    let mut commit = CommitUi { message: "mine".into(), waits: Some(Instant::now()), ..Default::default() };
    let mut out = GitOut::default();
    commit.leave(Path::new("a/Plant.oecproj"), &mut out);
    assert!(!commit.busy() && commit.result == Some(Err(not_written())) && commit.message == "mine");
    assert_eq!(out.error.unwrap(), "Nothing was committed in Plant: open the project to see why");
}

#[test]
fn the_workflow_above_the_project_is_ticked_from_the_start() {
    let commit = CommitUi::default();
    assert!(commit.is_ticked(WORKFLOW_FILE) && commit.is_ticked(&format!("../../{WORKFLOW_FILE}")) && !commit.is_ticked("more.txt"));
}

#[test]
fn an_edit_after_the_click_is_not_lost() {
    let Some(mut p) = pane("commit-later") else { return };
    allow(&mut p);
    describe(&mut p, 1, "Edited");
    p.click("Refresh");
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    p.st.runner = Some(Runner::new(move |w| q.lock().unwrap().push(w), || {}));
    p.click("Commit");
    describe(&mut p, 2, "Edited meanwhile");
    p.st.runner = None;
    let work: Vec<Work> = std::mem::take(&mut *queue.lock().unwrap());
    work.into_iter().for_each(|w| w());
    // The edit was in no file when git ran.
    let page = p.s.prj.pages[2].id;
    assert!(p.shows("Refresh") && matches!(p.st.commit.result, Some(Ok(_))), "{:?}", p.st.commit.result);
    p.click("Refresh");
    assert!(p.lines().iter().any(|line| matches!(line, Line::Object(c) if c[0].id == Some(page))), "{:?}", p.lines());
    assert_eq!(p.s.prj.pages[2].description, "Edited meanwhile");
}

#[test]
fn a_project_in_no_commit_yet_is_proposed_with_the_files_it_needs() {
    let mut p = Pane::new("commit-first");
    if !openecraft_git::installed() {
        return;
    }
    p.git(&["init", "-q"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks")] {
        p.git(&["config", key, value]);
    }
    allow(&mut p);
    std::fs::write(p.folder().join("secret.txt"), "1").unwrap();
    assert!(p.shows("Other files: 2 of 3 ticked"));
    assert!(p.st.commit.message.starts_with("Add the project "));
    p.click("Commit");
    let names = said(&p, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(names.contains(".gitattributes") && names.contains(".oecproj") && !names.contains("secret.txt"), "{names}");
}

#[test]
fn an_unknown_author_is_asked_for_and_kept_in_the_repository() {
    let Some(mut p) = pane("commit-author") else { return };
    let asked = "Git does not know who you are. Every commit names its author, also to others who get it. This is kept in the settings of this repository:";
    // An empty name in the repository hides the one of the computer.
    p.git(&["config", "user.name", ""]);
    allow(&mut p);
    describe(&mut p, 1, "Edited");
    p.click("Refresh");
    let head = said(&p, &["rev-parse", "HEAD"]);
    p.click("Commit");
    assert!(p.shows(asked));
    // Without a name the button does nothing.
    p.click("Commit");
    assert_eq!(said(&p, &["rev-parse", "HEAD"]), head);
    p.st.commit.author = Some((" Somebody ".into(), "somebody@example.com".into()));
    p.click("Commit");
    assert!(matches!(p.st.commit.result, Some(Ok(_))), "{:?}", p.st.commit.result);
    assert_eq!(said(&p, &["log", "-1", "--format=%an %ae"]), "Somebody somebody@example.com");
    assert_eq!(said(&p, &["config", "--local", "user.name"]), "Somebody");
    assert!(!p.shows(asked));
}

/// The folder is hosted by another window: its edits and those sent to it are in the commit.
#[test]
fn the_host_of_the_folder_writes_the_last_edits_first() {
    let Some(mut p) = pane("commit-guest") else { return };
    allow(&mut p);
    let manifest = p.s.file_name.clone().unwrap();
    let hour = std::time::Duration::from_secs(3600);
    p.s.set_fold_times(crate::session::FoldTimes { idle: hour, longest: hour });
    let mut guest = Session::new(Project::default(), None);
    guest.replace(ProjectFolder::open(Path::new(&manifest)).unwrap().load().unwrap().project, Some(manifest), None);
    let mut host = std::mem::replace(&mut p.s, guest);
    assert!(p.s.follows_host());
    p.st.runner = Some(Runner::new(|work| _ = std::thread::spawn(work), || {}));
    let until = |p: &mut Pane, host: &mut Session, what: &str, done: &dyn Fn(&Pane) -> bool| {
        let start = std::time::Instant::now();
        while !done(p) {
            assert!(start.elapsed() < std::time::Duration::from_secs(400), "waited in vain: {what}");
            host.serve_clients(true);
            p.s.serve_clients(true);
            p.shows("");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    until(&mut p, &mut host, "the state", &|p| p.st.job.is_none() && matches!(p.st.state, Some(State::Found(_))) && !p.s.dirty());
    describe(&mut p, 1, "Edited by the guest");
    p.st.commit.message = "both".into();
    p.st.act(Act::Commit, &mut p.s);
    until(&mut p, &mut host, "the commit", &|p| !p.st.commit.busy());
    assert!(matches!(p.st.commit.result, Some(Ok(_))), "{:?}", p.st.commit.result);
    assert!(said(&p, &["show", "HEAD"]).contains("Edited by the guest"));
}

#[test]
fn a_detached_head_has_no_commit_to_offer() {
    let Some(mut p) = pane("commit-detached") else { return };
    describe(&mut p, 1, "Edited");
    p.git(&["checkout", "-q", "--detach"]);
    p.click("Refresh");
    assert!(p.shows("Without a branch a commit would belong to none and get lost: switch to a branch with git, then commit here"));
    assert!(!p.shows("Commit"));
}

#[test]
fn a_long_list_of_objects_makes_a_short_first_line() {
    let c = |page: u64, name: &str| ObjectChange { kind: openecraft_core::compare::changes::Kind::Added, object: "Symbol", id: Some(page), old_id: None, name: name.into(), page: Some(page), property: String::new(), old: String::new(), new: String::new() };
    let status = openecraft_git::status::Status { files: BTreeMap::from([("pages/1.json".to_string(), openecraft_git::status::FileChange::Changed)]), ..Default::default() };
    let mut found = Found { entry: "plant.oecproj".into(), status, in_commit: true, others: Default::default(), set_up: true, branches: Vec::new(), trees: Vec::new(), notes: Vec::new(), error: None, lines: Vec::new(), remotes: Default::default(), take_back: false, conflicts: None };
    assert_eq!(proposal(&found, "P"), "Change the project");
    found.lines = vec![Line::Heading("1 Motor".into()), Line::Object(vec![c(1, "-K1")])];
    assert_eq!(proposal(&found, "P"), "Symbol -K1: added");
    found.lines.push(Line::Object(vec![c(1, "-K2")]));
    assert_eq!(proposal(&found, "P"), "1 Motor: 2 objects changed\n\n1 Motor\n- Symbol -K1: added\n- Symbol -K2: added");
    for i in 0..40 {
        found.lines.extend([Line::Heading(format!("Page {i}")), Line::Object(vec![c(i, "-K3")])]);
    }
    let text = proposal(&found, "P");
    assert!(text.starts_with("42 objects changed\n\n1 Motor\n") && text.ends_with("\n\nand 12 more objects"), "{text}");
    // Files that are not of the project need words of the user.
    found.others = found.status.files.keys().cloned().collect();
    assert_eq!(proposal(&found, "P"), "");
}
