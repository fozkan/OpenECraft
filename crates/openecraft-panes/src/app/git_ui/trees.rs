//! The work trees of the Git pane: a branch in a folder of its own beside the repository, for the task of an agent, made
//! and removed by `openecraft_git::worktrees` in jobs beside the window. The open project stays as it is.

use super::commit::said;
use openecraft_ui::row_menu::{self, Offered};
use super::{ask, place, Found, GitUi};
use egui::RichText;
use openecraft_core::fsys::{display_path, resolved_path};
use openecraft_git::foreign::Question;
use openecraft_git::sync::{Asked, Order};
use openecraft_git::worktrees::{create, remove, Made};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Handle, Outcome};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct TreesUi {
    /// The name of the branch to create.
    name: String,
    running: Option<Running>,
    /// The programs to ask about, and what waits for the answer.
    question: Option<(Question, Act)>,
    /// What became of the last step, with a note.
    result: Option<Result<(String, Option<String>), String>>,
}

struct Running {
    act: Act,
    job: Handle<Result<Step, String>>,
    /// Stops git. Not the cancel of the job: whether the work tree was made is told all the same.
    stop: Arc<AtomicBool>,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    /// A branch in a work tree of its own.
    Create(String),
    /// The top folder of the work tree.
    Remove(PathBuf),
    /// The answer to the question.
    Allow,
    Cancel,
}

/// What became of a job.
enum Step {
    Asks(Question),
    Made(Made),
    Removed,
}

impl TreesUi {
    pub(super) fn busy(&self) -> bool {
        self.running.is_some()
    }
}

impl GitUi {
    /// Does what the user asked for in the part of the work trees.
    pub(super) fn tree_act(&mut self, act: Act) {
        let waiting = self.trees.question.take();
        let act = match act {
            Act::Cancel => {
                if let Some(running) = &self.trees.running {
                    running.stop.store(true, Ordering::Release);
                }
                return;
            }
            Act::Allow => {
                let Some((question, act)) = waiting else { return };
                question.allow(&mut self.answers);
                act
            }
            act => act,
        };
        let Some(file) = &self.of else { return };
        let ((dir, entry), program, answers) = (place(file), self.program.clone(), self.answers.clone());
        let (stop, wanted) = (Arc::new(AtomicBool::new(false)), act.clone());
        let (stopped, beside) = (stop.clone(), self.beside.clone());
        let job = self.runner().start(label(&act), move |_: &openecraft_jobs::Ctx| {
            let order = Order { dir: &dir, entry: &entry, program: program.as_ref(), answers: &answers };
            let cancelled = || stopped.load(Ordering::Acquire);
            let step = match &wanted {
                Act::Create(name) => match create(&order, name, &cancelled)? {
                    Asked::Asks(question) => Step::Asks(question),
                    Asked::Done(made) => Step::Made(made),
                },
                Act::Remove(tree) => {
                    if let Some(open) = open_in(tree, &beside) {
                        return Err(tr_fmt!("A program has {} open: close it there first", display_path(open)));
                    }
                    match remove(&order, tree, &cancelled)? {
                        Asked::Asks(question) => Step::Asks(question),
                        Asked::Done(()) => Step::Removed,
                    }
                }
                Act::Allow | Act::Cancel => return Err(tr("Cancelled").into()),
            };
            Ok(step)
        });
        self.trees.result = None;
        self.trees.running = Some(Running { act, job, stop });
    }

    /// Takes what became of a step.
    pub(super) fn follow_tree(&mut self, ui: &egui::Ui) {
        let Some(outcome) = self.trees.running.as_ref().and_then(|running| running.job.take()) else { return };
        let Some(Running { act, .. }) = self.trees.running.take() else { return };
        self.at = None;
        ui.ctx().request_repaint();
        self.trees.result = match outcome {
            Outcome::Done(Ok(Step::Asks(question))) => return self.trees.question = Some((question, act)),
            Outcome::Done(Ok(Step::Made(made))) => {
                self.trees.name.clear();
                Some(Ok((tr_fmt!("Created the work tree with the project in {}", display_path(&made.folder)), made.note)))
            }
            Outcome::Done(Ok(Step::Removed)) => Some(Ok((tr("Removed the work tree. Its branch stays").to_string(), None))),
            Outcome::Done(Err(e)) | Outcome::Failed(e) => Some(Err(e)),
            Outcome::Cancelled => None,
        };
    }
}

/// The first of the projects `open` (manifests and indexes) that lies in the folder `tree`. A split project has no lock that
/// tells it.
fn open_in<'a>(tree: &Path, open: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let tree = resolved_path(tree);
    open.iter().find(|file| resolved_path(file).starts_with(&tree))
}

fn label(act: &Act) -> &'static str {
    match act {
        Act::Remove(_) => tr("Removing the work tree"),
        _ => tr("Creating the work tree"),
    }
}

/// The part of the pane: what became of the last step, what waits for the user, and the work trees; `idle`: nothing else
/// of the pane runs git.
pub(super) fn part(found: &Found, st: &mut TreesUi, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    if let Some(running) = &st.running {
        ui.label(label(&running.act));
        // One halfway removed would lack files.
        return (matches!(running.act, Act::Create(_)) && ui.button(tr("Cancel")).clicked()).then_some(Act::Cancel);
    }
    match &st.result {
        Some(Ok((text, note))) => {
            ui.colored_label(crate::style::ok(), text);
            if let Some(note) = note {
                ui.push_id("git_trees", |ui| said(note, ui));
            }
        }
        Some(Err(e)) => ui.push_id("git_trees", |ui| said(e, ui)).inner,
        None => {}
    }
    if let Some((question, _)) = &st.question {
        ui.label(tr("This repository names programs itself that git can run for this step. Nothing was changed or sent yet:"));
        return ask(question, true, ui).map(|yes| if yes { Act::Allow } else { Act::Cancel });
    }
    egui::CollapsingHeader::new(tr("Work trees for agents")).id_salt("git_tree_list").show(ui, |ui| list(found, &mut st.name, idle, ui)).body_returned.flatten()
}

fn list(found: &Found, name: &mut String, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let mut act = None;
    ui.weak(tr("An agent works on a branch in a folder of its own, and the project open here stays as it is. Give its MCP server that folder as OPENECRAFT_MCP_ROOT"));
    egui::ScrollArea::vertical().id_salt("git_trees").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
        for tree in &found.trees {
            let menu = row_menu::begin(ui, ("tree", &tree.folder));
            let folder = display_path(&tree.folder);
            ui.horizontal(|ui| {
                if ui.button(tr("Copy folder")).on_hover_text(tr("Copies the folder of the project in this work tree, for OPENECRAFT_MCP_ROOT")).offered(tr("Copy folder")).clicked() {
                    ui.ctx().copy_text(folder.clone());
                }
                let remove = ui.add_enabled(idle && !tree.main, egui::Button::new(tr("Remove")));
                if remove.on_hover_text(tr("Removes the folder and keeps the branch. A work tree with changes that are not committed, or with edits not written to the files, is not removed")).offered(tr("Remove")).refused(tr("The work tree of the repository itself is not removed")).clicked() {
                    act = Some(Act::Remove(tree.top.clone()));
                }
                ui.label(RichText::new(tree.branch.as_deref().unwrap_or(tr("no branch"))).strong());
                ui.monospace(&folder);
            });
            menu.end(ui);
        }
    });
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(name).id_salt("git_tree_name").hint_text(tr("Name of the new branch")).desired_width(200.0));
        let button = ui.add_enabled(idle && !name.trim().is_empty(), egui::Button::new(tr("Create work tree")));
        if button.on_hover_text(tr("Creates a branch from the commit checked out in a new folder beside the repository. Changes that are not committed stay here")).clicked() {
            act = Some(Act::Create(name.trim().to_string()));
        }
    });
    act
}

#[cfg(test)]
mod tests;
