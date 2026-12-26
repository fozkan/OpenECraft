use super::*;
use crate::stand_in::{Call, StandIn};
use crate::testing::Repo;

const REPO: &str = r#"{"full_name":"acme/plant","default_branch":"main","fork":false}"#;
const PULLS: &str = "GET repos/acme/plant/pulls?state=open&head=acme:feat/%23one";
const REF: &str = "GET repos/acme/plant/git/ref/heads/feat/%23one";
const POST: &str = "POST repos/acme/plant/pulls";

/// A repository on the branch `feat/#one` of a remote at GitHub that has it at the same commit, and no pull request yet.
fn repo(name: &str) -> Option<(Repo, StandIn, String)> {
    let repo = Repo::new(name)?;
    let gh = StandIn::new(repo.0.join(".git/stand in"));
    repo.write("notes.txt", "1");
    repo.git(&["checkout", "-q", "-b", "feat/#one"]);
    let head = repo.commit("Add the pump\n\nMore of it.");
    repo.git(&["remote", "add", "origin", "https://me:secret@github.com/acme/plant.git"]);
    gh.answer("GET repos/acme/plant", REPO);
    gh.answer(PULLS, "[]");
    gh.answer(REF, &pushed(&head));
    Some((repo, gh, head))
}

fn pushed(commit: &str) -> String {
    json!({ "object": { "sha": commit } }).to_string()
}

fn pull(number: u64, commit: &str, of: &str) -> Value {
    json!({ "number": number, "title": "Add\nthe pump", "html_url": format!("https://github.com/acme/plant/pull/{number}"), "base": { "ref": "main" }, "head": { "ref": "feat/#one", "sha": commit, "repo": { "full_name": of } } })
}

fn looked(repo: &Repo, gh: &Gh) -> Look {
    look(&repo.folder(), None, Some(gh), &|| false).unwrap()
}

fn draft(title: &str, base: &str) -> Draft {
    Draft { title: title.into(), text: "--body\n@file `ran`\n".into(), base: base.into() }
}

fn made(repo: &Repo, gh: &StandIn, draft: &Draft, head: &str) -> Result<(Look, bool), String> {
    create(&repo.folder(), None, &gh.gh(), draft, head, &|| false)
}

fn posts(gh: &StandIn) -> Vec<Call> {
    gh.calls().into_iter().filter(|call| call.args.contains(&"POST".to_string())).collect()
}

#[test]
fn the_address_of_a_remote_tells_the_repository() {
    for good in ["https://github.com/acme/plant.git", "https://token@github.com/acme/plant/", "ssh://git@github.com/acme/plant", "ssh://git@ssh.github.com:443/acme/plant.git", "git@github.com:acme/plant.git", "git@GitHub.com:/acme/plant"] {
        assert_eq!(super::Repo::of_address(good).map(|repo| repo.full()).as_deref(), Some("acme/plant"), "{good}");
    }
    for other in ["https://gitlab.com/acme/plant", "https://github.com.evil.example/acme/plant", "https://evil.example/github.com/acme", "git@evil:github.com/plant", "/srv/plant.git", r"C:\plant", "https://github.com/acme", "https://github.com/acme/plant/more", "https://github.com/acme/..", "https://github.com/acme/pl?ant"] {
        assert_eq!(super::Repo::of_address(other), None, "{other}");
    }
    for (address, opened) in [("https://github.com/a/b", true), ("http://github.com/a/b", false), ("https://github.com.evil.example/a", false), ("https://github.com@evil.example/a", false), ("https://evil.example/", false), ("javascript:alert(1)", false), ("https://github.com/a\nb", false)] {
        assert_eq!(web_address(&address.into()).is_some(), opened, "{address}");
    }
}

#[test]
fn a_pull_request_is_made_with_its_texts_through_standard_input() {
    let Some((repo, gh, head)) = repo("pull-new") else { return };
    let look = looked(&repo, &gh.gh());
    assert_eq!((look.branch.as_str(), look.head.as_str(), look.subject.as_str()), ("feat/#one", head.as_str(), "Add the pump"));
    assert_eq!(look.page, "https://github.com/acme/plant/pull/new/feat/%23one");
    let found = look.found.unwrap();
    assert_eq!((found.goes_to().as_str(), found.base.as_str(), found.fork(), found.there, &found.pull), ("acme/plant", "main", None, There::Same, &None));
    gh.answer(POST, &pull(7, &head, "acme/plant").to_string());
    let title = "--title @file 'Add' \"the pump\"";
    let (look, new) = made(&repo, &gh, &draft(title, "main"), &head).unwrap();
    let made = look.found.unwrap().pull.unwrap();
    assert!(new && made.number == 7 && made.title == "Add the pump" && made.address.as_deref() == Some("https://github.com/acme/plant/pull/7"), "{made:?}");
    let [post] = &posts(&gh)[..] else { panic!("one is made") };
    assert_eq!(post.args, ["api", "--hostname", "github.com", "--method", "POST", "repos/acme/plant/pulls", "--input", "-"]);
    assert_eq!(serde_json::from_str::<Value>(&post.input).unwrap(), json!({ "title": title, "body": "--body\n@file `ran`\n", "head": "acme:feat/#one", "base": "main" }));
    assert!(!format!("{:?}", gh.calls()).contains("secret"));
}

#[test]
fn a_branch_is_pushed_first_and_not_the_one_to_merge_into() {
    let Some((repo, gh, head)) = repo("pull-push") else { return };
    // Not at GitHub yet, or at another commit there.
    std::fs::remove_file(repo.0.join(".git/stand in").join("GET_repos_acme_plant_git_ref_heads_feat__23one")).unwrap();
    assert_eq!(looked(&repo, &gh.gh()).found.unwrap().there, There::Missing);
    assert!(made(&repo, &gh, &draft("One", "main"), &head).unwrap_err().contains("push it first"));
    repo.write("notes.txt", "2");
    let next = repo.commit("More");
    gh.answer(REF, &pushed(&head));
    assert_eq!(looked(&repo, &gh.gh()).found.unwrap().there, There::Older);
    assert!(made(&repo, &gh, &draft("One", "main"), &next).unwrap_err().contains("push it first"));
    repo.git(&["reset", "-q", "--hard", &head]);
    // Another commit since the user saw it.
    gh.answer(REF, &pushed(&head));
    assert!(made(&repo, &gh, &draft("One", "main"), &next).unwrap_err().contains("another commit now"));
    assert!(made(&repo, &gh, &draft(" ", "main"), &head).is_err() && made(&repo, &gh, &draft("One", ""), &head).is_err());
    // The default branch checked out.
    repo.git(&["checkout", "-q", "-b", "main"]);
    gh.answer("GET repos/acme/plant/pulls?state=open&head=acme:main", "[]");
    gh.answer("GET repos/acme/plant/git/ref/heads/main", &pushed(&head));
    assert_eq!(made(&repo, &gh, &draft("One", "main"), &head).unwrap_err(), is_base("main"));
    assert!(posts(&gh).is_empty());
    repo.git(&["checkout", "-q", "--detach"]);
    assert!(look(&repo.folder(), None, Some(&gh.gh()), &|| false).unwrap_err().contains("Without a branch"));
}

#[test]
fn a_branch_that_lacks_commits_of_github_is_pulled_and_not_pushed() {
    let Some((repo, gh, head)) = repo("pull-behind") else { return };
    repo.write("notes.txt", "2");
    let theirs = repo.commit("Theirs");
    repo.git(&["reset", "-q", "--hard", &head]);
    // Fetched, not fetched, and no commit at all.
    for commit in [theirs.as_str(), "1111111111111111111111111111111111111111", "--all"] {
        gh.answer(REF, &pushed(commit));
        assert_eq!(looked(&repo, &gh.gh()).found.unwrap().there, There::Newer, "{commit}");
        assert!(made(&repo, &gh, &draft("One", "main"), &head).unwrap_err().contains("pull them first"));
    }
    // Both sides have commits.
    gh.answer(REF, &pushed(&theirs));
    repo.write("notes.txt", "3");
    repo.commit("Mine");
    assert_eq!(looked(&repo, &gh.gh()).found.unwrap().there, There::Newer);
    assert!(posts(&gh).is_empty());
}

#[test]
fn what_was_sent_is_told_without_an_upstream_branch() {
    let Some((repo, _, head)) = repo("pull-sent") else { return };
    let sent = || look(&repo.folder(), None, None, &|| false).unwrap().sent;
    assert!(!sent());
    // As a push to `remote.pushDefault` leaves it, and then with another commit there and here.
    repo.git(&["update-ref", "refs/remotes/origin/feat/#one", "HEAD"]);
    assert!(sent());
    repo.write("notes.txt", "2");
    let next = repo.commit("More");
    assert!(!sent());
    repo.git(&["update-ref", "refs/remotes/origin/feat/#one", &next]);
    repo.git(&["reset", "-q", "--hard", &head]);
    assert!(sent());
}

#[test]
fn one_that_is_there_is_shown_with_its_checks_and_pictures() {
    let Some((repo, gh, head)) = repo("pull-there") else { return };
    // The first is of a branch of the same name elsewhere.
    gh.answer(PULLS, &json!([pull(3, &head, "other/plant"), pull(5, &head, "Acme/Plant")]).to_string());
    let run = |name: &str, status: &str, conclusion: Value| json!({ "name": name, "status": status, "conclusion": conclusion, "html_url": "https://github.com/acme/plant/runs/1" });
    let runs = json!({ "check_runs": [run("check", "completed", "success".into()), run("comment", "in_progress", Value::Null), run("old", "completed", "skipped".into()), run("lint", "completed", "timed_out".into())] });
    gh.answer(&format!("GET repos/acme/plant/commits/{head}/check-runs?per_page=100"), &runs.to_string());
    gh.answer(&format!("GET repos/acme/plant/commits/{head}/status?per_page=100"), &json!({ "statuses": [{ "context": "ci/other", "state": "pending", "target_url": "https://evil.example/" }] }).to_string());
    let comment = |login: &str, link: &str| json!({ "user": { "login": login }, "body": format!("<!-- OpenECraft: changed pages -->\r\n**Pages that look different: 1**\r\n\r\n- `=A1/2`\r\n\r\n[Pictures of the pages]({link}) at commit {head}\r\n") });
    let link = "https://github.com/acme/plant/actions/runs/1/artifacts/2";
    gh.answer("GET repos/acme/plant/issues/5/comments?per_page=100", &json!([comment("someone", "https://evil.example/"), comment("github-actions[bot]", link)]).to_string());
    let shown = looked(&repo, &gh.gh()).found.unwrap().pull.unwrap();
    let checks: Vec<_> = shown.checks.as_ref().unwrap().iter().map(|check| (check.name.as_str(), check.state, check.address.is_some())).collect();
    assert_eq!(checks, [("check", CheckState::Passed, true), ("comment", CheckState::Running, true), ("old", CheckState::Skipped, true), ("lint", CheckState::Failed, true), ("ci/other", CheckState::Running, false)]);
    assert_eq!(shown.pictures, Ok(Some(Pictures { text: "Pages that look different: 1\n\n- =A1/2".into(), address: Some(link.into()), current: true })));
    let (look, new) = made(&repo, &gh, &draft("Two", "main"), &head).unwrap();
    assert!(!new && look.found.unwrap().pull.unwrap().number == 5 && posts(&gh).is_empty());
    // What the sign-in may not read keeps the rest from nobody.
    gh.fail("GET repos/acme/plant/issues/5/comments?per_page=100", 1, "gh: Resource not accessible (HTTP 403)");
    let shown = looked(&repo, &gh.gh()).found.unwrap().pull.unwrap();
    assert!(shown.checks.is_ok() && shown.pictures.unwrap_err().contains("not accessible"));
}

#[test]
fn a_fork_goes_to_the_repository_it_was_made_of() {
    let Some((repo, gh, head)) = repo("pull-fork") else { return };
    gh.answer("GET repos/acme/plant", r#"{"full_name":"acme/plant","default_branch":"main","fork":true,"parent":{"full_name":"origin/plant","default_branch":"trunk"}}"#);
    gh.answer("GET repos/origin/plant/pulls?state=open&head=acme:feat/%23one", "[]");
    gh.answer("POST repos/origin/plant/pulls", &pull(9, &head, "acme/plant").to_string());
    let found = looked(&repo, &gh.gh()).found.unwrap();
    assert_eq!((found.goes_to().as_str(), found.fork().as_deref(), found.base.as_str(), found.is_base("trunk", "trunk")), ("origin/plant", Some("acme/plant"), "trunk", false));
    assert!(made(&repo, &gh, &draft("One", "trunk"), &head).unwrap().1);
    let input: Value = serde_json::from_str(&posts(&gh)[0].input).unwrap();
    assert!(input["head"] == "acme:feat/#one" && input.get("head_repo").is_none(), "{input}");
}

#[test]
fn without_github_or_gh_the_rest_stays() {
    let Some((repo, gh, _)) = repo("pull-without") else { return };
    for gh in [None, Some(&StandIn::missing())] {
        let look = look(&repo.folder(), None, gh, &|| false).unwrap();
        assert_eq!((look.found, look.page.as_str()), (Err(Trouble::NoGh), "https://github.com/acme/plant/pull/new/feat/%23one"));
    }
    gh.fail("GET repos/acme/plant", 4, "To get started with GitHub CLI, please run:  gh auth login");
    assert_eq!(looked(&repo, &gh.gh()).found, Err(Trouble::NotSignedIn));
    gh.fail("GET repos/acme/plant", 1, "gh: Bad credentials (HTTP 401)");
    assert_eq!(looked(&repo, &gh.gh()).found, Err(Trouble::NotSignedIn));
    let before = gh.calls().len();
    repo.git(&["remote", "set-url", "origin", "https://me:secret@gitlab.com/acme/plant.git"]);
    let said = look(&repo.folder(), None, Some(&gh.gh()), &|| false).unwrap_err();
    assert!(said.contains("not pushed to GitHub") && !said.contains("secret") && gh.calls().len() == before, "{said}");
}

#[test]
fn an_answer_that_cannot_be_read_is_no_success() {
    let Some((repo, gh, head)) = repo("pull-unreadable") else { return };
    for text in ["", "not json", "[]", r#"{"full_name":"../x","default_branch":"main"}"#] {
        gh.answer("GET repos/acme/plant", text);
        assert!(matches!(looked(&repo, &gh.gh()).found, Err(Trouble::Failed(e)) if e.contains("cannot be read")), "{text}");
    }
    gh.answer("GET repos/acme/plant", REPO);
    gh.answer(POST, "<html>");
    assert!(made(&repo, &gh, &draft("One", "main"), &head).unwrap_err().contains("cannot be read"));
    // Refused, with its reason.
    gh.fail(POST, 1, "gh: Validation Failed (HTTP 422)\nbase is invalid");
    assert!(made(&repo, &gh, &draft("One", "none"), &head).unwrap_err().contains("base is invalid"));
    // It was made all the same, by this or by someone else.
    gh.answer_after(PULLS, &json!([pull(8, &head, "acme/plant")]).to_string());
    let (look, new) = made(&repo, &gh, &draft("One", "main"), &head).unwrap();
    assert!(!new && look.found.unwrap().pull.unwrap().number == 8);
    assert!(look_cancelled(&repo, &gh));
}

fn look_cancelled(repo: &Repo, gh: &StandIn) -> bool {
    look(&repo.folder(), None, Some(&gh.gh()), &|| true).unwrap().found == Err(Trouble::Failed(cancelled_text()))
}
