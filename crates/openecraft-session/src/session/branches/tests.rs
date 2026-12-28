use super::*;
use crate::session::folding::{gated, manifest, names, rename_page, Gated};
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};

/// A session on a demo project folder made for the test `tag`.
fn folder(tag: &str) -> Session {
    let dir = std::env::temp_dir().join(format!("openecraft-branches-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut plant = demo_project();
    plant.info.id = Project::new_with_id().info.id;
    ProjectFolder::create(&dir.join("plant"), &plant).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s
}

fn describe(s: &mut Session, text: &str) {
    s.prj.test_edit().pages[0].description = text.into();
    s.commit(true);
}

#[test]
fn a_branch_shows_its_own_project_and_writes_its_steps() {
    let mut s = folder("show");
    let (main, file) = (s.prj.pages[0].description.clone(), s.file_name.clone());
    s.create_branch("agent").unwrap();
    assert_eq!(s.branch_names(), ["agent"]);
    assert!(s.create_branch("agent").is_err(), "exists already");
    s.enter_branch("agent").unwrap();
    assert_eq!(s.branch_name(), Some("agent"));
    assert!(s.create_branch("other").is_err(), "a branch of a branch is not made");
    describe(&mut s, "On the branch");
    assert!(!s.branch_changes("agent").unwrap().is_empty());
    assert_eq!(s.leave_branch().unwrap().as_deref(), Some("agent"));
    assert_eq!(s.prj.pages[0].description, main, "the project waited unchanged");
    assert_eq!(s.file_name, file, "and is attached to its folder again");
    // The steps were written: read back from the folder.
    assert_eq!(s.read_branch("agent").unwrap().project().unwrap().pages[0].description, "On the branch");
}

#[test]
fn a_branch_merged_without_changes_does_not_count_as_merged() {
    let mut s = folder("merge-empty");
    s.create_branch("b").unwrap();
    s.merge_branch("b", &BTreeMap::new(), false).unwrap();
    s.enter_branch("b").unwrap();
    describe(&mut s, "Branch");
    s.leave_branch().unwrap();
    s.merge_branch("b", &BTreeMap::new(), false).unwrap();
    assert_eq!(s.prj.pages[0].description, "Branch");
}

#[test]
fn merging_a_branch_is_one_undo_step_and_a_conflict_needs_a_side() {
    let mut s = folder("merge");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    describe(&mut s, "Branch");
    assert!(s.merge_branch("b", &BTreeMap::new(), false).is_err(), "merging needs the project");
    s.leave_branch().unwrap();
    let before = s.prj.project.clone();
    s.merge_branch("b", &BTreeMap::new(), false).unwrap();
    assert_eq!(s.prj.pages[0].description, "Branch");
    s.undo();
    assert!(s.prj.project == before, "one undo step");
    describe(&mut s, "Main");
    let again = s.merge_branch("b", &BTreeMap::new(), false).unwrap_err();
    assert!(again[0].file.is_empty() && again[0].place.contains("merged before"), "{again:?}");
    let conflicts = s.merge_branch("b", &BTreeMap::new(), true).unwrap_err();
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert_eq!(s.prj.pages[0].description, "Main");
    s.merge_branch("b", &BTreeMap::from([(conflicts[0].file.clone(), Side::Theirs)]), true).unwrap();
    assert_eq!(s.prj.pages[0].description, "Branch");
}

#[test]
fn branches_need_a_folder_and_valid_names() {
    let mut s = folder("names");
    assert!(s.create_branch("../x").is_err());
    assert!(s.enter_branch("nothing").is_err());
    s.create_branch("a").unwrap();
    s.enter_branch("a").unwrap();
    assert!(s.discard_branch("a").is_err(), "not the one shown");
    s.leave_branch().unwrap();
    s.discard_branch("a").unwrap();
    assert!(s.branch_names().is_empty());
    let mut file = Session::new(demo_project(), None);
    assert!(file.create_branch("a").is_err(), "a project without a folder has no branches");
}

#[test]
fn who_may_not_edit_the_project_makes_and_removes_no_branch() {
    let mut s = folder("rights");
    s.create_branch("a").unwrap();
    s.rights = openecraft_core::collab::Rights::of_role(openecraft_core::collab::ProjectRole::Viewer);
    assert!(s.create_branch("b").is_err());
    assert!(s.discard_branch("a").is_err());
    assert_eq!(s.branch_names(), ["a"]);
}

#[test]
fn a_branch_shown_has_nothing_to_save_and_another_project_leaves_it() {
    let mut s = folder("dirty");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    describe(&mut s, "Branch");
    assert!(!s.dirty(), "the step is written to the branch");
    s.replace(demo_project(), None, None);
    assert_eq!(s.branch_name(), None);
}

/// The operations file of the branch `name`.
fn ops(s: &Session, name: &str) -> PathBuf {
    s.branches_manifest().unwrap().with_file_name("branches").join(name).join("ops.jsonl")
}

#[test]
fn a_branch_that_cannot_be_written_is_unsaved_and_not_left() {
    let mut s = folder("foreign");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    let file = ops(&s, "b");
    std::fs::write(&file, "\n").unwrap();
    describe(&mut s, "Mine");
    s.commit(true);
    assert_eq!(s.take_notes().len(), 1, "told once");
    assert!(s.dirty());
    assert!(s.leave_branch().is_err());
    assert!(s.enter_branch("nothing").is_err());
    assert_eq!((s.branch_name(), s.prj.pages[0].description.as_str()), (Some("b"), "Mine"));
    assert_eq!(std::fs::read(&file).unwrap(), b"\n", "the other program's changes stay");
}

#[test]
fn undo_and_commands_on_a_branch_are_written_too() {
    let mut s = folder("undo");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    describe(&mut s, "One");
    describe(&mut s, "Two");
    s.undo();
    s.commit(true);
    assert!(!s.dirty());
    assert_eq!(s.branches().unwrap().open("b").unwrap().branch.project().unwrap().pages[0].description, "One");
}

/// What another program wrote into the folder while a branch was shown is there when the branch is left.
#[test]
fn the_project_is_read_again_when_a_branch_is_left() {
    let mut s = folder("reread");
    describe(&mut s, "Before");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    let manifest = s.branches_manifest().unwrap();
    let program = ProjectFolder::open(&manifest).unwrap();
    let mut other = program.load().unwrap().project;
    assert_eq!(other.pages[0].description, "Before", "the folder has what was shown");
    other.pages[0].description = "Another program".into();
    program.save(&other).unwrap();
    s.leave_branch().unwrap();
    assert_eq!(s.prj.pages[0].description, "Another program");
    assert!(!s.dirty() && s.saves_per_operation());
}

/// Objects made on two branches and in the project after opening it again never have the same id.
#[test]
fn ids_of_branches_and_the_project_never_meet() {
    let mut s = folder("ids");
    for name in ["a", "b"] {
        s.create_branch(name).unwrap();
    }
    let mut ids = Vec::new();
    for name in ["a", "b", ""] {
        if name.is_empty() {
            s.leave_branch().unwrap();
        } else {
            s.enter_branch(name).unwrap();
        }
        let mut next = s.prj.project.clone();
        ids.push(next.new_id());
    }
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2], "{ids:?}");
}

#[test]
fn a_branch_saved_as_a_project_gets_an_id_of_its_own() {
    let mut s = folder("save-as");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    let before = s.id_for_save("elsewhere.oec");
    assert!(!before.is_empty() && s.prj.info.id != before);
    s.file_name = Some("elsewhere.oec".into());
    s.attach_store();
    assert_eq!(s.branch_name(), None);
}

#[test]
fn a_host_that_shows_a_branch_takes_no_request_for_the_project_until_it_is_back() {
    use openecraft_core::engine::object::{PropRef, Value};
    use openecraft_core::engine::{ClientId, Op, Origin, Txn, TypedOp, PROJECT};
    use openecraft_core::store::local::{is_hosted, Client, Join};
    let mut s = folder("host");
    assert!(s.is_host());
    s.create_branch("b").unwrap();
    let page = &s.prj.pages[0];
    let name = page.name.clone();
    let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(name.clone()), after: Value::Text("From the command line".into()) };
    let txn = Txn::new(ClientId(1), Origin::Cli, "rename_page", 0, vec![Op::Typed(op)]);
    let dir = s.branches_manifest().unwrap().parent().unwrap().to_path_buf();
    let project_dir = dir.clone();
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        client.apply(&txn)
    });
    let start = std::time::Instant::now();
    while !s.has_requests() && start.elapsed() < std::time::Duration::from_secs(10) {
        s.serve_clients(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.has_requests(), "kept for the end of an edit");
    s.enter_branch("b").unwrap();
    assert!(!s.is_host() && !is_hosted(&openecraft_core::fsys::Native, &project_dir), "the folder is free for other programs");
    assert!(!s.serve_clients(true));
    assert_eq!(s.prj.pages[0].name, name, "the branch does not get it");
    assert!(asking.join().unwrap().is_err(), "the other program hears that it is not done");
    s.leave_branch().unwrap();
    assert!(s.is_host());
}

/// [`folder`] whose journal holds, from a program that ended before its fold, renames of pages 0 and 1 from names the
/// files do not have: opening it leaves two conflicts.
fn folder_with_conflicts(tag: &str) -> Session {
    use openecraft_core::engine::{journal::Line, ClientId, Op, Origin, PropRef, Txn, TypedOp, Value, PROJECT};
    use openecraft_core::store::journal;
    let s = folder(tag);
    let manifest = s.branches_manifest().unwrap();
    let rename = |object: u64, after: &str| TypedOp::SetProp { object, page: PROJECT, prop: PropRef::PageName, before: Value::Text("Before".into()), after: Value::Text(after.into()) };
    let ops = vec![rename(s.prj.pages[0].id, "Ours 0"), rename(s.prj.pages[1].id, "Ours 1")];
    drop(s);
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, ops.into_iter().map(Op::Typed).collect());
    let dir = manifest.parent().unwrap().join(journal::DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("1-2026-12-03-dead.jsonl"), Line::at(5, 1, "dead", &txn, 0).to_json()).unwrap();
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    assert_eq!(s.replay_conflicts().len(), 2);
    s
}

#[test]
fn undecided_conflicts_of_the_journal_wait_with_the_project_a_branch_left() {
    let mut s = folder_with_conflicts("undecided");
    let (list, waiting) = (s.replay_list(), s.replay_conflicts().to_vec());
    s.create_branch("a").unwrap();
    s.create_branch("b").unwrap();
    s.enter_branch("a").unwrap();
    assert!(s.replay_conflicts().is_empty(), "they are not the branch's");
    let shown = s.prj.pages[0].name.clone();
    assert!(s.take_replayed(&[0]).is_err() && s.take_replayed(&[]).is_err());
    assert_eq!(s.prj.pages[0].name, shown);
    // Over another branch and back.
    s.enter_branch("b").unwrap();
    assert!(s.replay_conflicts().is_empty());
    s.leave_branch().unwrap();
    assert_eq!(s.replay_conflicts(), waiting);
    assert_eq!(s.replay_list(), list, "the dialog does not open again");
    s.take_replayed(&[0]).unwrap();
    assert_eq!(s.prj.pages[0].name, "Ours 0");
}

#[test]
fn a_value_of_the_journal_taken_is_not_undone_or_redone_on_a_branch() {
    let mut s = folder_with_conflicts("undo-taken");
    let files = s.prj.pages[0].name.clone();
    s.create_branch("b").unwrap();
    s.take_replayed(&[0]).unwrap();
    s.enter_branch("b").unwrap();
    assert_eq!(s.prj.pages[0].name, files, "the branch started before");
    assert!(!s.can_undo() && !s.history.can_redo());
    s.leave_branch().unwrap();
    assert_eq!(s.prj.pages[0].name, "Ours 0");
    assert!(s.replay_conflicts().is_empty(), "decided");
    s.undo();
    s.enter_branch("b").unwrap();
    assert!(!s.can_undo() && !s.history.can_redo());
}

/// The section `front` of the first page, handed to the branch `sub`.
fn handed_out(tag: &str) -> Session {
    let mut s = folder(tag);
    let filter = format!("page.name = \"{}\"", s.prj.pages[0].name);
    s.prj.test_edit().forms.view_defs.push(openecraft_core::forms::ViewDef { name: "front".into(), filter, working_section: true, ..Default::default() });
    s.commit(true);
    s.create_subproject("sub", "front").unwrap();
    s
}

fn held_by(s: &Session) -> Vec<&str> {
    s.prj.held_sections().map(|h| h.branch.as_str()).collect()
}

#[test]
fn a_subproject_edits_its_section_alone_and_merges_as_one_undo_step() {
    let mut s = handed_out("sub");
    assert_eq!(held_by(&s), ["sub"]);
    let main = s.prj.pages[0].description.clone();
    describe(&mut s, "Main");
    assert_eq!(s.prj.pages[0].description, main, "the project leaves the section as it is");
    assert!(s.take_notes().iter().any(|n| n.contains("front (sub)")));
    s.enter_branch("sub").unwrap();
    s.prj.test_edit().pages[1].description = "Outside".into();
    s.commit(true);
    assert_ne!(s.prj.pages[1].description, "Outside");
    assert!(s.take_notes().iter().any(|n| n.contains("front")));
    describe(&mut s, "Branch");
    s.leave_branch().unwrap();
    s.merge_branch("sub", &BTreeMap::new(), false).unwrap();
    assert_eq!((s.prj.pages[0].description.as_str(), held_by(&s).len()), ("Branch", 0));
    s.undo();
    assert_eq!((s.prj.pages[0].description.as_str(), held_by(&s)), (main.as_str(), vec!["sub"]), "one step takes the merge back");
    s.redo();
    describe(&mut s, "Main");
    assert_eq!(s.prj.pages[0].description, "Main", "the section is the project's again");
}

/// What the guard refuses is told before: in the project what is held, on the branch what is outside.
#[test]
fn what_is_read_only_ends_with_the_merge_the_release_and_the_discard() {
    let mut s = handed_out("read-only");
    let (front, other) = (s.prj.pages[0].id, s.prj.pages[1].id);
    let shut = |s: &Session| [front, other].map(|id| s.read_only().page(id).is_some());
    assert_eq!(shut(&s), [true, false]);
    assert!(s.read_only().page(front).unwrap().contains("front (sub)"));
    assert!(Arc::ptr_eq(&s.read_only(), &s.read_only()), "made once per state");
    s.enter_branch("sub").unwrap();
    assert_eq!(shut(&s), [false, true]);
    s.leave_branch().unwrap();
    s.merge_branch("sub", &BTreeMap::new(), false).unwrap();
    assert_eq!(shut(&s), [false, false]);
    s.undo();
    assert_eq!(shut(&s), [true, false], "the undo of the merge holds it again");
    s.release_section("sub").unwrap();
    assert_eq!(shut(&s), [false, false]);
    s.create_subproject("next", "front").unwrap();
    assert_eq!(shut(&s), [true, false]);
    s.discard_branch("next").unwrap();
    assert_eq!(shut(&s), [false, false]);
}

#[test]
fn a_released_or_discarded_subproject_gives_its_section_back() {
    let mut s = handed_out("release");
    assert!(s.create_subproject("other", "front").is_err(), "held by sub");
    assert_eq!(s.branch_names(), ["sub"]);
    s.release_section("sub").unwrap();
    assert_eq!((held_by(&s).len(), s.branch_names()), (0, vec!["sub".to_string()]));
    describe(&mut s, "Main");
    assert_eq!(s.prj.pages[0].description, "Main");
    s.create_subproject("other", "front").unwrap();
    // The branch shown does not tell what is held: the project does, and it cannot take the release meanwhile.
    s.enter_branch("sub").unwrap();
    assert!(s.discard_branch("other").unwrap_err().contains("sub"));
    assert_eq!(s.branch_names(), ["other", "sub"]);
    s.leave_branch().unwrap();
    assert_eq!(held_by(&s), ["other"]);
    s.discard_branch("other").unwrap();
    assert!(held_by(&s).is_empty());
    // One that holds nothing goes while another is shown.
    s.create_branch("whole").unwrap();
    s.enter_branch("whole").unwrap();
    s.discard_branch("sub").unwrap();
}

fn descriptions(s: &Session) -> [&str; 2] {
    [&s.prj.pages[0].description, &s.prj.pages[1].description]
}

/// The subproject "sub" shown with "Branch" on its page, and "Main" on the other page of the project since.
fn apart(tag: &str) -> Session {
    let mut s = handed_out(tag);
    s.prj.test_edit().pages[1].description = "Main".into();
    s.commit(true);
    s.enter_branch("sub").unwrap();
    describe(&mut s, "Branch");
    s
}

#[test]
fn an_update_is_one_undo_step_of_the_branch() {
    let mut s = apart("update");
    let before = s.prj.pages[1].description.clone();
    assert!(s.update_branch(&BTreeMap::new()).unwrap());
    assert_eq!((descriptions(&s), s.branch_name()), (["Branch", "Main"], Some("sub")));
    assert_eq!(s.branch_changes("sub").unwrap().len(), 1, "its own change alone");
    assert!(!s.update_branch(&BTreeMap::new()).unwrap(), "nothing new, no step");
    let stored = |s: &Session| {
        let dir = s.branches_manifest().unwrap();
        let b = Branches::new(openecraft_core::fsys::native(), dir.parent().unwrap()).open("sub").unwrap().branch;
        (b.project().unwrap().pages[1].description.clone(), b.changes().unwrap().len())
    };
    assert_eq!(stored(&s), ("Main".into(), 1));
    s.undo();
    s.commit(true);
    assert_eq!((descriptions(&s), stored(&s)), (["Branch", before.as_str()], (before.clone(), 1)));
    assert_eq!(s.branch_changes("sub").unwrap().len(), 1, "what the project changed is no change of the branch");
    s.redo();
    s.commit(true);
    assert_eq!(stored(&s), ("Main".into(), 1));
    // The section is still the limit, and the merge brings the branch's change alone.
    s.prj.test_edit().pages[1].description = "Outside".into();
    s.commit(true);
    assert_eq!(descriptions(&s), ["Branch", "Main"]);
    s.leave_branch().unwrap();
    s.merge_branch("sub", &BTreeMap::new(), false).unwrap();
    assert_eq!(descriptions(&s), ["Branch", "Main"]);
}

#[test]
fn an_update_with_what_the_project_protected_is_undone_and_redone() {
    let mut s = folder("update-protected");
    s.create_branch("b").unwrap();
    let (id, before) = (s.prj.pages[1].id, s.prj.pages[1].description.clone());
    s.prj.test_edit().pages[1].description = "Main".into();
    s.commit(true);
    s.edit(openecraft_core::engine::Origin::Editor, openecraft_core::model::protection::SET_PROTECTION, |p| p.protection.objects.insert(id, Default::default()));
    s.enter_branch("b").unwrap();
    assert!(s.update_branch(&BTreeMap::new()).unwrap());
    assert!(s.prj.protection.objects.contains_key(&id));
    s.undo();
    assert!(s.refused.is_empty(), "{:?}", s.refused);
    assert_eq!((s.prj.pages[1].description.as_str(), s.prj.protection.objects.len()), (before.as_str(), 0));
    s.redo();
    assert!(s.refused.is_empty(), "{:?}", s.refused);
    assert_eq!((s.prj.pages[1].description.as_str(), s.prj.protection.objects.len()), ("Main", 1));
}

/// An edit still open goes into the update as a step of its own, and a page the project deleted is not shown any more.
#[test]
fn an_update_keeps_an_edit_not_committed_yet() {
    let mut s = apart("update-open");
    s.leave_branch().unwrap();
    let last = s.prj.pages.len() - 1;
    s.prj.test_edit().pages.remove(last);
    s.commit(true);
    s.enter_branch("sub").unwrap();
    s.page = last;
    s.prj.test_edit().pages[0].name = "Open".into();
    assert!(s.has_open_ops());
    assert!(s.update_branch(&BTreeMap::new()).unwrap());
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.pages.len(), s.page), ("Open", last, last - 1));
    s.undo();
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.pages.len()), ("Open", last + 1));
}

#[test]
fn an_update_asks_for_a_side_and_changes_nothing_until_then() {
    let mut s = folder("update-sides");
    assert!(s.update_branch(&BTreeMap::new()).is_err(), "no branch is shown");
    s.create_branch("b").unwrap();
    describe(&mut s, "Main");
    s.enter_branch("b").unwrap();
    describe(&mut s, "Branch");
    let list = s.update_branch(&BTreeMap::new()).unwrap_err();
    assert_eq!((list.len(), s.prj.pages[0].description.as_str()), (1, "Branch"));
    let take = list.iter().map(|c| (c.file.clone(), Side::Theirs)).collect();
    assert!(s.update_branch(&take).unwrap());
    assert!(!s.update_branch(&BTreeMap::new()).unwrap(), "decided once");
    s.leave_branch().unwrap();
    s.merge_branch("b", &BTreeMap::new(), false).unwrap();
    assert_eq!(s.prj.pages[0].description, "Branch");
}

/// The files of a branch may be written by another program: a person who merges it is told what it signs.
#[test]
fn a_merge_tells_the_sign_offs_the_branch_brings() {
    let mut s = folder("merge-signed");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    s.prj.test_edit().inspection.header.signed_by = "Anna".into();
    s.commit(true);
    s.leave_branch().unwrap();
    s.take_notes();
    s.merge_branch("b", &BTreeMap::new(), false).unwrap();
    assert_eq!(s.prj.inspection.header.signed_by, "Anna");
    let notes = s.take_notes();
    assert!(notes.iter().any(|n| n.contains("inspection report")), "{notes:?}");
}

/// A change of a signed report takes the signature away, which is told.
#[test]
fn a_signature_cleared_by_an_edit_is_told() {
    let mut s = folder("signature-cleared");
    s.prj.test_edit().inspection.header.signed_by = "Anna".into();
    s.commit(true);
    s.take_notes();
    openecraft_core::inspection::set_header_all(&mut s.prj.test_edit(), [("ze", "0.3")]).unwrap();
    s.commit(true);
    assert!(s.prj.inspection.header.signed_by.is_empty());
    let notes = s.take_notes();
    assert!(notes.iter().any(|n| n.contains("Anna")), "{notes:?}");
}

/// The branch "b" of a folder behind a gate, shown, with threads for its writes.
fn beside() -> (Arc<Gated>, Session) {
    let (gated, mut s) = gated();
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    (gated, s)
}

/// The names of the pages of "b" in the folder, as another program reads them.
fn stored(gated: &Gated) -> [String; 2] {
    let files: Fs = gated.fs.clone();
    let branch = Branches::new(files, manifest().parent().unwrap()).open("b").unwrap().branch;
    names(&branch.project().unwrap()).map(str::to_string)
}

#[test]
fn the_window_goes_on_while_a_branch_is_written_and_the_newest_state_is_next() {
    let (gated, mut s) = beside();
    let before = stored(&gated);
    gated.set(|g| g.pass = Some(0));
    rename_page(&mut s, 0, "First");
    s.commit(true);
    assert!(gated.stopped(&s) && s.is_folding() && s.dirty() && !s.needs_copy());
    rename_page(&mut s, 1, "Second");
    rename_page(&mut s, 1, "Third");
    s.commit(true);
    assert_eq!(stored(&gated), before, "the file before is whole until the new one is");
    let state = s.on_branch.as_ref().unwrap().writing.as_ref().unwrap().state;
    assert_ne!(state, s.history.state(), "one write at a time");
    gated.open();
    s.on_branch.as_ref().unwrap().writing.as_ref().unwrap().job.wait();
    assert_eq!(stored(&gated), ["First".to_string(), before[1].clone()]);
    s.commit(true);
    // The write may be over already: its state is then the one written.
    let on = s.on_branch.as_ref().unwrap();
    assert_eq!(on.writing.as_ref().map(|w| w.state).or(on.written), Some(s.history.state()), "the steps between are not written alone");
    s.finish_fold();
    assert_eq!(stored(&gated), ["First", "Third"]);
    assert!(!s.dirty() && !s.is_folding() && s.take_notes().is_empty());
}

#[test]
fn a_branch_that_fails_beside_the_window_is_told_once_and_written_with_the_next_step() {
    let (gated, mut s) = beside();
    let before = stored(&gated);
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "First");
    for _ in 0..3 {
        s.finish_fold();
        s.commit(true);
    }
    assert_eq!(s.take_notes().len(), 1, "told once");
    assert!(s.dirty() && s.needs_copy() && !s.is_folding());
    assert_eq!(stored(&gated), before);
    gated.set(|g| g.full = false);
    rename_page(&mut s, 1, "Second");
    s.finish_fold();
    assert!(!s.dirty() && s.take_notes().is_empty());
    assert_eq!(stored(&gated), ["First", "Second"]);
}

/// The file is about to get the step undone: a crash would leave it in the branch.
#[test]
fn an_undo_during_the_write_of_a_branch_is_unsaved_until_it_is_written_again() {
    let (gated, mut s) = beside();
    let before = stored(&gated);
    gated.set(|g| g.pass = Some(0));
    rename_page(&mut s, 0, "First");
    s.commit(true);
    assert!(gated.stopped(&s));
    s.undo();
    assert_eq!(s.on_branch.as_ref().unwrap().written, Some(s.history.state()));
    assert!(s.dirty());
    gated.open();
    s.finish_fold();
    assert!(!s.dirty());
    assert_eq!(stored(&gated), before);
}

#[test]
fn a_branch_that_could_not_be_written_is_tried_once_more_when_it_is_left() {
    let ways: [fn(Session); 2] = [|mut s| s.replace(Project::default(), None, None), drop];
    for way in ways {
        let (gated, mut s) = beside();
        gated.set(|g| g.full = true);
        rename_page(&mut s, 0, "First");
        s.commit(true);
        s.finish_fold();
        assert!(s.dirty() && stored(&gated)[0] != "First");
        gated.set(|g| g.full = false);
        way(s);
        assert_eq!(stored(&gated)[0], "First");
    }
}

#[test]
fn what_the_user_discards_of_a_branch_is_not_written_when_it_is_left() {
    let ways: [fn(Session); 3] = [|mut s| s.replace(Project::default(), None, None), drop, |mut s| _ = s.leave_branch().unwrap()];
    for way in ways {
        let (gated, mut s) = beside();
        let before = stored(&gated);
        gated.set(|g| g.full = true);
        rename_page(&mut s, 0, "First");
        s.commit(true);
        s.discard_unfolded();
        gated.set(|g| g.full = false);
        way(s);
        assert_eq!(stored(&gated), before);
    }
}

/// The project the changes were discarded for did not open, and the user goes on.
#[test]
fn a_discard_holds_only_for_what_the_user_was_asked_about() {
    let discarded = || {
        let (gated, mut s) = beside();
        gated.set(|g| g.full = true);
        rename_page(&mut s, 0, "First");
        s.commit(true);
        s.discard_unfolded();
        assert!(s.dirty());
        gated.set(|g| g.full = false);
        (gated, s)
    };
    // Back to the project from the pane.
    let (gated, mut s) = discarded();
    s.keep_discarded();
    s.leave_branch().unwrap();
    assert_eq!(stored(&gated)[0], "First");
    // Saved as a project of its own.
    let (gated, mut s) = discarded();
    s.attach_store();
    assert!(s.branch_name().is_none());
    assert_eq!(stored(&gated)[0], "First");
    // The same state again, written on this thread.
    let (gated, mut s) = discarded();
    s.set_runner(None);
    s.undo();
    s.commit(true);
    assert_ne!(stored(&gated)[0], "First");
    s.redo();
    s.commit(true);
    assert!(!s.dirty());
    assert_eq!(stored(&gated)[0], "First");
}

/// With an edit still open: it goes too, and does not take the discarded steps along.
#[test]
fn an_edit_open_when_the_user_discards_is_not_written_either() {
    use openecraft_core::engine::{PropRef, TypedOp, Value};
    let (gated, mut s) = beside();
    let before = stored(&gated);
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "First");
    s.commit(true);
    s.finish_fold();
    let op = TypedOp::set(&s.prj, s.prj.pages[1].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    s.discard_unfolded();
    gated.set(|g| g.full = false);
    s.leave_branch().unwrap();
    assert_eq!(stored(&gated), before);
}

#[test]
fn a_branch_that_cannot_be_written_is_told_once_when_another_one_is_entered() {
    let (gated, mut s) = gated();
    s.create_branch("b").unwrap();
    s.create_branch("c").unwrap();
    s.enter_branch("b").unwrap();
    // Before the step: the write begins with it.
    gated.set(|g| g.killed = true);
    rename_page(&mut s, 0, "First");
    s.commit(true);
    assert!(s.enter_branch("c").is_err() && s.branch_name() == Some("b"));
    assert!(s.take_notes().is_empty(), "the caller tells it");
}

/// The share renames the file and loses the answer: no other program changed the branch.
#[test]
fn a_branch_written_without_an_answer_of_the_share_goes_on() {
    let (gated, mut s) = beside();
    gated.set(|g| g.unanswered = true);
    rename_page(&mut s, 0, "First");
    s.commit(true);
    s.finish_fold();
    assert!(s.dirty() && s.take_notes().len() == 1);
    assert_eq!(stored(&gated)[0], "First");
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    s.finish_fold();
    assert!(!s.dirty() && s.take_notes().is_empty());
    assert_eq!(stored(&gated), ["First", "Second"]);
    // Undone after such a write: the file has the step.
    gated.set(|g| g.unanswered = true);
    rename_page(&mut s, 0, "Third");
    s.commit(true);
    s.finish_fold();
    assert_eq!(stored(&gated)[0], "Third");
    s.undo();
    s.finish_fold();
    assert!(!s.dirty());
    assert_eq!(stored(&gated), ["First", "Second"]);
}

#[test]
fn leaving_replacing_merging_and_closing_wait_for_the_branch() {
    let ways: [fn(Session); 4] = [
        |mut s| assert_eq!(s.leave_branch().unwrap().as_deref(), Some("b")),
        |mut s| s.replace(Project::default(), None, None),
        |mut s| {
            s.leave_branch().unwrap();
            s.merge_branch("b", &BTreeMap::new(), false).unwrap();
            assert_eq!(names(&s.prj), ["First", "Second"]);
        },
        drop,
    ];
    for way in ways {
        let (gated, mut s) = beside();
        gated.set(|g| g.pass = Some(0));
        rename_page(&mut s, 0, "First");
        s.commit(true);
        assert!(gated.stopped(&s));
        rename_page(&mut s, 1, "Second");
        let opener = std::thread::spawn({
            let gated = gated.clone();
            move || {
                std::thread::sleep(std::time::Duration::from_millis(20));
                gated.open();
            }
        });
        way(s);
        opener.join().unwrap();
        assert_eq!(stored(&gated), ["First", "Second"]);
    }
}

/// The program ends at every change of the write of a step, and of an update, which gives the branch another start.
#[test]
fn a_kill_at_any_change_of_a_branch_write_leaves_the_old_or_the_new_branch() {
    for update in [false, true] {
        for changes in 0.. {
            let (gated, mut s) = beside();
            rename_page(&mut s, 0, "First");
            s.leave_branch().unwrap();
            let old = [String::from("First"), s.prj.pages[1].name.clone()];
            if update {
                rename_page(&mut s, 1, "Main");
                s.commit(true);
                s.finish_fold();
            }
            s.enter_branch("b").unwrap();
            assert_eq!(stored(&gated), old);
            gated.set(|g| g.pass = Some(changes));
            let new = if update {
                assert!(s.update_branch(&BTreeMap::new()).unwrap());
                ["First", "Main"]
            } else {
                rename_page(&mut s, 1, "Second");
                ["First", "Second"]
            };
            s.commit(true);
            let stopped = gated.stopped(&s);
            gated.set(|g| (g.killed, g.pass) = (true, None));
            if let Some(Writing { job, .. }) = &s.on_branch.as_ref().unwrap().writing {
                job.wait();
            }
            std::mem::forget(s);
            let found = stored(&gated);
            assert!(found == old || found == new, "killed after {changes} changes, update {update}: {found:?}");
            if !stopped {
                assert_eq!(found, new);
                assert!(changes > if update { 4 } else { 1 }, "the job made changes");
                break;
            }
        }
    }
}
