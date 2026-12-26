use super::super::tests::Pane;
use super::*;
use openecraft_core::model::Project;
use openecraft_core::store::ProjectFolder;
use openecraft_jobs::{Runner, Work};
use std::path::Path;
use std::sync::Mutex;

/// A pane on a committed project whose programs are allowed, with the branches shown.
fn pane(tag: &str) -> Option<Pane> {
    let mut p = Pane::new(tag);
    if !p.commit() {
        return None;
    }
    openecraft_git::foreign::foreign(&p.folder(), None).unwrap().allow(&mut p.st.answers);
    p.st.show_branches();
    // The list opens in steps.
    (0..60).for_each(|_| _ = p.draw());
    Some(p)
}

fn describe(p: &mut Pane, page: usize, text: &str) {
    p.edit(|prj: &mut Project| prj.pages[page].description = text.into());
}

fn commit(p: &mut Pane) {
    p.s.fold_committed();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", "change"]);
    p.click("Refresh");
}

fn files(p: &Pane) -> Project {
    ProjectFolder::open(Path::new(p.s.file_name.as_deref().unwrap())).unwrap().peek().unwrap().project
}

fn head(p: &Pane) -> String {
    let out = openecraft_git::git(&p.folder(), &["symbolic-ref", "--short", "HEAD"], None).unwrap();
    String::from_utf8(out).unwrap().trim().to_string()
}

/// A frame of the editor: it shows the project of the other branch.
fn frame(p: &mut Pane) -> bool {
    let taken = p.s.take_switched();
    p.s.serve_clients(true);
    p.draw();
    taken
}

fn create(p: &mut Pane, name: &str) {
    p.st.branch_act(Act::Create(name.into()), &mut p.s);
    p.draw();
    assert!(matches!(&p.st.branches.result, Some(Ok(_))), "{:?}", p.st.branches.result);
}

#[test]
fn a_switch_shows_the_other_project() {
    let Some(mut p) = pane("branches") else { return };
    let before = p.s.prj.pages[1].description.clone();
    // Not committed yet: it goes along.
    describe(&mut p, 1, "Feature");
    create(&mut p, "feature/größe");
    assert!(p.shows("Branch feature/größe") && p.s.prj.pages[1].description == "Feature");
    commit(&mut p);
    p.click("Switch to it");
    assert_eq!(head(&p), "start");
    // Until a frame shows it nothing is written.
    p.s.fold_now();
    assert!(p.s.files_held() && files(&p).pages[1].description == before);
    assert!(frame(&mut p) && p.s.prj.pages[1].description == before);
    assert!(p.shows("Switched to the branch start") && p.shows("Branch start") && p.shows("Nothing changed since the last commit"));
    assert!(!p.s.dirty());
    describe(&mut p, 2, "Start");
    p.s.fold_now();
    assert_eq!((files(&p).pages[1].description.clone(), files(&p).pages[2].description.as_str()), (before, "Start"));
    commit(&mut p);
    p.click("Switch to it");
    assert!(frame(&mut p));
    assert_eq!(p.s.prj.pages[1].description, "Feature");
    assert_ne!(p.s.prj.pages[2].description, "Start");
}

#[test]
fn changes_that_are_not_committed_offer_the_commit() {
    let Some(mut p) = pane("branches-dirty") else { return };
    p.git(&["branch", "other"]);
    p.click("Refresh");
    describe(&mut p, 1, "Mine");
    p.click("Switch to it");
    assert!(p.st.branches.not_committed && head(&p) == "start" && !frame(&mut p));
    assert!(p.s.prj.pages[1].description == "Mine" && p.s.can_undo(), "nothing was switched");
    p.click("Commit first");
    assert!(!p.st.branches.not_committed && p.shows("Commit"));
    p.click("Commit");
    p.click("Switch to it");
    assert!(frame(&mut p) && head(&p) == "other" && p.s.prj.pages[1].description != "Mine");
}

#[test]
fn only_a_merged_branch_is_deleted_and_the_refusal_is_told() {
    let Some(mut p) = pane("branches-delete") else { return };
    p.git(&["branch", "other"]);
    p.click("Refresh");
    p.click("Delete");
    assert!(matches!(&p.st.branches.result, Some(Ok((text, None))) if text.starts_with("Deleted the branch other")), "{:?}", p.st.branches.result);
    create(&mut p, "feature");
    describe(&mut p, 1, "Feature");
    commit(&mut p);
    p.click("Switch to it");
    assert!(frame(&mut p));
    p.click("Delete");
    assert!(matches!(&p.st.branches.result, Some(Err(e)) if e.contains("not merged")));
}

/// A repository with programs of its own is asked about before anything runs.
#[test]
fn a_hook_is_asked_about_before_the_switch() {
    let Some(mut p) = pane("branches-hook") else { return };
    p.git(&["branch", "other"]);
    p.click("Refresh");
    p.st.answers.clear();
    p.click("Switch to it");
    assert!(p.st.branches.question.is_some() && head(&p) == "start" && !frame(&mut p));
    p.click("Allow these programs");
    assert!(head(&p) == "other" && frame(&mut p) && p.shows("Switched to the branch other"));
}

/// Beside the window: the edits of the time of the switch are made again on the other branch, also with the pane hidden.
#[test]
fn an_edit_during_the_switch_goes_to_the_other_branch() {
    let Some(mut p) = pane("branches-beside") else { return };
    create(&mut p, "other");
    describe(&mut p, 1, "Other");
    commit(&mut p);
    let works: Arc<Mutex<Vec<Work>>> = Arc::default();
    let queue = works.clone();
    p.st.runner = Some(Runner::new(move |work| queue.lock().unwrap().push(work), || {}));
    let branch = Branch { name: "start".into(), remote: None, here: false, elsewhere: None };
    p.st.branch_act(Act::Switch(branch), &mut p.s);
    describe(&mut p, 2, "During");
    p.s.fold_now();
    let waiting = std::mem::take(&mut *works.lock().unwrap());
    waiting.into_iter().for_each(|work| work());
    assert!(head(&p) == "start" && files(&p).pages[2].description != "During");
    assert!(p.s.take_switched(), "without a frame of the pane");
    p.s.fold_now();
    assert_eq!((p.s.prj.pages[2].description.as_str(), files(&p).pages[2].description.as_str()), ("During", "During"));
    assert_ne!(p.s.prj.pages[1].description, "Other");
}
