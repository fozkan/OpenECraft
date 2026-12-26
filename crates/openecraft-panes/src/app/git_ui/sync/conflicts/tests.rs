use super::super::super::tests::Pane;
use super::super::tests::{colleague, commit, describe, files, frame, git_in, pane};
use openecraft_core::model::Project;
use openecraft_core::store::ProjectFolder;
use crate::session::Session;
use std::path::PathBuf;

/// A pane whose pull stopped at the description of page 1, with an edit of each side on the same page.
fn stopped(tag: &str) -> Option<Pane> {
    let mut p = pane(tag)?;
    p.click("Push");
    colleague(&p, |prj| {
        prj.pages[1].description = "Theirs".into();
        prj.pages[1].symbols[0].pos.x += 40.0;
    });
    p.edit(|prj: &mut Project| {
        prj.pages[1].description = "Mine".into();
        prj.pages[1].symbols[1].pos.x += 80.0;
    });
    commit(&mut p, "mine");
    p.click("Refresh");
    p.click("Pull");
    p.click("Merge all the same");
    assert!(p.shows("This branch: Mine") && p.shows("The other branch: Theirs"), "{:?}", p.st.sync.result);
    Some(p)
}

fn result(p: &Pane) -> String {
    format!("{:?}", p.st.sync.result)
}

/// The test of the plan, with an edit made while the merge waits and an undo after it.
#[test]
fn a_side_is_taken_per_property_and_the_merge_is_finished() {
    let Some(mut p) = stopped("conflict-finish") else { return };
    let before = p.s.prj.pages[1].clone();
    // Nothing is taken unasked.
    assert!(p.shows("Conflicts without a side: 1"));
    p.click("Finish the merge");
    assert!(p.shows("A merge is under way"));
    describe(&mut p, 2, "Meanwhile");
    p.click("The other branch: Theirs");
    assert!(!p.shows("Conflicts without a side: 1") && files(&p).pages[1].description == "Mine", "nothing is written yet");
    p.click("Finish the merge");
    let head = git_in(&p.folder(), &["rev-parse", "HEAD"]);
    assert!(p.shows(&format!("The merge is finished: the branch is at {}", &head[..8])), "{}", result(&p));
    assert!(!p.shows("A merge is under way") && !p.shows("This branch: Mine"));
    assert_eq!(git_in(&p.folder(), &["rev-list", "--parents", "-n", "1", "HEAD"]).split(' ').count(), 3);
    frame(&mut p);
    p.s.fold_now();
    for prj in [files(&p), Project::clone(&p.s.prj)] {
        let page = &prj.pages[1];
        assert_eq!((page.description.as_str(), prj.pages[2].description.as_str()), ("Theirs", "Meanwhile"));
        assert_eq!((page.symbols[0].pos.x, page.symbols[1].pos.x), (before.symbols[0].pos.x + 40.0, before.symbols[1].pos.x));
    }
    // The merge is no step: undo takes the own edits back, not what came in.
    p.s.undo();
    assert!(p.s.prj.pages[2].description != "Meanwhile" && p.s.prj.pages[1].description == "Theirs");
}

#[test]
fn a_merge_is_taken_back_after_a_choice_and_the_next_one_starts_without_it() {
    let Some(mut p) = stopped("conflict-back") else { return };
    p.click("The other branch: Theirs");
    p.click("Take the merge back");
    frame(&mut p);
    assert_eq!((files(&p).pages[1].description.as_str(), p.s.prj.pages[1].description.as_str()), ("Mine", "Mine"));
    colleague(&p, |prj| prj.pages[1].description = "Theirs again".into());
    p.click("Pull");
    p.click("Merge all the same");
    assert!(p.shows("The other branch: Theirs again") && p.shows("Conflicts without a side: 1"), "{}", result(&p));
}

/// The pane asks for a `git add` and a refresh: the sides taken before stay.
#[test]
fn the_choices_stay_when_another_file_is_resolved_with_git() {
    let Some(mut p) = pane("conflict-other-file") else { return };
    let notes = p.folder().join("notes.txt");
    let theirs = p.folder().parent().unwrap().join("colleague").join("notes.txt");
    std::fs::write(&notes, "1").unwrap();
    commit(&mut p, "notes");
    p.click("Push");
    colleague(&p, |prj| {
        prj.pages[1].description = "Theirs".into();
        std::fs::write(&theirs, "theirs").unwrap();
    });
    describe(&mut p, 1, "Mine");
    std::fs::write(&notes, "mine").unwrap();
    commit(&mut p, "mine");
    p.click("Refresh");
    p.click("Pull");
    p.click("Merge all the same");
    p.click("The other branch: Theirs");
    assert!(p.shows("Files are left that are not merged here: resolve them with git first"), "{}", result(&p));
    std::fs::write(&notes, "both").unwrap();
    p.git(&["add", "notes.txt"]);
    p.click("Refresh");
    assert!(!p.shows("Conflicts without a side: 1") && !p.shows("Files are left that are not merged here: resolve them with git first"), "{}", result(&p));
    p.click("Finish the merge");
    frame(&mut p);
    assert_eq!((files(&p).pages[1].description.as_str(), std::fs::read_to_string(&notes).unwrap().as_str()), ("Theirs", "both"), "{}", result(&p));
}

/// A project opened while the merge waits: it holds its writes and is finished in the pane.
#[test]
fn a_project_opened_during_a_merge_finishes_it() {
    let Some(mut p) = stopped("conflict-reopened") else { return };
    describe(&mut p, 2, "Meanwhile");
    let file = PathBuf::from(p.s.file_name.clone().unwrap());
    p.s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(&file).unwrap().load().unwrap().project;
    p.s.replace(loaded, Some(file.display().to_string()), None);
    assert!(p.s.files_held() && p.s.prj.pages[2].description == "Meanwhile");
    p.s.fold_now();
    assert_ne!(files(&p).pages[2].description, "Meanwhile");
    p.click("Refresh");
    p.click("This branch: Mine");
    p.click("Finish the merge");
    frame(&mut p);
    p.s.fold_now();
    assert!(!p.s.files_held(), "{}", result(&p));
    let now = files(&p);
    assert_eq!((now.pages[1].description.as_str(), now.pages[2].description.as_str()), ("Mine", "Meanwhile"));
}

/// A hook that came after the pull is asked about, and the choices stay when it refuses.
#[test]
fn a_hook_is_asked_about_and_a_refused_one_keeps_the_choices() {
    let Some(mut p) = stopped("conflict-hook") else { return };
    let hooks = p.folder().join(".git").join("own-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-commit"), "#!/bin/sh\necho 'not today' >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(hooks.join("pre-commit"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    p.git(&["config", "core.hooksPath", &hooks.display().to_string()]);
    p.click("The other branch: Theirs");
    p.click("Finish the merge");
    assert!(p.shows("This repository names programs itself that git can run for this step. Nothing was changed or sent yet:"), "{}", result(&p));
    p.click("Allow these programs");
    assert!(result(&p).contains("not today"), "{}", result(&p));
    assert!(p.shows("A merge is under way") && !p.shows("Conflicts without a side: 1") && p.s.files_held());
    assert_eq!(files(&p).pages[1].description, "Mine");
    std::fs::remove_file(hooks.join("pre-commit")).unwrap();
    p.click("Finish the merge");
    frame(&mut p);
    assert_eq!(files(&p).pages[1].description, "Theirs", "{}", result(&p));
}

#[test]
fn values_that_begin_alike_are_shown_from_where_they_differ() {
    let values = |a: &str, b: &str| super::same_start(&[Some(a.into()), None, Some(b.into())]);
    assert_eq!(values("{\n  \"id\": 1,\n  \"x\": 1\n}", "{\n  \"id\": 1,\n  \"x\": 2\n}"), "{\n  \"id\": 1,\n".len());
    assert_eq!((values("same", "same"), super::same_start(&[None, None, Some("new".into())])), (0, 0));
}

#[test]
fn a_long_value_is_cut_beside_its_button() {
    assert_eq!(super::short("one\n  two"), "one two");
    let long = "ä".repeat(super::SHOWN + 1);
    assert_eq!(super::short(&long), format!("{}…", "ä".repeat(super::SHOWN)));
}
