//! Fetch, pull and push of the Git pane. `openecraft_git::sync` does them, in jobs beside the window; what a merge would
//! find is shown before it, and the session writes nothing into the files while git changes them
//! (`Session::hold_for_merge`).

mod conflicts;

use self::conflicts::ConflictsUi;
use super::commit::said;
use super::{ask, place, Found, GitUi, Session};
use crate::app::plugins_ui::run_named;
use openecraft_api::Plugins;
use openecraft_git::conflicts::{finish, Finished};
use openecraft_git::foreign::Question;
use openecraft_git::merge_check::{renumber_args, this_computer};
use openecraft_git::status::{FileChange, UnderWay};
use openecraft_git::sync::{changed_since, fetch, free_of, merge, prepare, push, refusal, take_back, Asked, Merged, Order, Pull, Pushed, Ready};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Handle, Outcome};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct SyncUi {
    running: Option<Running>,
    /// The programs to ask about, and what waits for the answer.
    question: Option<(Question, Act)>,
    /// A pull that waits for the user, with what the merge would find.
    ready: Option<Ready>,
    /// The remote has commits that the branch lacks: what git said of the push.
    refused: Option<String>,
    /// The remote chosen for a branch without an upstream branch.
    remote: Option<String>,
    conflicts: ConflictsUi,
    /// What became of the last step, with a note.
    result: Option<Result<(String, Option<String>), String>>,
}

struct Running {
    act: Act,
    job: Handle<Result<Step, String>>,
    /// Stops git. Not the cancel of the job: what became of a merge is told all the same.
    stop: Arc<AtomicBool>,
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Fetch,
    Pull,
    /// The second step of a pull.
    Merge,
    Push,
    TakeBack,
    /// Commit the merge that waits, with the sides taken.
    Finish,
    /// Another client number for this working copy.
    Renumber,
    /// The answer to the question.
    Allow,
    Cancel,
}

/// What became of a job.
enum Step {
    Asks(Question),
    Fetched,
    Pull(Pull),
    Merged(Merged),
    Pushed(Pushed),
    TakenBack,
    Finished(Finished),
    /// The arguments of the command that gives another client number.
    Renumber(Value),
}

/// The step of a job, or its question.
fn step<T>(asked: Asked<T>, done: impl FnOnce(T) -> Step) -> Step {
    match asked {
        Asked::Asks(question) => Step::Asks(question),
        Asked::Done(value) => done(value),
    }
}

impl SyncUi {
    pub(super) fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The remote chosen for a branch without an upstream branch.
    pub(super) fn chosen(&self) -> Option<&str> {
        self.remote.as_deref()
    }

    fn cancel(&mut self) {
        (self.question, self.ready, self.refused, self.conflicts.numbers) = (None, None, None, None);
        if let Some(running) = &self.running {
            running.stop.store(true, Ordering::Release);
        }
    }

    /// Another project is opened: only what changes the files goes on, which the session waits for.
    pub(super) fn leave(&mut self) {
        if self.running.as_ref().is_some_and(|running| !matches!(running.act, Act::Merge | Act::TakeBack | Act::Finish)) {
            self.cancel();
        }
    }
}

impl GitUi {
    /// Shows the part of the remote branch, whose place the page pictures take.
    pub fn show_sync(&mut self) {
        self.pictures.open = false;
    }

    /// Does what the user asked for in the part of fetch, pull and push.
    pub(super) fn sync_act(&mut self, act: Act, session: &mut Session) {
        let act = match act {
            Act::Cancel => return self.sync.cancel(),
            Act::Allow => {
                let Some((question, act)) = self.sync.question.take() else { return };
                question.allow(&mut self.answers);
                act
            }
            act => act,
        };
        let ready = self.sync.ready.take();
        (self.sync.question, self.sync.refused, self.sync.result) = (None, None, None);
        if let Err(e) = self.start_sync(act, ready, session) {
            self.sync.result = Some(Err(e));
        }
    }

    fn start_sync(&mut self, act: Act, ready: Option<Ready>, session: &mut Session) -> Result<(), String> {
        let Some(file) = self.of.clone() else { return Ok(()) };
        if matches!(act, Act::Pull | Act::Merge) {
            if session.files_held() {
                return Err(session.held_text().into());
            }
            if session.follows_host() {
                return Err(tr("Another program has the project folder open and writes its files: pull there").into());
            }
            // The edits of the last seconds are changes to commit first too.
            session.fold_committed();
            if session.dirty() {
                return Err(tr("The last changes are not in the files of the project: save it and commit them, then pull").into());
            }
        }
        let hold = matches!(act, Act::Merge | Act::TakeBack | Act::Finish).then(|| session.hold_for_merge()).transpose()?;
        let ((dir, entry), program, answers) = (place(&file), self.program.clone(), self.answers.clone());
        let (remote, waiting, stop) = (self.sync.remote.clone(), ready.clone(), Arc::new(AtomicBool::new(false)));
        let (stopped, beside) = (stop.clone(), self.beside.clone());
        let (seen, choices, agreed) = self.sync.conflicts.order();
        let job = self.runner().start(label(act), move |_: &openecraft_jobs::Ctx| {
            let order = Order { dir: &dir, entry: &entry, program: program.as_ref(), answers: &answers };
            let cancelled = || stopped.load(Ordering::Acquire) || hold.as_ref().is_some_and(|hold| hold.leaving());
            let remote = remote.as_deref();
            match (act, &ready) {
                (Act::Fetch, _) => fetch(&order, remote, &cancelled).map(|asked| step(asked, |()| Step::Fetched)),
                (Act::Pull, _) => prepare(&order, &cancelled).map(|asked| step(asked, Step::Pull)),
                (Act::Merge, Some(ready)) => {
                    ready.free_of(&dir, &beside)?;
                    let merged = merge(&order, ready, &cancelled)?;
                    if let (Asked::Done(Merged::Stopped { until, .. }), Some(hold)) = (&merged, &hold) {
                        hold.wait_until_gone(until.clone());
                    }
                    Ok(step(merged, Step::Merged))
                }
                (Act::Push, _) => push(&order, remote, &cancelled).map(|asked| step(asked, Step::Pushed)),
                (Act::TakeBack, _) => free_of(&dir, "HEAD", "MERGE_HEAD", &beside).and_then(|()| take_back(&order)).map(|asked| step(asked, |()| Step::TakenBack)),
                (Act::Finish, _) => finish(&order, &seen, &choices, &agreed, &cancelled).map(|asked| step(asked, Step::Finished)),
                (Act::Renumber, Some(ready)) => renumber_args(&file, &ready.theirs, &this_computer()?).map(Step::Renumber),
                (Act::Merge | Act::Renumber | Act::Allow | Act::Cancel, _) => Err(tr("Cancelled").into()),
            }
        });
        // Kept for the question before the merge.
        self.sync.ready = waiting.filter(|_| act == Act::Merge);
        self.sync.running = Some(Running { act, job, stop });
        Ok(())
    }

    /// Takes what became of a step, and goes on with a pull that has nothing to ask.
    pub(super) fn follow_sync(&mut self, session: &mut Session, plugins: &Plugins, ui: &egui::Ui) {
        let Some(outcome) = self.sync.running.as_ref().and_then(|running| running.job.take()) else { return };
        let act = self.sync.running.take().map_or(Act::Cancel, |running| running.act);
        // Read again, also after an error, which can come after a part of it.
        self.at = None;
        ui.ctx().request_repaint();
        let step = match outcome {
            Outcome::Done(Ok(step)) => step,
            Outcome::Done(Err(e)) | Outcome::Failed(e) => {
                (self.sync.result, self.sync.ready) = (Some(Err(e)), None);
                return;
            }
            Outcome::Cancelled => return,
        };
        if matches!(step, Step::Fetched | Step::Pushed(_)) {
            self.pull.ask_again();
        }
        let done = |text: &str| Some(Ok((text.to_string(), None)));
        match step {
            Step::Asks(question) => {
                self.sync.question = Some((question, act));
                return;
            }
            Step::Fetched => self.sync.result = done(tr("Fetched")),
            Step::Pull(Pull::UpToDate) => self.sync.result = done(tr("Nothing to pull: the branch has all commits of its upstream branch")),
            Step::Pull(Pull::Ready(ready)) => {
                let asks = ready.check.as_ref().is_some_and(|check| !check.as_ref().is_ok_and(Vec::is_empty));
                self.sync.ready = Some(ready);
                if !asks {
                    self.sync_act(Act::Merge, session);
                }
                return;
            }
            Step::Merged(Merged::Done { commit, note }) => self.sync.result = Some(Ok((tr_fmt!("Pulled: the branch is at {}", commit), note))),
            // The state that is read again shows the files.
            Step::Merged(Merged::Stopped { said, .. }) => self.sync.result = Some(Err(said)),
            Step::Pushed(Pushed::Done(remote)) => self.sync.result = Some(Ok((tr_fmt!("Pushed to {}", remote), None))),
            Step::Pushed(Pushed::Refused(said)) => self.sync.refused = Some(said),
            Step::TakenBack => self.sync.result = done(tr("The merge was taken back: the files are as before the pull")),
            Step::Finished(Finished::Numbers(numbers)) => self.sync.conflicts.numbers = Some(numbers),
            Step::Finished(Finished::Done(finished)) => {
                self.sync.conflicts = ConflictsUi::default();
                self.sync.result = Some(Ok((tr_fmt!("The merge is finished: the branch is at {}", finished.commit), finished.note)));
            }
            Step::Renumber(args) => {
                let renumbered = run_named(session, plugins, "renumber_working_copy", args);
                self.sync.result = Some(renumbered.map(|_| (tr("This working copy has a new client number: commit the change, then pull again").to_string(), None)));
            }
        }
        self.sync.ready = None;
    }
}

fn label(act: Act) -> &'static str {
    match act {
        Act::Fetch => tr("Fetching"),
        Act::Pull => tr("Fetching and checking what a pull brings"),
        Act::Merge => tr("Merging"),
        Act::Push => tr("Pushing"),
        Act::TakeBack => tr("Taking the merge back"),
        Act::Finish => tr("Finishing the merge"),
        Act::Renumber | Act::Allow | Act::Cancel => tr("Looking for a free client number"),
    }
}

/// The part of the pane: what became of the last step, what waits for the user, and the buttons; `held`: the
/// session writes nothing into the files (`Session::files_held`); `idle`: nothing else of the pane runs git.
pub(super) fn part(found: &Found, st: &mut SyncUi, held: bool, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    if let Some(running) = &st.running {
        ui.label(label(running.act));
        if matches!(running.act, Act::Fetch | Act::Pull | Act::Push) {
            ui.weak(tr("A server can take its time, and the sign-in of git can wait for you in a window of its own"));
        }
        // Taking a merge back halfway would leave files of both states.
        return (running.act != Act::TakeBack && ui.button(tr("Cancel")).clicked()).then_some(Act::Cancel);
    }
    match &st.result {
        Some(Ok((text, note))) => {
            ui.colored_label(crate::style::ok(), text);
            if let Some(note) = note {
                said(note, ui);
            }
        }
        Some(Err(e)) => ui.push_id("git_sync", |ui| said(e, ui)).inner,
        None => {}
    }
    if let Some((question, _)) = &st.question {
        ui.label(tr("This repository names programs itself that git can run for this step. Nothing was changed or sent yet:"));
        return ask(question, true, ui).map(|yes| if yes { Act::Allow } else { Act::Cancel });
    }
    if found.status.under_way == Some(UnderWay::Merge) {
        return stopped(found, &mut st.conflicts, held, idle, ui);
    }
    if let Some(ready) = &st.ready {
        return findings(ready, idle, ui);
    }
    if let Some(e) = &st.refused {
        ui.colored_label(crate::style::warning(), tr("The remote has commits that this branch lacks, and nothing was sent: pull them first, then push again"));
        ui.push_id("git_sync", |ui| said(e, ui));
        return two(tr("Pull"), Act::Pull, idle, ui);
    }
    buttons(found, st, idle, ui)
}

/// A button for `act` and one that leaves it.
fn two(text: &str, act: Act, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    ui.horizontal(|ui| {
        let go = ui.add_enabled(idle, egui::Button::new(text)).clicked();
        let no = ui.button(tr("Cancel")).clicked();
        go.then_some(act).or(no.then_some(Act::Cancel))
    })
    .inner
}

/// The merge that waits in the files.
fn stopped(found: &Found, st: &mut ConflictsUi, held: bool, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let conflicts: Vec<&str> = found.status.files.iter().filter(|(_, change)| **change == FileChange::Conflict).map(|(path, _)| path.as_str()).collect();
    if !conflicts.is_empty() {
        ui.label(tr_fmt!("{} files have conflicts and keep the side of this branch for now:", conflicts.len()));
        egui::ScrollArea::vertical().id_salt("git_conflicts").max_height(120.0).show(ui, |ui| conflicts.iter().for_each(|path| _ = ui.label(*path)));
    }
    // Not held: started outside this window, or before the project was opened.
    ui.label(if held {
        tr("Take a side for each conflict and finish the merge, or take it back. Until then your edits are kept and not written to the files")
    } else {
        tr("Take a side for each conflict and finish the merge, or take it back. Your edits are written to the files as always: after an edit of a file of the merge neither can be done here")
    });
    let finish = conflicts::part(found, st, idle, ui);
    if finish.is_some() {
        return finish;
    }
    if !found.take_back {
        ui.colored_label(crate::style::warning(), changed_since());
        return None;
    }
    let button = ui.add_enabled(idle, egui::Button::new(tr("Take the merge back")));
    button.on_hover_text(tr("Puts the files and the branch back as they were before the pull. The commits that were fetched stay")).clicked().then_some(Act::TakeBack)
}

/// What the merge of a pull would find.
fn findings(ready: &Ready, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let list = match &ready.check {
        Some(Ok(list)) => &list[..],
        Some(Err(e)) => {
            ui.colored_label(crate::style::warning(), tr("What the merge would find cannot be told. Nothing was changed yet"));
            ui.push_id("git_sync", |ui| said(e, ui));
            &[]
        }
        None => &[],
    };
    if !list.is_empty() {
        ui.label(tr_fmt!("Both sides changed the project. Found before the merge with {}, nothing was changed yet:", ready.upstream));
        egui::ScrollArea::vertical().id_salt("git_findings").max_height(200.0).show(ui, |ui| {
            for finding in list {
                let color = if finding.conflict { crate::style::error() } else { crate::style::warning() };
                ui.colored_label(color, &finding.text);
            }
        });
    }
    if list.iter().any(|finding| finding.client) {
        ui.label(tr("Two working copies create objects under one client number. Give this one another number, commit that and pull again"));
        return two(tr("Give this working copy a new number"), Act::Renumber, idle, ui);
    }
    two(tr("Merge all the same"), Act::Merge, idle, ui)
}

fn buttons(found: &Found, st: &mut SyncUi, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let (remotes, status) = (&found.remotes, &found.status);
    if remotes.names.is_empty() && remotes.upstream.is_none() {
        ui.weak(tr("The repository has no remote, which is the place its commits are shared at. Add one with: git remote add origin <address>"));
        return None;
    }
    if remotes.upstream.is_none() && remotes.names.len() > 1 {
        egui::ComboBox::from_id_salt("git_remote").selected_text(st.remote.as_deref().unwrap_or(tr("Choose a remote"))).show_ui(ui, |ui| {
            for name in &remotes.names {
                ui.selectable_value(&mut st.remote, Some(name.clone()), name);
            }
        });
    }
    let chosen = remotes.upstream.is_some() || remotes.names.len() == 1 || st.remote.is_some();
    let choose = tr("The repository has several remotes: choose one");
    let no_upstream = || (status.upstream.is_none() || status.ahead_behind.is_none()).then(|| tr("The branch has no upstream branch yet: push it first"));
    let pull = refusal(&found.entry, status).or_else(no_upstream).map(str::to_string);
    let push = match &status.branch {
        None => Some(tr("Without a branch there is nothing to pull into or push: switch to a branch with git first").to_string()),
        Some(_) if status.commit.is_none() => Some(tr("The branch has no commit yet: commit first, then push").to_string()),
        Some(branch) => remotes.target(branch, st.remote.as_deref()).err(),
    };
    let mut act = None;
    ui.horizontal(|ui| {
        let mut button = |text: &str, tip: &str, why: Option<String>, of: Act| {
            let button = ui.add_enabled(idle && why.is_none(), egui::Button::new(text)).on_hover_text(tip);
            if button.on_disabled_hover_text(why.unwrap_or_default()).clicked() {
                act = Some(of);
            }
        };
        button(tr("Fetch"), tr("Gets the commits of the remote and changes no file: then the pane tells how far the branch is behind"), (!chosen).then(|| choose.to_string()), Act::Fetch);
        button(tr("Pull"), tr("Fetches, and merges the commits of the upstream branch into this one. What both sides changed is shown before"), pull, Act::Pull);
        button(tr("Push"), tr("Sends the commits of this branch to the remote. Commits of others there are never replaced"), push, Act::Push);
    });
    act
}

#[cfg(test)]
mod tests;
