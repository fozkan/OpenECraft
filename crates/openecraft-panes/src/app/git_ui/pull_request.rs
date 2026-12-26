//! The pull request of the Git pane: the one of the branch checked out with its checks and page pictures, or a new one.
//! `openecraft_git::pull_requests` asks GitHub for it through `gh`, in jobs beside the window, once this part is open. The
//! branch is pushed by the button only.

use super::commit::said;
use super::{place, sync, Found, GitUi, Session};
use egui::RichText;
use openecraft_git::pull_requests::{create, is_base, look, CheckState, Draft, Look, Pictures, Pull, There, Trouble};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Handle, Outcome};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub use openecraft_git::pull_requests::Gh;

/// What the answer of GitHub depends on here: the branch, its commit, its upstream branch with the counts, and the remote chosen.
type Key = (Option<String>, Option<String>, Option<String>, Option<(u64, u64)>, Option<String>);

#[derive(Default)]
pub(super) struct PullUi {
    /// The part opens with the next frame.
    pub(super) show: bool,
    running: Option<Running>,
    /// What was asked for last; none: ask again.
    asked: Option<Key>,
    look: Option<Result<Look, String>>,
    /// The texts of a new one, and the branch they are for.
    draft: Draft,
    of: String,
    result: Option<Result<String, String>>,
}

struct Running {
    job: Handle<Result<(Look, bool), String>>,
    creates: bool,
    stop: Arc<AtomicBool>,
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Look,
    Create,
    Push,
    Pull,
    /// Show the branches, to create one.
    Branch,
    Cancel,
}

fn key(found: &Found, chosen: Option<&str>) -> Key {
    let status = &found.status;
    (status.branch.clone(), status.commit.clone(), status.upstream.clone(), status.ahead_behind, chosen.map(str::to_string))
}

impl PullUi {
    pub(super) fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Something was sent or fetched: the branch at GitHub can be another one, which not every setting shows in the key.
    pub(super) fn ask_again(&mut self) {
        self.asked = None;
    }

    /// Takes a new state of the branch.
    fn take(&mut self, look: Look) {
        if self.of != look.branch {
            self.draft = Draft { title: look.subject.clone(), ..Default::default() };
            self.of = look.branch.clone();
        }
        if let (true, Ok(found)) = (self.draft.base.is_empty(), &look.found) {
            self.draft.base = found.base.clone();
        }
        self.look = Some(Ok(look));
    }
}

impl GitUi {
    /// Shows the pull request.
    pub fn show_pull_request(&mut self) {
        self.pull.show = true;
    }

    /// Does what the user asked for in the part of the pull request.
    pub(super) fn pull_act(&mut self, act: Act, session: &mut Session) {
        match act {
            Act::Push => return self.sync_act(sync::Act::Push, session),
            Act::Pull => return self.sync_act(sync::Act::Pull, session),
            Act::Branch => return self.show_branches(),
            Act::Cancel => {
                if let Some(running) = &self.pull.running {
                    running.stop.store(true, Ordering::Release);
                }
                return;
            }
            Act::Look | Act::Create => {}
        }
        let (Some(file), Some(super::State::Found(found))) = (&self.of, &self.state) else { return };
        let ((dir, _), chosen, gh) = (place(file), self.sync.chosen().map(str::to_string), self.gh.clone());
        let head = match &self.pull.look {
            Some(Ok(look)) if act == Act::Create => look.head.clone(),
            _ => String::new(),
        };
        self.pull.asked = Some(key(found, chosen.as_deref()));
        self.pull.result = None;
        let (draft, stop) = (self.pull.draft.clone(), Arc::new(AtomicBool::new(false)));
        let stopped = stop.clone();
        let job = self.runner().start(label(act == Act::Create), move |_: &openecraft_jobs::Ctx| {
            let cancelled = || stopped.load(Ordering::Acquire);
            match &gh {
                Some(gh) if act == Act::Create => create(&dir, chosen.as_deref(), gh, &draft, &head, &cancelled),
                gh => look(&dir, chosen.as_deref(), gh.as_ref(), &cancelled).map(|look| (look, false)),
            }
        });
        self.pull.running = Some(Running { job, creates: act == Act::Create, stop });
    }

    /// Takes what became of a job.
    pub(super) fn follow_pull(&mut self, ui: &egui::Ui) {
        let Some(outcome) = self.pull.running.as_ref().and_then(|running| running.job.take()) else { return };
        let creates = self.pull.running.take().is_some_and(|running| running.creates);
        ui.ctx().request_repaint();
        match outcome {
            Outcome::Done(Ok((look, made))) => {
                if creates {
                    self.pull.result = look.found.as_ref().ok().and_then(|found| found.pull.as_ref()).map(|pull| {
                        Ok(if made { tr_fmt!("Made the pull request #{}", pull.number) } else { tr_fmt!("The branch has the pull request #{} already, and no other one was made", pull.number) })
                    });
                }
                self.pull.take(look);
            }
            // The texts and what is known stay for the next try.
            Outcome::Done(Err(e)) | Outcome::Failed(e) if creates => self.pull.result = Some(Err(e)),
            Outcome::Done(Err(e)) | Outcome::Failed(e) => self.pull.look = Some(Err(e)),
            Outcome::Cancelled => {}
        }
    }
}

fn label(creates: bool) -> &'static str {
    if creates {
        tr("Making the pull request")
    } else {
        tr("Asking GitHub for the pull request")
    }
}

/// The part of the pane; `chosen`: the remote for a branch without an upstream branch; `read`: `found` is of now; `idle`:
/// nothing else of the pane runs git.
pub(super) fn part(found: &Found, st: &mut PullUi, chosen: Option<&str>, read: bool, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let show = std::mem::take(&mut st.show).then_some(true);
    egui::CollapsingHeader::new(tr("Pull request at GitHub")).id_salt("git_pull_request").open(show).show(ui, |ui| ui.push_id("git_pull", |ui| body(found, st, chosen, read, idle, ui)).inner).body_returned.flatten()
}

fn body(found: &Found, st: &mut PullUi, chosen: Option<&str>, read: bool, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    if let Some(running) = &st.running {
        ui.label(label(running.creates));
        return ui.button(tr("Cancel")).clicked().then_some(Act::Cancel);
    }
    if st.asked.as_ref() != Some(&key(found, chosen)) {
        // One question is enough when the state is being read again.
        return read.then_some(Act::Look);
    }
    match &st.result {
        Some(Ok(text)) => _ = ui.colored_label(crate::style::ok(), text),
        Some(Err(e)) => ui.push_id("result", |ui| said(e, ui)).inner,
        None => {}
    }
    let act = match &st.look {
        None => None,
        Some(Err(e)) => {
            ui.label(e);
            None
        }
        Some(Ok(look)) => match &look.found {
            Err(trouble) => without(look, trouble, idle, ui),
            Ok(at) => match &at.pull {
                Some(pull) => there(found, look, at.there, pull, chosen, idle, ui),
                None => new(found, look, at, &mut st.draft, chosen, idle, ui),
            },
        },
    };
    let again = ui.button(tr("Ask GitHub again")).clicked().then_some(Act::Look);
    act.or(again)
}

fn push(idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let button = ui.add_enabled(idle, egui::Button::new(tr("Push the branch")));
    button.on_hover_text(tr("Sends the commits of this branch to the remote. Commits of others there are never replaced")).clicked().then_some(Act::Push)
}

/// The button that brings the branch here and the one at GitHub together.
fn meet(found: &Found, look: &Look, there: There, chosen: Option<&str>, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    if there != There::Newer {
        return push(idle, ui);
    }
    match found.remotes.target(&look.branch, chosen) {
        Ok((_, true)) => {
            ui.label(tr("This branch does not follow the one at GitHub yet. Push it: nothing is sent then, and the pull is offered"));
            push(idle, ui)
        }
        Ok((remote, false)) if found.remotes.upstream.as_ref() == Some(&(remote.clone(), format!("refs/heads/{}", look.branch))) => ui.add_enabled(idle, egui::Button::new(tr("Pull"))).clicked().then_some(Act::Pull),
        _ => {
            ui.label(tr("The settings of git pull this branch from another place than they push it to: get the commits with git in a terminal"));
            None
        }
    }
}

/// Without `gh` the page of GitHub makes the pull request.
fn without(look: &Look, trouble: &Trouble, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    match trouble {
        Trouble::NoGh => {
            ui.label(tr("GitHub's command line program gh is not installed on this computer. With it the pull request is made here, with its checks and page pictures"));
            ui.hyperlink_to(tr("Download gh"), "https://cli.github.com/");
        }
        Trouble::NotSignedIn => {
            ui.label(tr("gh is not signed in to GitHub. Sign in once in a terminal, then ask again:"));
            ui.monospace("gh auth login --hostname github.com");
        }
        Trouble::Failed(e) => said(e, ui),
    }
    let mut act = None;
    if !look.sent {
        ui.label(tr("Push the branch, then make the pull request on the page of GitHub"));
        act = push(idle, ui);
    }
    // Always: git does not note every push (a remote that is an address, a clone of one branch).
    ui.hyperlink_to(tr("Open the page of GitHub for the pull request"), &look.page);
    act
}

/// The form of a new one.
fn new(found: &Found, look: &Look, at: &openecraft_git::pull_requests::Found, draft: &mut Draft, chosen: Option<&str>, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    match at.fork() {
        Some(fork) => ui.label(tr_fmt!("The branch {} of the fork {} has no pull request yet. A new one goes to {}, the repository the fork was made of", look.branch, fork, at.goes_to())),
        None => ui.label(tr_fmt!("The branch {} has no pull request yet. A new one goes to {}", look.branch, at.goes_to())),
    };
    egui::Grid::new("git_pull_new").num_columns(2).show(ui, |ui| {
        ui.label(tr("Merge into"));
        ui.add(egui::TextEdit::singleline(&mut draft.base).id_salt("git_pull_base").desired_width(200.0)).on_hover_text(tr("The branch at GitHub that gets the changes"));
        ui.end_row();
        ui.label(tr("Title"));
        ui.add(egui::TextEdit::singleline(&mut draft.title).id_salt("git_pull_title").desired_width(400.0));
        ui.end_row();
        ui.label(tr("Text"));
        ui.add(egui::TextEdit::multiline(&mut draft.text).id_salt("git_pull_text").desired_rows(4).desired_width(400.0));
        ui.end_row();
    });
    if at.is_base(&look.branch, draft.base.trim()) {
        ui.colored_label(crate::style::warning(), is_base(draft.base.trim()));
        return ui.button(tr("Show the branches")).clicked().then_some(Act::Branch);
    }
    if let Some(first) = at.there.first() {
        ui.colored_label(crate::style::warning(), first);
        return meet(found, look, at.there, chosen, idle, ui);
    }
    if !found.status.files.is_empty() {
        ui.weak(tr("Changes that are not committed are not in the pull request"));
    }
    let button = ui.add_enabled(idle && !draft.title.trim().is_empty() && !draft.base.trim().is_empty(), egui::Button::new(tr("Make the pull request")));
    button.on_hover_text(tr("Everyone who can see the repository sees it at once")).clicked().then_some(Act::Create)
}

/// The one that is there.
fn there(found: &Found, look: &Look, there: There, pull: &Pull, chosen: Option<&str>, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("#{} {}", pull.number, pull.title)).strong());
        ui.weak(tr_fmt!("into {}", pull.base));
        if let Some(address) = &pull.address {
            ui.hyperlink_to(tr("Open at GitHub"), address);
        }
    });
    let mut act = None;
    if let Some(first) = there.first() {
        ui.colored_label(crate::style::warning(), if there == There::Newer { first } else { tr("The commit checked out here is not in the pull request yet") });
        act = meet(found, look, there, chosen, idle, ui);
    }
    match &pull.checks {
        Err(e) => _ = ui.colored_label(crate::style::warning(), tr_fmt!("The checks cannot be read: {}", e)),
        Ok(checks) if checks.is_empty() => _ = ui.weak(tr("No checks yet")),
        Ok(checks) => {
            egui::ScrollArea::vertical().id_salt("git_checks").max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
                for check in checks {
                    let (text, color) = match check.state {
                        CheckState::Running => (tr("running"), crate::style::warning()),
                        CheckState::Passed => (tr("passed"), crate::style::ok()),
                        CheckState::Failed => (tr("failed"), crate::style::error()),
                        CheckState::Skipped => (tr("skipped"), ui.visuals().weak_text_color()),
                    };
                    ui.horizontal(|ui| {
                        ui.colored_label(color, text);
                        match &check.address {
                            Some(address) => _ = ui.hyperlink_to(&check.name, address),
                            None => _ = ui.label(&check.name),
                        }
                    });
                }
            });
        }
    }
    match &pull.pictures {
        Err(e) => _ = ui.colored_label(crate::style::warning(), tr_fmt!("The page pictures cannot be read: {}", e)),
        Ok(None) => _ = ui.weak(tr("No page pictures yet: the GitHub workflow of the project makes them, which Set up git writes")),
        Ok(Some(pictures)) => shown(pictures, ui),
    }
    act
}

fn shown(pictures: &Pictures, ui: &mut egui::Ui) {
    if !pictures.current {
        ui.weak(tr("The page pictures are of an earlier commit"));
    }
    if let Some(address) = &pictures.address {
        ui.hyperlink_to(tr("Pictures of the changed pages"), address);
    }
    egui::ScrollArea::vertical().id_salt("git_pull_pictures").max_height(160.0).show(ui, |ui| ui.label(&pictures.text));
}

#[cfg(test)]
mod tests;
