//! The branches of the Git pane: created, switched to and deleted by `openecraft_git::branches`, in jobs beside the window.
//! A switch puts another state of the project into the files: the session writes nothing into them while it runs
//! (`Session::hold_for_switch`), and the editor shows that state once it is over (`Session::take_switched`), also when the
//! pane is hidden.

use super::commit::said;
use openecraft_ui::row_menu::{self, Offered};
use super::{ask, place, Found, GitUi, Session};
use egui::RichText;
use openecraft_git::branches::{create, delete, switch, Branch, Switched};
use openecraft_git::foreign::Question;
use openecraft_git::sync::{Asked, Order};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Handle, Outcome};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct BranchesUi {
    /// The list opens with the next frame.
    pub(super) show: bool,
    /// The name of the branch to create.
    name: String,
    running: Option<Running>,
    /// The programs to ask about, and what waits for the answer.
    question: Option<(Question, Act)>,
    /// The switch was refused for changes that are not committed.
    not_committed: bool,
    /// What became of the last step, with a note.
    result: Option<Result<(String, Option<String>), String>>,
}

struct Running {
    act: Act,
    job: Handle<Result<Step, String>>,
    /// Stops git. Not the cancel of the job: whether the branch was switched is told all the same.
    stop: Arc<AtomicBool>,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Create(String),
    Switch(Branch),
    Delete(String),
    /// Commit before the switch.
    Commit,
    /// The answer to the question.
    Allow,
    Cancel,
}

/// What became of a job.
enum Step {
    Asks(Question),
    Switched(Switched),
    /// The last commit of the branch.
    Deleted(String),
}

impl BranchesUi {
    pub(super) fn busy(&self) -> bool {
        self.running.is_some()
    }
}

impl GitUi {
    /// Shows the branches.
    pub fn show_branches(&mut self) {
        self.branches.show = true;
        self.show_parts();
    }

    /// Does what the user asked for in the part of the branches.
    pub(super) fn branch_act(&mut self, act: Act, session: &mut Session) {
        let waiting = self.branches.question.take();
        self.branches.not_committed = false;
        let act = match act {
            Act::Cancel => {
                if let Some(running) = &self.branches.running {
                    running.stop.store(true, Ordering::Release);
                }
                return;
            }
            Act::Commit => return self.show_commit(),
            Act::Allow => {
                let Some((question, act)) = waiting else { return };
                question.allow(&mut self.answers);
                act
            }
            act => act,
        };
        self.branches.result = self.start_branch(act, session).err().map(Err);
    }

    fn start_branch(&mut self, act: Act, session: &mut Session) -> Result<(), String> {
        let Some(file) = &self.of else { return Ok(()) };
        let hold = matches!(act, Act::Switch(_)).then(|| session.hold_for_switch()).transpose()?;
        let ((dir, entry), program, answers) = (place(file), self.program.clone(), self.answers.clone());
        let (stop, wanted) = (Arc::new(AtomicBool::new(false)), act.clone());
        let (stopped, beside) = (stop.clone(), self.beside.clone());
        let job = self.runner().start(label(&act), move |_: &openecraft_jobs::Ctx| {
            let order = Order { dir: &dir, entry: &entry, program: program.as_ref(), answers: &answers };
            let cancelled = || stopped.load(Ordering::Acquire) || hold.as_ref().is_some_and(|hold| hold.leaving());
            let asked = match &wanted {
                Act::Create(name) => create(&order, name, &cancelled)?,
                Act::Switch(branch) => {
                    branch.free_of(&dir, &beside)?;
                    switch(&order, branch, &cancelled)?
                }
                Act::Delete(name) => {
                    return Ok(match delete(&order, name, &cancelled)? {
                        Asked::Asks(question) => Step::Asks(question),
                        Asked::Done(commit) => Step::Deleted(commit),
                    })
                }
                Act::Commit | Act::Allow | Act::Cancel => return Err(tr("Cancelled").into()),
            };
            if let (Asked::Done(Switched::Done { .. }), Some(hold)) = (&asked, &hold) {
                hold.switched();
            }
            Ok(match asked {
                Asked::Asks(question) => Step::Asks(question),
                Asked::Done(switched) => Step::Switched(switched),
            })
        });
        self.branches.running = Some(Running { act, job, stop });
        Ok(())
    }

    /// Takes what became of a step.
    pub(super) fn follow_branch(&mut self, ui: &egui::Ui) {
        let Some(outcome) = self.branches.running.as_ref().and_then(|running| running.job.take()) else { return };
        let Some(Running { act, .. }) = self.branches.running.take() else { return };
        self.at = None;
        ui.ctx().request_repaint();
        let step = match outcome {
            Outcome::Done(Ok(step)) => step,
            Outcome::Done(Err(e)) | Outcome::Failed(e) => return self.branches.result = Some(Err(e)),
            Outcome::Cancelled => return,
        };
        let done = match (step, act) {
            (Step::Asks(question), act) => return self.branches.question = Some((question, act)),
            (Step::Switched(Switched::NotCommitted), _) => return self.branches.not_committed = true,
            (Step::Switched(Switched::Done { note }), Act::Create(name)) => {
                self.branches.name.clear();
                (tr_fmt!("Created the branch {} and switched to it", name), note)
            }
            (Step::Switched(Switched::Done { note }), Act::Switch(branch)) => (tr_fmt!("Switched to the branch {}", branch.name), note),
            (Step::Deleted(commit), Act::Delete(name)) => (tr_fmt!("Deleted the branch {}. Its last commit was {}", name, commit), None),
            _ => return,
        };
        // What waited there was of the branch before.
        self.sync = Default::default();
        self.branches.result = Some(Ok(done));
    }
}

fn label(act: &Act) -> &'static str {
    match act {
        Act::Create(_) => tr("Creating the branch"),
        Act::Delete(_) => tr("Deleting the branch"),
        _ => tr("Switching the branch"),
    }
}

/// The part of the pane: what became of the last step, what waits for the user, and the branches; `idle`: nothing else of
/// the pane runs git.
pub(super) fn part(found: &Found, st: &mut BranchesUi, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    if let Some(running) = &st.running {
        ui.label(label(&running.act));
        return ui.button(tr("Cancel")).clicked().then_some(Act::Cancel);
    }
    match &st.result {
        Some(Ok((text, note))) => {
            ui.colored_label(crate::style::ok(), text);
            if let Some(note) = note {
                ui.push_id("git_branches", |ui| said(note, ui));
            }
        }
        Some(Err(e)) => ui.push_id("git_branches", |ui| said(e, ui)).inner,
        None => {}
    }
    if let Some((question, _)) = &st.question {
        ui.label(tr("This repository names programs itself that git can run for this step. Nothing was changed or sent yet:"));
        return ask(question, true, ui).map(|yes| if yes { Act::Allow } else { Act::Cancel });
    }
    if st.not_committed {
        ui.colored_label(crate::style::warning(), tr("The project has changes that are not committed, and the other branch would replace them. Commit them first, or create a new branch, which takes them along"));
        return ui
            .horizontal(|ui| {
                let commit = ui.button(tr("Commit first")).clicked().then_some(Act::Commit);
                let cancel = ui.button(tr("Cancel")).clicked().then_some(Act::Cancel);
                commit.or(cancel)
            })
            .inner;
    }
    let show = std::mem::take(&mut st.show).then_some(true);
    egui::CollapsingHeader::new(tr("Branches of the repository")).id_salt("git_branch_list").open(show).show(ui, |ui| list(found, &mut st.name, idle, ui)).body_returned.flatten()
}

fn list(found: &Found, name: &mut String, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let mut act = None;
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt("git_branches").max_height(200.0).auto_shrink([false, true]).show_rows(ui, height, found.branches.len(), |ui, rows| {
        for branch in &found.branches[rows] {
            let menu = row_menu::begin(ui, ("branch", &branch.name));
            ui.horizontal(|ui| {
                if branch.here {
                    ui.label(RichText::new(&branch.name).strong());
                    ui.weak(tr("checked out"));
                    return;
                }
                let free = idle && branch.elsewhere.is_none();
                if ui.add_enabled(free, egui::Button::new(tr("Switch to it"))).on_hover_text(tr("Shows the project as this branch has it. The changes have to be committed, and the undo steps are those of that branch")).offered(tr("Switch to it")).clicked() {
                    act = Some(Act::Switch(branch.clone()));
                }
                if branch.remote.is_none() && ui.add_enabled(free, egui::Button::new(tr("Delete"))).on_hover_text(tr("Deletes the branch on this computer. Only one whose commits are merged is deleted, and the branch at the remote stays")).offered(tr("Delete")).clicked() {
                    act = Some(Act::Delete(branch.name.clone()));
                }
                ui.label(&branch.name);
                if let Some(remote) = &branch.remote {
                    ui.weak(tr_fmt!("only at {}, as of the last fetch", remote));
                }
                if let Some(tree) = &branch.elsewhere {
                    ui.weak(tr_fmt!("checked out in {}", tree));
                }
            });
            menu.end(ui);
        }
    });
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(name).hint_text(tr("Name of the new branch")).desired_width(200.0));
        let button = ui.add_enabled(idle && !name.trim().is_empty(), egui::Button::new(tr("Create branch")));
        if button.on_hover_text(tr("Creates a branch from the commit checked out and switches to it. Changes that are not committed go along")).clicked() {
            act = Some(Act::Create(name.trim().to_string()));
        }
    });
    act
}

#[cfg(test)]
mod tests;
