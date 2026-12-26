use super::*;
use crate::testing::{run, session, temp_dir};

/// A session on a demo project folder in `dir`, with the name of its first page.
fn folder(dir: &str) -> (Session, String) {
    let mut s = session();
    let manifest = temp_dir(dir).join("plant").join("plant.oecproj");
    run(&mut s, "new_project", json!({ "demo": true, "path": manifest.to_str().unwrap() })).unwrap();
    let page = s.project().unwrap().pages[0].name.clone();
    (s, page)
}

fn description(s: &Session) -> String {
    s.project().unwrap().pages[0].description.clone()
}

#[test]
fn a_branch_keeps_its_changes_apart_until_it_is_merged() {
    let (mut s, page) = folder("branch-merge");
    let main = description(&s);
    run(&mut s, "branch_create", json!({ "name": "agent" })).unwrap();
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["branches"], json!(["agent"]));
    run(&mut s, "branch_switch", json!({ "name": "agent" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "On the branch" })).unwrap();
    assert!(run(&mut s, "save_project", json!({})).is_err(), "a branch is not saved over the project");
    assert!(run(&mut s, "branch_merge", json!({ "name": "agent" })).is_err(), "merging needs the project");
    let review = run(&mut s, "branch_changes", json!({})).unwrap();
    assert!(!review["changes"].as_array().unwrap().is_empty(), "{review}");
    run(&mut s, "branch_switch", json!({})).unwrap();
    assert_eq!(description(&s), main, "the project did not change");
    // The changes were written: they are read back from the folder.
    let stored = read(&s, "agent").unwrap();
    assert_eq!(stored.project().unwrap().pages[0].description, "On the branch");
    let preview = run(&mut s, "branch_merge", json!({ "name": "agent", "dry_run": true })).unwrap();
    assert_eq!(preview["conflicts"], json!([]));
    assert_eq!(description(&s), main, "a dry run changes nothing");
    crate::testing::one_step(&mut s, "branch_merge", json!({ "name": "agent" }), "branch_merge");
    assert_eq!(description(&s), "On the branch");
    run(&mut s, "branch_discard", json!({ "name": "agent" })).unwrap();
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["branches"], json!([]));
}

#[test]
fn a_conflict_refuses_the_merge_until_a_side_is_taken() {
    let (mut s, page) = folder("branch-conflict");
    run(&mut s, "branch_create", json!({ "name": "b" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    run(&mut s, "branch_switch", json!({})).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Main" })).unwrap();
    let preview = run(&mut s, "branch_merge", json!({ "name": "b", "dry_run": true })).unwrap();
    let file = preview["conflicts"][0]["file"].as_str().unwrap().to_string();
    let e = run(&mut s, "branch_merge", json!({ "name": "b" })).unwrap_err();
    assert!(e.contains(&file), "{e}");
    assert_eq!(description(&s), "Main");
    run(&mut s, "branch_merge", json!({ "name": "b", "take": format!("{file}=theirs") })).unwrap();
    assert_eq!(description(&s), "Branch");
}

#[test]
fn names_and_branches_are_checked() {
    let (mut s, _) = folder("branch-names");
    assert!(run(&mut s, "branch_create", json!({ "name": "../x" })).is_err());
    run(&mut s, "branch_create", json!({ "name": "a" })).unwrap();
    assert!(run(&mut s, "branch_create", json!({ "name": "a" })).is_err(), "exists already");
    assert!(run(&mut s, "branch_switch", json!({ "name": "nothing" })).is_err());
    assert!(sides("f=both").is_err());
    assert_eq!(sides("pages/1.json=ours, x=theirs").unwrap().len(), 2);
    let mut file = session();
    run(&mut file, "new_project", json!({ "demo": true })).unwrap();
    assert!(run(&mut file, "branch_create", json!({ "name": "a" })).is_err(), "a project without a folder has no branches");
}

/// `AGENT` is the folder of `agent` on Windows and macOS: it must not pass as another branch.
#[test]
fn the_branch_worked_on_is_not_discarded_in_another_letter_case() {
    let (mut s, _) = folder("branch-case");
    run(&mut s, "branch_create", json!({ "name": "agent" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "agent" })).unwrap();
    assert!(run(&mut s, "branch_discard", json!({ "name": "AGENT" })).is_err());
    assert!(run(&mut s, "branch_switch", json!({ "name": "AGENT" })).is_err());
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap(), json!({ "branches": ["agent"], "current": "agent", "held": [] }));
}

#[test]
fn an_agent_kept_on_a_branch_edits_only_it_and_cannot_merge() {
    let (mut s, page) = folder("branch-agent");
    let main = description(&s);
    s.mcp_branch = Some("agent".into());
    crate::mcp::keep_on_branch(&mut s, "set_page").unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Agent" })).unwrap();
    assert!(crate::mcp::keep_on_branch(&mut s, "branch_merge").is_err());
    assert!(crate::mcp::keep_on_branch(&mut s, "branch_switch").is_err());
    s.mcp_branch = None;
    run(&mut s, "branch_switch", json!({})).unwrap();
    assert_eq!(description(&s), main);
    assert_eq!(read(&s, "agent").unwrap().project().unwrap().pages[0].description, "Agent");
}

#[test]
fn a_switch_that_fails_leaves_everything_as_it_was() {
    let (mut s, page) = folder("branch-stay");
    run(&mut s, "set_page", json!({ "page": page, "description": "Main" })).unwrap();
    for name in ["a", "b"] {
        run(&mut s, "branch_create", json!({ "name": name })).unwrap();
    }
    run(&mut s, "branch_switch", json!({ "name": "a" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    assert!(run(&mut s, "branch_switch", json!({ "name": "nothing" })).is_err());
    assert_eq!((current(&s).as_deref(), description(&s).as_str()), (Some("a"), "Branch"));
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    assert_eq!((current(&s).as_deref(), description(&s).as_str()), (Some("b"), "Main"));
    run(&mut s, "branch_switch", json!({})).unwrap();
    assert_eq!(description(&s), "Main");
    assert!(s.can_undo(), "the history of the project goes on");
    assert!(!s.unsaved());
}

#[test]
fn a_branch_writes_no_file_of_the_project() {
    let (mut s, page) = folder("branch-files");
    run(&mut s, "branch_create", json!({ "name": "a" })).unwrap();
    let manifest = s.path.clone().unwrap();
    let stored = || crate::session::read_project(&manifest).unwrap().0;
    let before = stored();
    run(&mut s, "branch_switch", json!({ "name": "a" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    assert!(s.undo().unwrap());
    assert!(s.redo().unwrap());
    s.write_back().unwrap();
    assert!(run(&mut s, "new_project_id", json!({})).is_err(), "the folder is not that of the branch");
    assert!(stored() == before);
    // A project opened instead leaves the branch as written.
    run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    assert_eq!((current(&s), description(&s)), (None, before.pages[0].description.clone()));
    assert_eq!(read(&s, "a").unwrap().project().unwrap().pages[0].description, "Branch");
}

#[test]
fn a_branch_another_program_changed_is_not_written_over_nor_left() {
    let (mut s, page) = folder("branch-foreign");
    run(&mut s, "branch_create", json!({ "name": "a" })).unwrap();
    let ops = s.folder().unwrap().join("branches/a/ops.jsonl");
    run(&mut s, "branch_switch", json!({ "name": "a" })).unwrap();
    std::fs::write(&ops, "\n").unwrap();
    let answer = run(&mut s, "set_page", json!({ "page": page, "description": "Mine" })).unwrap();
    assert!(answer["warning"].as_str().is_some_and(|w| w.contains("another program")), "{answer}");
    assert!(run(&mut s, "branch_switch", json!({})).is_err());
    assert_eq!((current(&s).as_deref(), description(&s).as_str()), (Some("a"), "Mine"), "the change is still here");
    assert_eq!(std::fs::read(&ops).unwrap(), b"\n");
}

/// New pages on two branches and in the project get ids of their own, also after the project is read again.
#[test]
fn what_branches_and_the_project_add_never_meets() {
    let (mut s, _) = folder("branch-ids");
    let manifest = s.path.clone().unwrap().display().to_string();
    for name in ["a", "b"] {
        run(&mut s, "branch_create", json!({ "name": name })).unwrap();
    }
    run(&mut s, "open_project", json!({ "path": manifest })).unwrap();
    for name in ["a", "b", ""] {
        run(&mut s, "branch_switch", json!({ "name": name })).unwrap();
        run(&mut s, "add_page", json!({ "name": format!("new{name}") })).unwrap();
    }
    for name in ["a", "b"] {
        run(&mut s, "branch_merge", json!({ "name": name })).unwrap();
    }
    let prj = s.project().unwrap();
    let ids: std::collections::BTreeSet<u64> = prj.pages.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), prj.pages.len());
    for name in ["new", "newa", "newb"] {
        assert!(prj.pages.iter().any(|p| p.name == name), "{name}");
    }
}

/// The folder of the project is meant on a branch too, not the folder the program runs in.
#[test]
fn setup_git_on_a_branch_goes_to_the_project_folder() {
    let (mut s, _) = folder("branch-setup-git");
    run(&mut s, "branch_create", json!({ "name": "b" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    s.origin = openecraft_core::engine::Origin::Mcp;
    // The folder is in no repository: the refusal names it.
    let e = run(&mut s, "setup_git", json!({})).unwrap_err();
    assert!(e.contains("plant"), "{e}");
}

#[test]
fn an_agent_kept_on_a_branch_writes_no_project_past_it() {
    let (mut s, _) = folder("branch-past");
    s.mcp_branch = Some("agent".into());
    for tool in ["run_script", "convert_project", "copy_project", "fmt", "setup_git"] {
        assert!(crate::mcp::keep_on_branch(&mut s, tool).is_err(), "{tool}");
    }
    // A project of another file stays as it is; a new file is free.
    let dir = s.folder().unwrap().parent().unwrap().to_path_buf();
    for (tool, file, mut args) in [("extract_subproject", "other.oec", json!({ "name": "Part", "pages": "2" })), ("archive_project", "other.oecz", json!({}))] {
        let path = dir.join(file);
        std::fs::write(&path, "other project").unwrap();
        args["path"] = path.to_str().unwrap().into();
        let e = run(&mut s, tool, args.clone()).unwrap_err();
        assert!(e.contains("OPENECRAFT_MCP_BRANCH"), "{tool}: {e}");
        assert_eq!(std::fs::read(&path).unwrap(), b"other project", "{tool}");
        args["path"] = dir.join(format!("new-{file}")).to_str().unwrap().into();
        run(&mut s, tool, args).unwrap();
    }
    let manifest = s.path.clone().unwrap().display().to_string();
    let before = s.project().unwrap().clone();
    let e = run(&mut s, "new_project", json!({ "path": manifest, "overwrite": true })).unwrap_err();
    assert!(e.contains("OPENECRAFT_MCP_BRANCH"), "{e}");
    assert!(crate::session::read_project(std::path::Path::new(&manifest)).unwrap().0 == before);
}

#[test]
fn who_may_not_edit_the_project_makes_and_removes_no_branch() {
    let (mut s, _) = folder("branch-rights");
    run(&mut s, "branch_create", json!({ "name": "a" })).unwrap();
    s.set_role(openecraft_core::collab::ProjectRole::Viewer);
    assert!(run(&mut s, "branch_create", json!({ "name": "b" })).is_err());
    assert!(run(&mut s, "branch_discard", json!({ "name": "a" })).is_err());
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["branches"], json!(["a"]));
}

/// A second merge would bring back what the project took back since the first: it needs to be asked for.
#[test]
fn a_branch_merged_before_is_merged_again_only_when_asked() {
    let (mut s, page) = folder("branch-again");
    let main = description(&s);
    run(&mut s, "branch_create", json!({ "name": "b" })).unwrap();
    // Without changes it brings nothing, so this is no merge to ask about later.
    run(&mut s, "branch_merge", json!({ "name": "b" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    run(&mut s, "branch_switch", json!({})).unwrap();
    let preview = |s: &mut Session| run(s, "branch_merge", json!({ "name": "b", "dry_run": true })).unwrap()["merged_before"].clone();
    assert_eq!(preview(&mut s), false);
    run(&mut s, "branch_merge", json!({ "name": "b" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": main })).unwrap();
    assert_eq!(preview(&mut s), true);
    let e = run(&mut s, "branch_merge", json!({ "name": "b" })).unwrap_err();
    assert!(e.contains("merged before"), "{e}");
    assert_eq!(description(&s), main, "the project keeps what it took back");
    run(&mut s, "branch_merge", json!({ "name": "b", "again": true })).unwrap();
    assert_eq!(description(&s), "Branch");
}

#[test]
fn a_branch_of_a_working_section_changes_nothing_else() {
    let (mut s, page) = folder("branch-section");
    let other = s.project().unwrap().pages[1].name.clone();
    run(&mut s, "define_working_section", json!({ "name": "front", "filter": format!("page.name = \"{page}\"") })).unwrap();
    assert!(run(&mut s, "branch_create", json!({ "name": "sub", "section": "back" })).is_err());
    run(&mut s, "branch_create", json!({ "name": "sub", "section": "front" })).unwrap();
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["held"], json!([{ "branch": "sub", "section": "front" }]));
    assert_eq!(run(&mut s, "list_working_sections", json!({})).unwrap()[0]["held_by"], "sub");
    let e = run(&mut s, "set_page", json!({ "page": page, "description": "Main" })).unwrap_err();
    assert!(e.contains("front (sub)"), "{e}");
    run(&mut s, "set_page", json!({ "page": other, "description": "Main" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "sub" })).unwrap();
    let e = run(&mut s, "set_page", json!({ "page": other, "description": "Branch" })).unwrap_err();
    assert!(e.contains("front"), "{e}");
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    run(&mut s, "branch_switch", json!({})).unwrap();
    crate::testing::one_step(&mut s, "branch_merge", json!({ "name": "sub" }), "branch_merge");
    let pages = &s.project().unwrap().pages;
    assert_eq!((pages[0].description.as_str(), pages[1].description.as_str()), ("Branch", "Main"));
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["held"], json!([]));
    // Given back without a merge, by the command and by discarding the branch.
    run(&mut s, "branch_create", json!({ "name": "next", "section": "front" })).unwrap();
    run(&mut s, "release_working_section", json!({ "name": "front" })).unwrap();
    assert!(run(&mut s, "release_working_section", json!({ "name": "front" })).is_err());
    run(&mut s, "branch_create", json!({ "name": "last", "section": "front" })).unwrap();
    run(&mut s, "branch_discard", json!({ "name": "last" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Main" })).unwrap();
}

/// What the project holds is asked of the project also while another branch is worked on.
#[test]
fn a_held_section_is_kept_from_the_other_branches() {
    let (mut s, page) = folder("branch-held");
    run(&mut s, "define_working_section", json!({ "name": "front", "filter": format!("page.name = \"{page}\"") })).unwrap();
    run(&mut s, "branch_create", json!({ "name": "sub", "section": "front" })).unwrap();
    run(&mut s, "branch_create", json!({ "name": "w" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "w" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Whole" })).unwrap();
    let e = run(&mut s, "release_working_section", json!({ "name": "front" })).unwrap_err();
    assert!(e.contains("switch back to the project"), "{e}");
    assert!(run(&mut s, "branch_discard", json!({ "name": "sub" })).is_err());
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["branches"], json!(["sub", "w"]));
    run(&mut s, "branch_switch", json!({})).unwrap();
    // The preview refuses what the merge refuses.
    for dry_run in [true, false] {
        let e = run(&mut s, "branch_merge", json!({ "name": "w", "dry_run": dry_run })).unwrap_err();
        assert!(e.contains("front (sub)"), "{e}");
    }
    run(&mut s, "release_working_section", json!({ "name": "front" })).unwrap();
    run(&mut s, "branch_merge", json!({ "name": "w" })).unwrap();
    assert_eq!(description(&s), "Whole");
}

#[test]
fn a_subproject_takes_what_the_project_changed_since() {
    let (mut s, page) = folder("branch-update");
    let other = s.project().unwrap().pages[1].name.clone();
    run(&mut s, "define_working_section", json!({ "name": "front", "filter": format!("page.name = \"{page}\"") })).unwrap();
    run(&mut s, "branch_create", json!({ "name": "sub", "section": "front" })).unwrap();
    assert!(run(&mut s, "branch_update", json!({})).is_err(), "no branch is named");
    assert_eq!(run(&mut s, "branch_update", json!({ "name": "sub" })).unwrap(), json!({ "branch": "sub", "updated": false }));
    run(&mut s, "set_page", json!({ "page": other, "description": "Main" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "sub" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    let other_page = |s: &Session| s.project().unwrap().pages[1].description.clone();
    let before = other_page(&s);
    assert_eq!(run(&mut s, "branch_update", json!({ "dry_run": true })).unwrap(), json!({ "branch": "sub", "conflicts": [], "updated": false, "new": true }));
    assert_eq!(other_page(&s), before, "a dry run changes nothing");
    crate::testing::one_step(&mut s, "branch_update", json!({}), "branch_update");
    assert_eq!((description(&s).as_str(), other_page(&s).as_str()), ("Branch", "Main"));
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!((description(&s), other_page(&s)), ("Branch".into(), before));
    let kept = read(&s, "sub").unwrap().changes().unwrap().len();
    assert_eq!(kept, 1);
    run(&mut s, "redo", json!({})).unwrap();
    assert_eq!(run(&mut s, "branch_changes", json!({})).unwrap()["changes"].as_array().unwrap().len(), kept);
    let e = run(&mut s, "set_page", json!({ "page": other, "description": "x" })).unwrap_err();
    assert!(e.contains("front"), "{e}");
    run(&mut s, "branch_switch", json!({})).unwrap();
    run(&mut s, "branch_merge", json!({ "name": "sub" })).unwrap();
    assert_eq!((description(&s).as_str(), other_page(&s).as_str()), ("Branch", "Main"));
}

/// By its name from the project, as one run of the command line does it, and with a side for a conflict.
#[test]
fn a_branch_is_updated_by_its_name_and_a_conflict_needs_a_side() {
    let (mut s, page) = folder("branch-update-name");
    run(&mut s, "branch_create", json!({ "name": "b" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    run(&mut s, "branch_switch", json!({})).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Main" })).unwrap();
    let preview = run(&mut s, "branch_update", json!({ "name": "b", "dry_run": true })).unwrap();
    let file = preview["conflicts"][0]["file"].as_str().unwrap().to_string();
    let e = run(&mut s, "branch_update", json!({ "name": "b" })).unwrap_err();
    assert!(e.contains("--take") && e.contains(&file), "{e}");
    assert_eq!((current(&s), description(&s).as_str()), (None, "Main"), "back on the project, which is as it was");
    let take = format!("{file}=theirs");
    assert_eq!(run(&mut s, "branch_update", json!({ "name": "b", "take": take })).unwrap()["updated"], true);
    assert_eq!((current(&s), description(&s).as_str()), (None, "Main"));
    run(&mut s, "branch_merge", json!({ "name": "b" })).unwrap();
    assert_eq!(description(&s), "Branch");
}

/// Another program changed the project while the tools worked on the branch: its folder tells what is new.
#[test]
fn an_update_reads_the_project_from_its_folder() {
    let (mut s, page) = folder("branch-update-folder");
    run(&mut s, "branch_create", json!({ "name": "b" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    let mut other = session();
    run(&mut other, "open_project", json!({ "path": s.branch_manifest().unwrap() })).unwrap();
    run(&mut other, "set_page", json!({ "page": page, "description": "Main" })).unwrap();
    assert_eq!(run(&mut s, "branch_update", json!({})).unwrap()["updated"], true);
    assert_eq!(description(&s), "Main");
}

/// The undo of a merge leaves the work on the branch, whatever was tried in between.
#[test]
fn an_update_after_a_merge_does_not_lose_the_work_of_the_branch() {
    let (mut s, page) = folder("branch-update-merged");
    run(&mut s, "branch_create", json!({ "name": "b" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    run(&mut s, "branch_switch", json!({})).unwrap();
    let before = description(&s);
    run(&mut s, "branch_merge", json!({ "name": "b" })).unwrap();
    let e = run(&mut s, "branch_update", json!({ "name": "b" })).unwrap_err();
    assert!(e.contains("merged before"), "{e}");
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(description(&s), before);
    let other = s.project().unwrap().pages[1].name.clone();
    run(&mut s, "set_page", json!({ "page": other, "description": "Main" })).unwrap();
    assert_eq!(run(&mut s, "branch_update", json!({ "name": "b" })).unwrap()["updated"], true);
    run(&mut s, "branch_merge", json!({ "name": "b", "again": true })).unwrap();
    assert_eq!((description(&s).as_str(), s.project().unwrap().pages[1].description.as_str()), ("Branch", "Main"));
}
