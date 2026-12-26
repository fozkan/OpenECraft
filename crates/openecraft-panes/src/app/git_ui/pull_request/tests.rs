use super::super::tests::Pane;
use super::*;
use openecraft_git::stand_in::StandIn;
use openecraft_git::{commit_of, git};

const REF: &str = "GET repos/acme/plant/git/ref/heads/feat";
const PULLS: &str = "GET repos/acme/plant/pulls?state=open&head=acme:feat";

/// A pane on the branch `feat` of a repository whose remote is one at GitHub: ssh leads to a folder beside it.
fn pane(tag: &str) -> Option<(Pane, StandIn, String)> {
    let mut p = Pane::new(tag);
    if !p.commit() {
        return None;
    }
    let gh = StandIn::new(p.folder().with_file_name("gh"));
    let bare = p.folder().with_file_name("bare.git");
    p.git(&["init", "-q", "--bare", &bare.display().to_string()]);
    let ssh = p.folder().with_file_name("ssh.sh");
    std::fs::write(&ssh, format!("#!/bin/sh\ncase \"$*\" in *upload-pack*) what=upload-pack ;; *) what=receive-pack ;; esac\ngit $what '{}'\n", bare.display().to_string().replace('\\', "/"))).unwrap();
    p.git(&["config", "core.sshCommand", &format!("sh '{}'", ssh.display().to_string().replace('\\', "/"))]);
    p.git(&["remote", "add", "origin", "git@github.com:acme/plant.git"]);
    p.git(&["switch", "-q", "-c", "feat"]);
    openecraft_git::foreign::foreign(&p.folder(), None).unwrap().allow(&mut p.st.answers);
    gh.answer("GET repos/acme/plant", r#"{"full_name":"acme/plant","default_branch":"main","fork":false}"#);
    gh.answer(PULLS, "[]");
    p.st.gh = Some(gh.gh());
    let head = commit_of(&p.folder(), "HEAD").unwrap();
    p.draw();
    Some((p, gh, head))
}

/// Opens the part, which takes some frames.
fn open(p: &mut Pane) {
    p.st.show_pull_request();
    (0..60).for_each(|_| _ = p.draw());
}

fn pull(head: &str) -> String {
    format!(r#"{{"number":7,"title":"first","html_url":"https://github.com/acme/plant/pull/7","base":{{"ref":"main"}},"head":{{"ref":"feat","sha":"{head}","repo":{{"full_name":"acme/plant"}}}}}}"#)
}

#[test]
fn a_branch_is_pushed_by_the_click_and_the_pull_request_made() {
    let Some((mut p, gh, head)) = pane("pull") else { return };
    assert!(gh.calls().is_empty(), "nothing is asked before the part is open");
    open(&mut p);
    let bare = p.folder().with_file_name("bare.git");
    assert!(p.shows("The branch is not at GitHub yet: push it first") && !p.shows("Make the pull request"));
    assert!(commit_of(&bare, "refs/heads/feat").is_err());
    let asked = gh.calls().len();
    assert!(p.shows("Push the branch") && gh.calls().len() == asked, "one answer is enough");
    gh.answer(REF, &format!(r#"{{"object":{{"sha":"{head}"}}}}"#));
    p.click("Push the branch");
    assert_eq!(commit_of(&bare, "refs/heads/feat").as_deref(), Ok(head.as_str()), "{:?}", p.shows("Pushed to origin"));
    // Asked again by itself, as the branch has an upstream branch now.
    assert!(p.shows("Make the pull request") && p.st.pull.draft == Draft { title: "first".into(), text: String::new(), base: "main".into() });
    p.st.pull.draft.text = "The text".into();
    gh.answer("POST repos/acme/plant/pulls", &pull(&head));
    p.click("Make the pull request");
    assert!(p.shows("Made the pull request #7") && p.shows("#7 first") && p.shows("Open at GitHub") && !p.shows("Make the pull request"));
    let posts: Vec<_> = gh.calls().into_iter().filter(|call| call.args.contains(&"POST".to_string())).collect();
    assert!(posts.len() == 1 && posts[0].input.contains("The text"), "{posts:?}");
    // Looked up again it has its checks.
    gh.answer(PULLS, &format!("[{}]", pull(&head)));
    gh.answer(&format!("GET repos/acme/plant/commits/{head}/check-runs?per_page=100"), r#"{"check_runs":[{"name":"check","status":"completed","conclusion":"failure","html_url":"https://github.com/acme/plant/runs/1"}]}"#);
    gh.answer(&format!("GET repos/acme/plant/commits/{head}/status?per_page=100"), r#"{"statuses":[]}"#);
    gh.answer("GET repos/acme/plant/issues/7/comments?per_page=100", "[]");
    p.click("Ask GitHub again");
    assert!(p.shows("failed") && p.shows("check") && p.shows("No page pictures yet: the GitHub workflow of the project makes them, which Set up git writes"));
}

/// A fork whose branch the settings push elsewhere than they pull it from: a push leaves no upstream branch.
fn pushed_elsewhere(p: &mut Pane) {
    p.git(&["remote", "add", "upstream", "git@github.com:origin/plant.git"]);
    p.git(&["config", "remote.pushDefault", "origin"]);
    p.click("Refresh");
    open(p);
}

#[test]
fn a_push_without_an_upstream_branch_is_seen() {
    let Some((mut p, gh, head)) = pane("pull-elsewhere") else { return };
    pushed_elsewhere(&mut p);
    assert!(p.shows("The branch is not at GitHub yet: push it first"));
    gh.answer(REF, &format!(r#"{{"object":{{"sha":"{head}"}}}}"#));
    p.click("Push the branch");
    assert!(p.shows("Make the pull request") && !p.shows("Push the branch"));
    let Some(crate::app::git_ui::State::Found(found)) = &p.st.state else { panic!("a state") };
    assert_eq!(found.status.upstream, None);
    // Newer there: this pane cannot pull it.
    gh.answer(REF, r#"{"object":{"sha":"1111111111111111111111111111111111111111"}}"#);
    p.click("Ask GitHub again");
    assert!(p.shows("The settings of git pull this branch from another place than they push it to: get the commits with git in a terminal") && !p.shows("Push the branch"));
}

#[test]
fn a_push_without_an_upstream_branch_leads_to_the_page_without_gh() {
    let Some((mut p, ..)) = pane("pull-elsewhere-without") else { return };
    p.st.gh = Some(StandIn::missing());
    pushed_elsewhere(&mut p);
    p.click("Push the branch");
    assert!(p.shows("Open the page of GitHub for the pull request") && !p.shows("Push the branch"));
}

#[test]
fn a_branch_behind_its_pull_request_is_pulled() {
    let Some((mut p, gh, head)) = pane("pull-behind") else { return };
    p.git(&["push", "-q", "--set-upstream", "origin", "feat"]);
    let (bare, colleague) = (p.folder().with_file_name("bare.git"), p.folder().with_file_name("colleague"));
    p.git(&["clone", "-q", "--branch", "feat", "--", &bare.display().to_string(), &colleague.display().to_string()]);
    git(&colleague, &["-c", "user.name=Colleague", "-c", "user.email=colleague@example.com", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "theirs"], None).unwrap();
    git(&colleague, &["push", "-q", "origin", "feat"], None).unwrap();
    let theirs = commit_of(&colleague, "HEAD").unwrap();
    gh.answer(REF, &format!(r#"{{"object":{{"sha":"{theirs}"}}}}"#));
    p.click("Refresh");
    open(&mut p);
    let newer = "The branch at GitHub has commits that this copy lacks: pull them first";
    // Without a pull request and with one.
    assert!(p.shows(newer) && !p.shows("Push the branch") && !p.shows("Make the pull request"));
    gh.answer(PULLS, &format!("[{}]", pull(&theirs)));
    p.click("Ask GitHub again");
    assert!(p.shows("#7 first") && p.shows(newer) && !p.shows("Push the branch") && !p.shows("The commit checked out here is not in the pull request yet"));
    assert_eq!(commit_of(&p.folder(), "HEAD").as_deref(), Ok(head.as_str()));
    p.st.pull_act(Act::Pull, &mut p.s);
    (0..20).for_each(|_| _ = p.draw());
    assert_eq!(commit_of(&p.folder(), "HEAD").as_deref(), Ok(theirs.as_str()));
    assert!(p.shows("#7 first") && !p.shows(newer));
}

#[test]
fn a_branch_that_follows_none_gets_the_pull_through_the_push() {
    let Some((mut p, gh, _)) = pane("pull-unfollowed") else { return };
    gh.answer(REF, r#"{"object":{"sha":"1111111111111111111111111111111111111111"}}"#);
    open(&mut p);
    assert!(p.shows("This branch does not follow the one at GitHub yet. Push it: nothing is sent then, and the pull is offered") && p.shows("Push the branch"));
}

#[test]
fn the_default_branch_offers_a_branch_of_its_own() {
    let Some((mut p, gh, head)) = pane("pull-base") else { return };
    p.git(&["switch", "-q", "-c", "main"]);
    gh.answer("GET repos/acme/plant/pulls?state=open&head=acme:main", "[]");
    gh.answer("GET repos/acme/plant/git/ref/heads/main", &format!(r#"{{"object":{{"sha":"{head}"}}}}"#));
    p.click("Refresh");
    open(&mut p);
    assert!(p.shows(&is_base("main")) && !p.shows("Push the branch") && !p.shows("Make the pull request"));
    p.click("Show the branches");
    (0..60).for_each(|_| _ = p.draw());
    assert!(p.shows("Create branch"));
}

#[test]
fn without_gh_or_github_the_pane_says_what_to_do() {
    let Some((mut p, gh, _)) = pane("pull-without") else { return };
    p.st.gh = Some(StandIn::missing());
    open(&mut p);
    let page = "Open the page of GitHub for the pull request";
    assert!(p.shows("Download gh") && p.shows("Push the branch") && p.shows(page));
    p.click("Push the branch");
    assert!(p.shows(page) && !p.shows("Push the branch"));
    p.st.gh = Some(gh.gh());
    gh.fail("GET repos/acme/plant", 4, "please run:  gh auth login");
    p.click("Ask GitHub again");
    assert!(p.shows("gh auth login --hostname github.com") && p.shows(page));
    let asked = gh.calls().len();
    git(&p.folder(), &["remote", "set-url", "origin", "https://example.com/plant.git"], None).unwrap();
    p.click("Ask GitHub again");
    assert!(p.shows("The branch is not pushed to GitHub: fetch, pull and push work here, a pull request is made on the pages of its server"));
    assert!(p.shows("Fetch") && p.shows("Push") && gh.calls().len() == asked);
}
