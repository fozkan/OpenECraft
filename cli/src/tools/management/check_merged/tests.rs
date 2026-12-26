use super::*;
use crate::testing::{run, session, temp_dir};
use openecraft_git::setup::{register_post_merge, Hook, HookState, Program};

fn register(dir: &Path, program: &str) -> Hook {
    register_post_merge(dir, &Program::named(program)).unwrap()
}

/// A repository whose hooks are its own, whatever the settings of the user say. None on a computer without git.
fn repository(name: &str) -> Option<PathBuf> {
    let dir = temp_dir(name);
    if let Err(e) = git(&dir, &["init", "-q"], None) {
        // CI always has git: there the test must run.
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return None;
    }
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false")] {
        git(&dir, &["config", key, value], None).unwrap();
    }
    hooks_path(&dir, &dir.join(".git/hooks").display().to_string());
    Some(dir)
}

fn hooks_path(dir: &Path, path: &str) {
    git(dir, &["config", "core.hooksPath", path], None).unwrap();
}

#[test]
fn a_hook_of_the_user_is_kept_and_told_how_to_run_the_check() {
    let Some(dir) = repository("hook-user") else { return };
    let file = dir.join(".git/hooks/post-merge");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    for theirs in ["#!/bin/sh\necho mine\n", ""] {
        std::fs::write(&file, theirs).unwrap();
        let out = run(&mut session(), "setup_git", json!({ "path": dir.display().to_string(), "program": "/opt/openecraft-cli" })).unwrap();
        assert_eq!((&out["hook"]["written"], &out["hook"]["call"]), (&json!(false), &json!("'/opt/openecraft-cli' check_merged")), "{out}");
        assert!(out["hook"]["note"].as_str().unwrap().contains("kept"), "{out}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
    }
}

#[test]
fn a_folder_of_hooks_outside_the_repository_is_not_written() {
    let Some(dir) = repository("hook-path") else { return };
    let inside = dir.join("plant");
    std::fs::create_dir_all(&inside).unwrap();
    let shared = temp_dir("hook-path-shared");
    // One of the work tree, which is committed, and one several repositories share.
    for (path, folder) in [("my-hooks".to_string(), dir.join("my-hooks")), (shared.display().to_string(), shared.clone())] {
        hooks_path(&dir, &path);
        let hook = register(&inside, "openecraft-cli");
        assert_eq!((hook.state, hook.call.as_str()), (HookState::Outside, "'openecraft-cli' check_merged"));
        assert_eq!(resolve(Path::new(&hook.file)), resolve(&folder.join("post-merge")));
        assert!(super::super::hook_json(hook)["note"].as_str().unwrap().contains("core.hooksPath"));
        assert!(!folder.join("post-merge").exists() && !dir.join(".git/hooks/post-merge").exists());
    }
}

#[test]
fn a_linked_worktree_registers_the_hook_of_its_repository() {
    let Some(dir) = repository("hook-worktree") else { return };
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "start"], None).unwrap();
    let linked = temp_dir("hook-worktree-linked").join("w");
    git(&dir, &["worktree", "add", "-q", &linked.display().to_string()], None).unwrap();
    assert_eq!(register(&linked, "openecraft-cli").state, HookState::Written);
    assert!(dir.join(".git/hooks/post-merge").is_file());
}

#[test]
fn a_long_list_is_cut_and_names_the_command_for_the_rest() {
    let found = |n: usize| json!({ "findings": (0..n).map(|i| json!({ "text": format!("place {i}.") })).collect::<Vec<_>>() });
    assert_eq!(listed("P.oecproj", &found(0), "a", "b"), None);
    let all = listed("P.oecproj", &found(LISTED), "a", "b").unwrap();
    assert!(all.lines().count() == LISTED + 1 && all.starts_with("Both sides") && all.ends_with("- place 19."), "{all}");
    let cut = listed("P.oecproj", &found(LISTED + 5), "a", "b").unwrap();
    assert!(cut.lines().count() == LISTED + 2 && cut.ends_with("openecraft-cli merge_check --ours a --theirs b") && cut.contains("\n5 "), "{cut}");
}

#[test]
fn only_what_was_given_automatically_on_the_incoming_side_is_given_again() {
    let found = |kind: &str, automatic: bool| json!({ "findings": [{ "kind": "value" }, { "kind": kind, "theirs": { "automatic": automatic } }] });
    assert!(gives_again(&found("tag", true)) && gives_again(&found("wire_number", true)));
    assert!(!gives_again(&found("tag", false)) && !gives_again(&found("page_number", true)) && !gives_again(&json!({})));
}

#[test]
fn a_folder_outside_git_is_refused_and_an_agent_names_one() {
    let dir = temp_dir("merged-alone");
    let e = run(&mut session(), "check_merged", json!({ "path": dir.display().to_string() })).unwrap_err();
    // The second: a computer without git.
    assert!(e.contains("git init") || e.contains("Cannot run git"), "{e}");
    let mut agent = session();
    agent.origin = openecraft_core::engine::Origin::Mcp;
    assert!(run(&mut agent, "check_merged", json!({})).is_err());
}
