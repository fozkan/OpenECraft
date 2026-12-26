//! The dialog that clones a git repository into a new folder. `openecraft_git::clone` does it, in a job beside the window;
//! the project in it is opened, and with several the user chooses one.

use super::commit::said;
use openecraft_core::fsys::display_path;
use openecraft_git::clone::{clone, target, without_sign_in, Address, Cloned, Refused};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Handle, Outcome, Runner};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub struct CloneUi {
    /// The dialog is shown.
    pub open: bool,
    /// Where git runs (the editor gives the runner of its threads); none: here, at once.
    pub runner: Option<Runner>,
    address: String,
    /// The folder that gets the new one.
    parent: String,
    /// The name of the new one; empty: that of the repository.
    name: String,
    running: Option<Running>,
    result: Option<Result<Cloned, String>>,
    /// The project that is being opened: the Git pane then offers the set-up of its repository.
    pub opening: Option<PathBuf>,
}

struct Running {
    job: Handle<Result<Cloned, String>>,
    /// Stops git. Not the cancel of the job, which would not tell what became of the folder.
    stop: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl CloneUi {
    /// Shows the dialog; `parent`: the folder to propose.
    pub fn show(&mut self, parent: Option<String>) {
        self.open = true;
        if self.parent.is_empty() {
            self.parent = parent.unwrap_or_default();
        }
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    fn order(&mut self) {
        match Address::parse(&self.address) {
            Ok(address) => self.start(address),
            Err(why) => {
                if why == Refused::SignIn {
                    self.address = without_sign_in(self.address.trim());
                }
                self.result = Some(Err(why.text().into()));
            }
        }
    }

    fn start(&mut self, address: Address) {
        let name = Some(self.name.trim().to_string()).filter(|name| !name.is_empty()).unwrap_or_else(|| address.name());
        let parent = PathBuf::from(self.parent.trim());
        self.result = None;
        if let Err(e) = target(&parent, &name) {
            self.result = Some(Err(e));
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let runner = self.runner.clone().unwrap_or_else(Runner::inline);
        let job = runner.start(tr("Cloning the repository"), move |_: &openecraft_jobs::Ctx| {
            if !openecraft_git::installed() {
                return Err(tr("Git is not installed on this computer, or it does not start").into());
            }
            clone(&address, &parent, &name, &|| stopped.load(Ordering::Acquire))
        });
        self.running = Some(Running { job, stop });
    }

    /// Takes what became of the clone; the project to open, where there is one only.
    fn follow(&mut self) -> Option<PathBuf> {
        let outcome = self.running.as_ref()?.job.take()?;
        self.running = None;
        self.result = match outcome {
            Outcome::Done(done) => Some(done),
            Outcome::Failed(e) => Some(Err(e)),
            Outcome::Cancelled => None,
        };
        match &self.result {
            Some(Ok(cloned)) if cloned.projects.len() == 1 => Some(cloned.projects[0].clone()),
            _ => None,
        }
    }

    /// Draws the dialog; the manifest or index of a project to open, and what to say of its clone.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<(PathBuf, String)> {
        let mut open = self.follow();
        ui.add_enabled_ui(!self.busy(), |ui| {
            egui::Grid::new("git_clone").num_columns(2).show(ui, |ui| {
                ui.label(tr("Address of the repository"));
                ui.add(egui::TextEdit::singleline(&mut self.address).id_salt("git_clone_address").hint_text("https://github.com/…").desired_width(400.0));
                ui.end_row();
                ui.label(tr("Into the folder"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.parent).id_salt("git_clone_parent").desired_width(320.0));
                    if ui.button(tr("Choose…")).clicked() {
                        if let Some(folder) = openecraft_ui::io::pick_folder() {
                            self.parent = folder;
                        }
                    }
                });
                ui.end_row();
                ui.label(tr("Name of the new folder"));
                let name = Address::parse(&self.address).map(|address| address.name()).unwrap_or_default();
                ui.add(egui::TextEdit::singleline(&mut self.name).id_salt("git_clone_name").hint_text(name).desired_width(200.0));
                ui.end_row();
            });
        });
        if self.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Cloning the repository"));
            });
            ui.weak(tr("A server can take its time, and the sign-in of git can wait for you in a window of its own"));
            if let (true, Some(running)) = (ui.button(tr("Cancel")).clicked(), &self.running) {
                running.stop.store(true, Ordering::Release);
            }
            return None;
        }
        match &self.result {
            Some(Ok(cloned)) => open = open.or_else(|| result(cloned, ui)),
            Some(Err(e)) => said(e, ui),
            None => _ = ui.weak(tr("Git signs in as it does in a terminal. Nothing the repository brings is run, and its submodules are not fetched")),
        }
        let ready = !self.address.trim().is_empty() && !self.parent.trim().is_empty();
        if ui.add_enabled(ready, egui::Button::new(tr("Clone"))).clicked() {
            self.order();
            ui.ctx().request_repaint();
        }
        let (project, Some(Ok(cloned))) = (open?, &self.result) else { return None };
        let mut text = tr_fmt!("Cloned into {}", display_path(&cloned.folder));
        if cloned.submodules {
            text = [&text, no_submodules()].join(". ");
        }
        *self = CloneUi { runner: self.runner.take(), parent: std::mem::take(&mut self.parent), opening: Some(project.clone()), ..Default::default() };
        Some((project, text))
    }
}

fn no_submodules() -> &'static str {
    tr("The repository names submodules, which were not fetched: git submodule update --init gets them")
}

/// What was cloned, with the projects to choose from.
fn result(cloned: &Cloned, ui: &mut egui::Ui) -> Option<PathBuf> {
    let folder = |path: &Path| display_path(path);
    ui.colored_label(crate::style::ok(), tr_fmt!("Cloned into {}", folder(&cloned.folder)));
    if cloned.submodules {
        ui.label(no_submodules());
    }
    if cloned.projects.is_empty() {
        ui.colored_label(crate::style::warning(), tr("There is no project folder and no split project in it. The folder stays as it is"));
        return None;
    }
    ui.label(tr("There are several projects in it. Open one:"));
    let mut open = None;
    egui::ScrollArea::vertical().id_salt("git_clone_projects").max_height(200.0).show(ui, |ui| {
        for project in &cloned.projects {
            if ui.link(folder(project.strip_prefix(&cloned.folder).unwrap_or(project))).clicked() {
                open = Some(project.clone());
            }
        }
    });
    open
}

#[cfg(test)]
mod tests;
