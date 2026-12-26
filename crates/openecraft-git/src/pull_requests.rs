//! The pull request of the branch checked out, at GitHub: looked up with its checks and the page pictures of the workflow,
//! and made. `gh`, the command line program of GitHub, does it with its own sign-in, which nothing here reads. All texts go
//! to it through standard input. It runs beside the repository and not in it, so it reads no settings of the repository.
//! Without it there is the page of GitHub for a new pull request. Nothing is pushed here.

use crate::repo::{commit_of, git, git_status, offline, repository_git, without_window};
use crate::run::Scratch;
use crate::status::status;
use crate::sync::{cancelled_text, remotes};
use openecraft_i18n::{io_error, tr, tr_fmt};
use openecraft_parts::percent_encode;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const HOST: &str = "github.com";

/// What `gh` ends with when it has no sign-in (`gh help exit-codes`).
const NOT_SIGNED_IN: i32 = 4;

/// The command line program of GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct Gh {
    program: PathBuf,
    /// What comes before its own arguments.
    first: Vec<OsString>,
}

/// Why `gh` cannot tell or do something.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    NoGh,
    NotSignedIn,
    Failed(String),
}

impl Gh {
    /// The one a terminal finds.
    pub fn on_path() -> Gh {
        // A program of macOS that no terminal started does not know the folders of Homebrew.
        let brewed = ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"].into_iter().map(PathBuf::from).find(|gh| cfg!(target_os = "macos") && gh.is_file());
        Gh::run_by(&brewed.unwrap_or_else(|| "gh".into()), Vec::new())
    }

    pub(crate) fn run_by(program: &Path, first: Vec<OsString>) -> Gh {
        Gh { program: program.to_path_buf(), first }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut gh = Command::new(&self.program);
        without_window(&mut gh);
        // It asks nothing, and writes plain text and no log of its requests.
        for name in ["GH_REPO", "GH_HOST", "GH_DEBUG", "DEBUG", "GH_FORCE_TTY", "CLICOLOR_FORCE"] {
            gh.env_remove(name);
        }
        gh.env("GH_PROMPT_DISABLED", "1").env("GH_NO_UPDATE_NOTIFIER", "1").env("NO_COLOR", "1");
        gh.current_dir(std::env::temp_dir()).args(&self.first).args(args);
        gh
    }

    fn installed(&self) -> bool {
        self.command(&["--version"]).stdin(Stdio::null()).output().is_ok_and(|out| out.status.success())
    }

    /// Calls the interface of GitHub; none: it has nothing there.
    fn call(&self, method: &str, path: &str, body: Option<&Value>, cancelled: &dyn Fn() -> bool) -> Result<Option<Value>, Trouble> {
        let mut args = vec!["api", "--hostname", HOST, "--method", method, path];
        if body.is_some() {
            args.extend(["--input", "-"]);
        }
        let input = body.map(Value::to_string).unwrap_or_default();
        let ended = Scratch::in_temp().and_then(|scratch| scratch.start(self.command(&args), input.as_bytes(), cancelled, &|e| tr_fmt!("Cannot run gh: {}", io_error(e))));
        let Some(ended) = ended.map_err(Trouble::Failed)? else { return Err(Trouble::Failed(cancelled_text())) };
        if ended.ok {
            return serde_json::from_str(&ended.out).map(Some).map_err(|_| unreadable());
        }
        let said = ended.said();
        if ended.code == Some(NOT_SIGNED_IN) || said.contains("(HTTP 401)") {
            return Err(Trouble::NotSignedIn);
        }
        if said.contains("(HTTP 404)") {
            return Ok(None);
        }
        Err(Trouble::Failed(tr_fmt!("GitHub or gh refused: {}", said)))
    }

    /// [`Gh::call`] for something that has to be there.
    fn get(&self, path: &str, cancelled: &dyn Fn() -> bool) -> Result<Value, Trouble> {
        self.call("GET", path, None, cancelled)?.ok_or_else(|| Trouble::Failed(tr("GitHub does not know the repository, or your sign-in may not see it").into()))
    }
}

fn unreadable() -> Trouble {
    Trouble::Failed(tr("The answer of gh cannot be read. A newer version of gh can help").into())
}

/// A repository at GitHub.
#[derive(Clone, Debug)]
struct Repo {
    owner: String,
    name: String,
}

impl PartialEq for Repo {
    fn eq(&self, other: &Repo) -> bool {
        self.full().eq_ignore_ascii_case(&other.full())
    }
}

impl Repo {
    /// `owner/name`, each a name that is safe in an address.
    fn named(full: &str) -> Option<Repo> {
        let (owner, name) = full.split_once('/')?;
        let plain = |text: &str| !text.is_empty() && text != "." && text != ".." && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        (plain(owner) && plain(name)).then(|| Repo { owner: owner.into(), name: name.into() })
    }

    /// The repository the address of a remote leads to; none: not at GitHub.
    fn of_address(address: &str) -> Option<Repo> {
        let (server, path) = match address.split_once("://") {
            Some((_, rest)) => rest.split_once('/')?,
            None => address.split_once(':')?,
        };
        let host = server.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default().to_ascii_lowercase();
        let path = path.trim_matches('/');
        // The second answers ssh at the port of https.
        ["github.com", "ssh.github.com", "www.github.com"].contains(&host.as_str()).then(|| Repo::named(path.strip_suffix(".git").unwrap_or(path)))?
    }

    fn full(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    fn path(&self, rest: &str) -> String {
        format!("repos/{}{rest}", self.full())
    }
}

/// The name of a branch for an address, its slashes kept.
fn encoded(branch: &str) -> String {
    branch.split('/').map(percent_encode).collect::<Vec<_>>().join("/")
}

/// `address`, where it is a page of GitHub that can be opened.
fn web_address(address: &Value) -> Option<String> {
    let address = address.as_str()?;
    let page = address.strip_prefix("https://")?.strip_prefix(HOST)?.strip_prefix('/')?;
    (!page.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\')).then(|| address.to_string())
}

/// The text of `value` on one line.
fn line(value: &Value) -> String {
    value.as_str().unwrap_or_default().chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// What there is of a pull request for the branch checked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub branch: String,
    /// The commit checked out, and the first line of its message.
    pub head: String,
    pub subject: String,
    /// The page of GitHub for a new pull request of the branch, once that is pushed.
    pub page: String,
    /// The remote has the commit, as of the last fetch or push.
    pub sent: bool,
    pub found: Result<Found, Trouble>,
}

/// What GitHub knows of the branch.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    repo: Repo,
    /// The repository the pull request goes to: for a fork the one it was made of.
    into: Repo,
    /// The default branch there.
    pub base: String,
    pub there: There,
    /// The open pull request of the branch.
    pub pull: Option<Pull>,
}

/// The branch at GitHub, beside the commit checked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum There {
    /// It is not pushed yet.
    Missing,
    Same,
    /// It lacks commits that a push sends.
    Older,
    /// It has commits that this copy lacks: a push would be refused.
    Newer,
}

impl There {
    fn of(dir: &Path, pushed: Option<&str>, head: &str) -> There {
        let Some(pushed) = pushed else { return There::Missing };
        if pushed == head {
            return There::Same;
        }
        // A commit that was not fetched is not known here.
        if offline(|| commit_of(dir, pushed)).is_ok_and(|pushed| has(dir, head, &pushed)) {
            There::Older
        } else {
            There::Newer
        }
    }

    /// What to do before a pull request is made; none: nothing.
    pub fn first(self) -> Option<&'static str> {
        match self {
            There::Missing => Some(tr("The branch is not at GitHub yet: push it first")),
            There::Same => None,
            There::Older => Some(tr("The branch at GitHub is not at the commit checked out here: push it first")),
            There::Newer => Some(tr("The branch at GitHub has commits that this copy lacks: pull them first")),
        }
    }
}

/// Whether the history of `rev` has `commit`; no when one of them is not here. Nothing is fetched for it.
fn has(dir: &Path, rev: &str, commit: &str) -> bool {
    offline(|| git_status(dir, &["merge-base", "--is-ancestor", commit, rev])).is_ok_and(|(code, ..)| code == 0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub base: String,
    pub address: Option<String>,
    /// Its last commit.
    pub commit: String,
    pub checks: Result<Vec<Check>, String>,
    pub pictures: Result<Option<Pictures>, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    pub address: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Running,
    Passed,
    Failed,
    /// It had nothing to do.
    Skipped,
}

/// The comment of the workflow of the project (`setup::workflow`) with the pages that look different.
#[derive(Clone, Debug, PartialEq)]
pub struct Pictures {
    pub text: String,
    /// The page with the pictures.
    pub address: Option<String>,
    /// They are of the last commit of the pull request.
    pub current: bool,
}

impl Found {
    /// The repository the pull request goes to.
    pub fn goes_to(&self) -> String {
        self.into.full()
    }

    /// The repository of the branch, where that is a fork.
    pub fn fork(&self) -> Option<String> {
        (self.repo != self.into).then(|| self.repo.full())
    }

    /// Whether `branch` is itself the one to merge into.
    pub fn is_base(&self, branch: &str, base: &str) -> bool {
        self.repo == self.into && branch == base
    }
}

/// The repository at GitHub the branch checked out is pushed to, with its remote, that branch and its commit. An error: there can be no
/// pull request from here. `chosen`: the remote for a branch without an upstream branch.
fn here(dir: &Path, chosen: Option<&str>) -> Result<(Repo, String, String, String), String> {
    let status = status(dir)?;
    let branch = status.branch.ok_or_else(|| tr("Without a branch there is no pull request: create a branch first"))?;
    let head = status.commit.ok_or_else(|| tr("The branch has no commit yet: commit first, then push"))?;
    let (remote, _) = remotes(dir, Some(&branch))?.target(&branch, chosen)?;
    // The settings can name an address in place of a remote.
    let (known, said) = repository_git(dir, &["remote", "get-url", "--push", "--", &remote])?;
    let address = if known { said.lines().next().unwrap_or_default() } else { &remote };
    let repo = Repo::of_address(address).ok_or_else(|| tr("The branch is not pushed to GitHub: fetch, pull and push work here, a pull request is made on the pages of its server"))?;
    Ok((repo, remote, branch, head))
}

/// Looks up the pull request of the branch checked out in `dir`. Only reads. An error: there can be none from here.
pub fn look(dir: &Path, chosen: Option<&str>, gh: Option<&Gh>, cancelled: &dyn Fn() -> bool) -> Result<Look, String> {
    let (repo, remote, branch, head) = here(dir, chosen)?;
    let subject = git(dir, &["log", "-1", "--no-show-signature", "--format=%s", &head], None)?;
    let page = format!("https://{HOST}/{}/pull/new/{}", repo.full(), encoded(&branch));
    let sent = has(dir, &format!("refs/remotes/{remote}/{branch}"), &head);
    let found = match gh.filter(|gh| gh.installed()) {
        Some(gh) => found(gh, repo, dir, (&branch, &head), cancelled),
        None => Err(Trouble::NoGh),
    };
    Ok(Look { head, subject: String::from_utf8_lossy(&subject).trim().to_string(), page, sent, found, branch })
}

fn found(gh: &Gh, repo: Repo, dir: &Path, (branch, head): (&str, &str), cancelled: &dyn Fn() -> bool) -> Result<Found, Trouble> {
    let about = gh.get(&repo.path(""), cancelled)?;
    let named = |about: &Value| about["full_name"].as_str().and_then(Repo::named).ok_or_else(unreadable);
    // Under its name of now.
    let repo = named(&about)?;
    let target = if about["fork"] == true && about["parent"].is_object() { &about["parent"] } else { &about };
    let into = named(target)?;
    let base = target["default_branch"].as_str().ok_or_else(unreadable)?.to_string();
    let pulls = gh.get(&into.path(&format!("/pulls?state=open&head={}:{}", repo.owner, encoded(branch))), cancelled)?;
    // Only those of this branch, whatever the question was taken for.
    let of_branch = |pull: &&Value| pull["head"]["ref"] == branch && pull["head"]["repo"]["full_name"].as_str().and_then(Repo::named).as_ref() == Some(&repo);
    let pull = pulls.as_array().ok_or_else(unreadable)?.iter().find(of_branch).map(pull_of).transpose()?;
    let pull = pull.map(|pull| Pull { checks: failed_only(checks(gh, &into, &pull.commit, cancelled)), pictures: failed_only(pictures(gh, &into, &pull, cancelled)), ..pull });
    let pushed = gh.call("GET", &repo.path(&format!("/git/ref/heads/{}", encoded(branch))), None, cancelled)?;
    let pushed = pushed.map(|found| found["object"]["sha"].as_str().map(str::to_string).ok_or_else(unreadable)).transpose()?;
    Ok(Found { repo, into, base, there: There::of(dir, pushed.as_deref(), head), pull })
}

/// A part that cannot be read keeps the rest from nobody.
fn failed_only<T>(read: Result<T, Trouble>) -> Result<T, String> {
    read.map_err(|trouble| match trouble {
        Trouble::Failed(e) => e,
        Trouble::NoGh | Trouble::NotSignedIn => tr("gh is not signed in").into(),
    })
}

/// The pull request of an answer, without its checks and pictures.
fn pull_of(pull: &Value) -> Result<Pull, Trouble> {
    let (Some(number), Some(commit)) = (pull["number"].as_u64(), pull["head"]["sha"].as_str()) else { return Err(unreadable()) };
    Ok(Pull { number, title: line(&pull["title"]), base: line(&pull["base"]["ref"]), address: web_address(&pull["html_url"]), commit: commit.to_string(), checks: Ok(Vec::new()), pictures: Ok(None) })
}

/// The checks of `commit`: those of programs like GitHub Actions, then the states others set.
/// shortcut: the first 100 of each, read further pages when a repository has more
fn checks(gh: &Gh, repo: &Repo, commit: &str, cancelled: &dyn Fn() -> bool) -> Result<Vec<Check>, Trouble> {
    let commit = percent_encode(commit);
    let runs = gh.get(&repo.path(&format!("/commits/{commit}/check-runs?per_page=100")), cancelled)?;
    let states = gh.get(&repo.path(&format!("/commits/{commit}/status?per_page=100")), cancelled)?;
    let mut found = Vec::new();
    for run in runs["check_runs"].as_array().ok_or_else(unreadable)? {
        let state = match (run["status"].as_str(), run["conclusion"].as_str()) {
            (Some("completed"), Some("success")) => CheckState::Passed,
            (Some("completed"), Some("neutral" | "skipped")) => CheckState::Skipped,
            (Some("completed"), _) => CheckState::Failed,
            _ => CheckState::Running,
        };
        found.push(Check { name: line(&run["name"]), state, address: web_address(&run["html_url"]) });
    }
    for status in states["statuses"].as_array().ok_or_else(unreadable)? {
        let state = match status["state"].as_str() {
            Some("success") => CheckState::Passed,
            Some("pending") => CheckState::Running,
            _ => CheckState::Failed,
        };
        found.push(Check { name: line(&status["context"]), state, address: web_address(&status["target_url"]) });
    }
    Ok(found)
}

/// The comment the workflow writes again with each run, near the start of the pull request.
/// shortcut: looked for among the first 100 comments, read further pages when it is missed
fn pictures(gh: &Gh, repo: &Repo, pull: &Pull, cancelled: &dyn Fn() -> bool) -> Result<Option<Pictures>, Trouble> {
    const LINK: &str = "[Pictures of the pages](";
    let comments = gh.get(&repo.path(&format!("/issues/{}/comments?per_page=100", pull.number)), cancelled)?;
    let bodies = comments.as_array().ok_or_else(unreadable)?.iter().filter(|comment| comment["user"]["login"] == "github-actions[bot]").filter_map(|comment| comment["body"].as_str());
    let Some(body) = bodies.into_iter().find(|body| body.lines().next().is_some_and(|first| first.starts_with("<!--") && first.trim_end().ends_with(": changed pages -->"))) else { return Ok(None) };
    let (mut address, mut current, mut text) = (None, false, Vec::new());
    for row in body.lines().skip(1) {
        match row.strip_prefix(LINK).and_then(|rest| rest.split_once(')')) {
            Some((link, rest)) => (address, current) = (web_address(&link.into()), rest.contains(&pull.commit)),
            None => text.push(row.chars().filter(|c| !c.is_control() && !matches!(c, '*' | '`')).collect::<String>()),
        }
    }
    Ok(Some(Pictures { text: text.join("\n").trim().to_string(), address, current }))
}

/// The texts of a new pull request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub title: String,
    pub text: String,
    /// The branch to merge into.
    pub base: String,
}

/// Makes the pull request of the branch checked out, when it is still at the commit `head`; one that is there already is
/// given and none made. Gives what there is afterwards, and whether it was made now.
pub fn create(dir: &Path, chosen: Option<&str>, gh: &Gh, draft: &Draft, head: &str, cancelled: &dyn Fn() -> bool) -> Result<(Look, bool), String> {
    let (title, base) = (draft.title.trim(), draft.base.trim());
    if title.is_empty() || base.is_empty() {
        return Err(tr("A pull request needs a title and a branch to merge into").into());
    }
    let look = look(dir, chosen, Some(gh), cancelled)?;
    let Ok(found) = &look.found else { return Ok((look, false)) };
    if found.pull.is_some() {
        return Ok((look, false));
    }
    if found.is_base(&look.branch, base) {
        return Err(is_base(base));
    }
    if let Some(first) = found.there.first().or_else(|| (look.head != head).then(|| tr("The branch has another commit now: look at it again first"))) {
        return Err(first.into());
    }
    let mut body = json!({ "title": title, "body": draft.text, "head": format!("{}:{}", found.repo.owner, look.branch), "base": base });
    if found.repo != found.into && found.repo.owner.eq_ignore_ascii_case(&found.into.owner) {
        // One owner has both, and its name alone does not tell which one is meant.
        body["head_repo"] = found.repo.name.clone().into();
    }
    let made = gh.call("POST", &found.into.path("/pulls"), Some(&body), cancelled).and_then(|answer| answer.as_ref().map(pull_of).transpose());
    match made {
        Ok(Some(pull)) => {
            let found = Found { pull: Some(pull), ..found.clone() };
            Ok((Look { found: Ok(found), ..look }, true))
        }
        Ok(None) => Err(tr("GitHub does not know the repository, or your sign-in may not see it").into()),
        Err(_) if cancelled() => Err(tr("Cancelled. GitHub can have made the pull request already: ask it again").into()),
        // It can be there all the same, made just now by someone else or with an answer nobody can read.
        Err(trouble) => match crate::pull_requests::look(dir, chosen, Some(gh), &|| false) {
            Ok(again) if again.found.as_ref().is_ok_and(|found| found.pull.is_some()) => Ok((again, false)),
            Ok(again) if trouble == Trouble::NotSignedIn => Ok((Look { found: Err(trouble), ..again }, false)),
            _ => Err(failed_only::<()>(Err(trouble)).err().unwrap_or_default()),
        },
    }
}

/// Why the branch `base` has no pull request into itself.
pub fn is_base(base: &str) -> String {
    tr_fmt!("The branch checked out is {}, the one to merge into: create a branch for your changes first", base)
}

#[cfg(test)]
mod tests;
