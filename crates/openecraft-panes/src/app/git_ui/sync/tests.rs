use super::super::tests::Pane;
use super::*;
use crate::app::git_ui::State;
use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::store::ProjectFolder;
use openecraft_core::working_copy::Computer;
use openecraft_git::setup::{register_settings, Program};
use openecraft_jobs::Runner;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A pane on a committed project whose upstream branch is in a bare repository on disk; the merge driver fails, so that a
/// file both sides changed is a conflict.
pub(super) fn pane(tag: &str) -> Option<Pane> {
    let mut p = Pane::new(tag);
    if !p.commit() {
        return None;
    }
    let program = Program::named("false");
    register_settings(&p.folder(), &program).unwrap();
    p.st.program = Some(program);
    git_in(&p.folder(), &["init", "-q", "--bare", "../shared.git"]);
    p.git(&["remote", "add", "origin", "../shared.git"]);
    allow(&mut p);
    Some(p)
}

pub(super) fn git_in(dir: &Path, args: &[&str]) -> String {
    String::from_utf8(openecraft_git::git(dir, args, None).unwrap()).unwrap().trim().to_string()
}

fn allow(p: &mut Pane) {
    let program = p.st.program.clone();
    openecraft_git::foreign::foreign(&p.folder(), program.as_ref()).unwrap().allow(&mut p.st.answers);
}

pub(super) fn describe(p: &mut Pane, page: usize, text: &str) {
    p.edit(|prj: &mut Project| prj.pages[page].description = text.into());
}

/// The project in the files of the folder.
pub(super) fn files(p: &Pane) -> Project {
    ProjectFolder::open(Path::new(p.s.file_name.as_deref().unwrap())).unwrap().load().unwrap().project
}

/// Commits what the pane's project is now, without the pane.
pub(super) fn commit(p: &mut Pane, message: &str) {
    p.s.fold_committed();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", message]);
}

/// A colleague changes the project in a clone of the shared repository and pushes it.
pub(super) fn colleague(p: &Pane, change: impl Fn(&mut Project)) -> PathBuf {
    let dir = p.folder().parent().unwrap().join("colleague");
    if !dir.exists() {
        git_in(&p.folder(), &["clone", "-q", "--branch", "start", "--", "../shared.git", "../colleague"]);
        for (key, value) in [("user.name", "Colleague"), ("user.email", "colleague@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
            git_in(&dir, &["config", key, value]);
        }
    }
    let manifest = dir.join(Path::new(p.s.file_name.as_deref().unwrap()).file_name().unwrap());
    let folder = ProjectFolder::open(&manifest).unwrap();
    let mut prj = folder.load().unwrap().project;
    change(&mut prj);
    folder.save(&prj).unwrap();
    git_in(&dir, &["add", "-A"]);
    git_in(&dir, &["commit", "-q", "-m", "theirs"]);
    git_in(&dir, &["push", "-q", "origin", "start"]);
    dir
}

/// A frame of the editor: the session takes what git changed.
pub(super) fn frame(p: &mut Pane) {
    p.s.serve_clients(true);
    p.draw();
}

#[test]
fn a_first_push_then_a_pull_that_moves_the_branch_on() {
    let Some(mut p) = pane("sync") else { return };
    assert!(p.shows("No upstream branch"));
    p.click("Push");
    assert!(p.shows("Pushed to origin"), "{:?}", p.st.sync.result);
    colleague(&p, |prj| prj.pages[1].description = "Theirs".into());
    p.click("Fetch");
    assert!(p.shows("Fetched") && p.shows("0 commits ahead of origin/start, 1 behind (as of the last fetch)"));
    p.click("Pull");
    let head = git_in(&p.folder(), &["rev-parse", "HEAD"]);
    assert!(p.shows(&tr_fmt!("Pulled: the branch is at {}", &head[..8])), "{:?}", p.st.sync.result);
    frame(&mut p);
    assert_eq!(p.s.prj.pages[1].description, "Theirs");
    assert!(!p.s.dirty() && files(&p) == *p.s.prj);
    // It works on: the next edit is written into the files of now.
    describe(&mut p, 2, "Mine");
    p.s.fold_now();
    assert_eq!((files(&p).pages[1].description.as_str(), files(&p).pages[2].description.as_str()), ("Theirs", "Mine"));
    // Not committed: nothing is pulled.
    p.click("Refresh");
    p.shows("");
    let Some(State::Found(found)) = &p.st.state else { panic!("a state") };
    assert!(refusal(&found.entry, &found.status).is_some_and(|why| why.contains("not committed")));
}

#[test]
fn a_refused_push_offers_the_pull_and_goes_after_it() {
    let Some(mut p) = pane("sync-refused") else { return };
    p.click("Push");
    colleague(&p, |prj| prj.pages[1].description = "Theirs".into());
    describe(&mut p, 2, "Mine");
    commit(&mut p, "mine");
    p.click("Refresh");
    p.click("Push");
    assert!(p.st.sync.refused.is_some() && !p.shows("Fetch"));
    // Nothing both sides changed: no question before the merge.
    p.click("Pull");
    assert!(p.shows("Fetch") && matches!(p.st.sync.result, Some(Ok(_))), "{:?}", p.st.sync.result);
    frame(&mut p);
    assert_eq!((p.s.prj.pages[1].description.as_str(), p.s.prj.pages[2].description.as_str()), ("Theirs", "Mine"));
    p.click("Push");
    assert!(p.shows("Pushed to origin"), "{:?}", p.st.sync.result);
}

/// The merge stops: the files show it, the edits wait beside them, and taking it back puts both right.
#[test]
fn a_conflict_is_shown_and_can_be_taken_back() {
    let Some(mut p) = pane("sync-conflict") else { return };
    p.click("Push");
    colleague(&p, |prj| {
        prj.pages[1].description = "Theirs".into();
        prj.pages[3].description = "Theirs too".into();
    });
    describe(&mut p, 1, "Mine");
    commit(&mut p, "mine");
    let head = git_in(&p.folder(), &["rev-parse", "HEAD"]);
    p.click("Refresh");
    p.click("Pull");
    assert!(p.shows("Merge all the same") && git_in(&p.folder(), &["rev-parse", "HEAD"]) == head);
    // A no leaves everything.
    p.click("Cancel");
    assert!(!p.shows("Merge all the same") && p.shows("Fetch"));
    p.click("Pull");
    p.click("Merge all the same");
    assert!(p.shows("A merge is under way") && p.shows("Take the merge back") && p.shows("1 files have conflicts and keep the side of this branch for now:"));
    // An edit meanwhile stays out of the files, also at a Save and at a commit.
    describe(&mut p, 2, "Meanwhile");
    p.s.fold_now();
    frame(&mut p);
    assert!(p.s.files_held() && files(&p).pages[2].description != "Meanwhile");
    p.click("Take the merge back");
    assert!(p.shows("The merge was taken back: the files are as before the pull"), "{:?}", p.st.sync.result);
    frame(&mut p);
    p.s.fold_now();
    assert_eq!(git_in(&p.folder(), &["rev-parse", "HEAD"]), head);
    for prj in [files(&p), Project::clone(&p.s.prj)] {
        assert_eq!((prj.pages[1].description.as_str(), prj.pages[2].description.as_str()), ("Mine", "Meanwhile"));
        assert_ne!(prj.pages[3].description, "Theirs too");
    }
}

/// Stopped halfway, taking a merge back would leave files of both states: there is no Cancel while it runs.
#[test]
fn taking_a_merge_back_has_no_cancel() {
    let Some(mut p) = pane("sync-back") else { return };
    p.click("Push");
    colleague(&p, |prj| prj.pages[1].description = "Theirs".into());
    describe(&mut p, 1, "Mine");
    commit(&mut p, "mine");
    p.click("Refresh");
    p.click("Pull");
    p.click("Merge all the same");
    assert!(p.shows("Take the merge back"));
    // Jobs that run when the test says so.
    let waiting = Arc::new(std::sync::Mutex::new(Vec::<openecraft_jobs::Work>::new()));
    let jobs = waiting.clone();
    p.st.runner = Some(Runner::new(move |work| jobs.lock().unwrap().push(work), || {}));
    p.click("Take the merge back");
    assert!(p.shows("Taking the merge back") && !p.shows("Cancel"));
    p.st.runner = None;
    let work = std::mem::take(&mut *waiting.lock().unwrap());
    work.into_iter().for_each(|work| work());
    assert!(p.shows("The merge was taken back: the files are as before the pull"), "{:?}", p.st.sync.result);
}

/// The session holds nothing for a merge that was started in a terminal, and the pane does not say it does.
#[test]
fn a_merge_started_elsewhere_does_not_promise_to_hold_the_edits_back() {
    let Some(mut p) = pane("sync-terminal") else { return };
    p.click("Push");
    colleague(&p, |prj| prj.pages[1].description = "Theirs".into());
    describe(&mut p, 1, "Mine");
    commit(&mut p, "mine");
    p.git(&["fetch", "-q", "origin"]);
    assert!(openecraft_git::git(&p.folder(), &["merge", "-q", "origin/start"], None).is_err());
    p.click("Refresh");
    assert!(p.shows("Take a side for each conflict and finish the merge, or take it back. Your edits are written to the files as always: after an edit of a file of the merge neither can be done here"));
    describe(&mut p, 2, "Meanwhile");
    p.s.fold_now();
    assert_eq!(files(&p).pages[2].description, "Meanwhile");
}

/// The user finishes the merge with git: the session goes on by itself, with its edits on what came in.
#[test]
fn a_merge_finished_with_git_lets_the_session_write_again() {
    let Some(mut p) = pane("sync-finished") else { return };
    p.click("Push");
    colleague(&p, |prj| {
        prj.pages[1].description = "Theirs".into();
        prj.pages[3].description = "Theirs too".into();
    });
    describe(&mut p, 1, "Mine");
    commit(&mut p, "mine");
    p.click("Refresh");
    p.click("Pull");
    p.click("Merge all the same");
    describe(&mut p, 2, "Meanwhile");
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "--no-edit"]);
    frame(&mut p);
    p.s.fold_now();
    for prj in [files(&p), Project::clone(&p.s.prj)] {
        assert_eq!([1, 2, 3].map(|i| prj.pages[i].description.clone()), ["Mine", "Meanwhile", "Theirs too"]);
    }
}

/// An edit made while git changes the files: both are there afterwards.
#[test]
fn an_edit_during_the_pull_is_made_again_on_the_files_that_came_in() {
    let Some(mut p) = pane("sync-meanwhile") else { return };
    p.click("Push");
    colleague(&p, |prj| prj.pages[1].description = "Theirs".into());
    let program = p.st.program.clone();
    let hold = p.s.hold_for_merge().unwrap();
    describe(&mut p, 2, "Meanwhile");
    p.s.fold_now();
    let (dir, entry) = place(Path::new(p.s.file_name.as_deref().unwrap()));
    let order = Order { dir: &dir, entry: &entry, program: program.as_ref(), answers: &p.st.answers };
    let Ok(Asked::Done(Pull::Ready(ready))) = prepare(&order, &|| false) else { panic!("something to pull") };
    assert!(matches!(merge(&order, &ready, &|| false), Ok(Asked::Done(Merged::Done { note: None, .. }))));
    drop(hold);
    assert_ne!(files(&p).pages[2].description, "Meanwhile");
    frame(&mut p);
    p.s.fold_now();
    for prj in [files(&p), Project::clone(&p.s.prj)] {
        assert_eq!((prj.pages[1].description.as_str(), prj.pages[2].description.as_str()), ("Theirs", "Meanwhile"));
    }
    // The own edit alone is undone.
    p.s.undo();
    assert!(p.s.prj.pages[1].description == "Theirs" && p.s.prj.pages[2].description != "Meanwhile");
}

/// A drawing that was read before and one that was not come from the files after the pull.
#[test]
fn drawings_come_in_too() {
    let Some(mut p) = pane("sync-drawings") else { return };
    p.click("Push");
    colleague(&p, |prj| {
        for page in [1, 2] {
            let id = prj.new_id();
            prj.pages[page].graphics_mut().shapes_mut().push(openecraft_core::model::Shape { id, ..Default::default() });
        }
    });
    let before = p.s.prj.pages[1].graphics().shapes().len();
    p.click("Pull");
    frame(&mut p);
    let now = files(&p);
    assert_eq!(now.pages[1].graphics().shapes().len(), before + 1);
    for page in [1, 2] {
        assert_eq!(p.s.prj.pages[page].graphics().shapes(), now.pages[page].graphics().shapes());
    }
}

/// One client number in two copies: the pane gives this one another, and the project still writes its files.
#[test]
fn a_clash_of_client_numbers_offers_another_number() {
    let Some(mut p) = pane("sync-clash") else { return };
    p.click("Push");
    let file = PathBuf::from(p.s.file_name.clone().unwrap());
    let key = openecraft_core::store::layout::project_key(&file).unwrap();
    let (one, two) = (Computer::new(|| 1), Computer::new(|| 2));
    let work = |prj: &mut Project, computer: &Computer, name: &str| {
        prj.work_as(computer, &key, 100);
        let id = prj.new_id();
        prj.pages.push(Page::new(id, name, name, PageKind::Schematic));
    };
    colleague(&p, |prj| work(prj, &two, "T"));
    let mut ours = files(&p);
    work(&mut ours, &one, "O");
    ProjectFolder::open(&file).unwrap().save(&ours).unwrap();
    p.s = Session::new(Project::default(), None);
    p.s.replace(ours, Some(file.display().to_string()), None);
    commit(&mut p, "ours");
    p.click("Refresh");
    p.shows("");
    p.click("Pull");
    let ready = p.st.sync.ready.clone().expect("findings");
    assert!(ready.check.as_ref().unwrap().as_ref().unwrap()[0].client, "{:?}", ready.check);
    assert!(p.shows("Give this working copy a new number") && !p.shows("Merge all the same"));
    p.click("Cancel");
    // What the button does, with the record of a computer of the test.
    let args = renumber_args(&file, &ready.theirs, &one).unwrap();
    let out = run_named(&mut p.s, &openecraft_api::Plugins::new(Vec::<String>::new()), "renumber_working_copy", args).unwrap();
    assert_eq!(out["clash"], true, "{out}");
    commit(&mut p, "renumbered");
    assert!(!p.s.dirty());
    // The merge driver of these tests merges nothing, so the merge itself is left to those of the command line.
    let (program, (dir, entry)) = (p.st.program.clone(), place(&file));
    let order = Order { dir: &dir, entry: &entry, program: program.as_ref(), answers: &p.st.answers };
    let Ok(Asked::Done(Pull::Ready(ready))) = prepare(&order, &|| false) else { panic!("something to pull") };
    assert_eq!(ready.check, Some(Ok(Vec::new())));
    describe(&mut p, 2, "After it");
    p.s.fold_now();
    assert_eq!(files(&p).pages[2].description, "After it");
}

/// A server that does not answer: the window goes on, and Cancel ends it.
#[test]
fn a_fetch_that_hangs_is_cancelled() {
    let Some(mut p) = pane("sync-hangs") else { return };
    // Takes the connection and says nothing.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://127.0.0.1:{}/x.git", silent.local_addr().unwrap().port());
    p.git(&["config", "remote.origin.url", &address]);
    p.git(&["config", "http.proxy", ""]);
    allow(&mut p);
    p.click("Refresh");
    p.st.runner = Some(Runner::new(|work| _ = std::thread::spawn(work), || {}));
    p.click("Fetch");
    assert!(p.shows("Fetching") && p.st.sync.busy());
    describe(&mut p, 2, "Meanwhile");
    p.click("Cancel");
    let start = Instant::now();
    while p.st.sync.busy() {
        assert!(start.elapsed() < Duration::from_secs(400), "git is stopped");
        p.draw();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(&p.st.sync.result, Some(Err(e)) if e == tr("Cancelled")), "{:?}", p.st.sync.result);
}

#[test]
fn without_a_remote_the_pane_says_how_to_add_one() {
    let p = Pane::new("sync-none");
    if !p.commit() {
        return;
    }
    let mut p = p;
    assert!(p.shows("The repository has no remote, which is the place its commits are shared at. Add one with: git remote add origin <address>"));
    p.git(&["remote", "add", "origin", "../shared.git"]);
    p.git(&["remote", "add", "fork", "../fork.git"]);
    p.click("Refresh");
    assert!(p.shows("Choose a remote"));
    p.click("Push");
    assert!(p.st.sync.result.is_none(), "nothing is guessed");
}

/// A job that reorganises the folder, and another window that hosts it: no pull here, and the reason is told.
#[test]
fn nothing_is_pulled_while_others_write_the_folder() {
    let Some(mut p) = pane("sync-held") else { return };
    p.click("Push");
    colleague(&p, |prj| prj.pages[1].description = "Theirs".into());
    let head = git_in(&p.folder(), &["rev-parse", "HEAD"]);
    let hold = p.s.hold_files().unwrap();
    p.click("Pull");
    assert!(matches!(&p.st.sync.result, Some(Err(e)) if e.contains("reorganised")), "{:?}", p.st.sync.result);
    drop(hold);
    let manifest = p.s.file_name.clone().unwrap();
    let mut guest = Session::new(Project::default(), None);
    guest.replace(files(&p), Some(manifest), None);
    let _host = std::mem::replace(&mut p.s, guest);
    assert!(p.s.follows_host());
    p.click("Pull");
    assert!(matches!(&p.st.sync.result, Some(Err(e)) if e.contains("pull there")), "{:?}", p.st.sync.result);
    // What changes no file goes on.
    p.click("Fetch");
    assert!(p.shows("Fetched") && git_in(&p.folder(), &["rev-parse", "HEAD"]) == head);
}
