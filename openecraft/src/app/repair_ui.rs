//! The repair of a project folder that did not open (roadmap 3.17b): `store::repair` plans it
//! in a job beside the window, a question lists what it will do, and only *Repair project
//! folder* changes files. The files it changes are copied beside the folder first. A folder
//! another program has open is not repaired: the question says so and plans again on demand.

use super::files::AfterReading;
use super::{App, Replace};
use crate::io::{self, Purpose};
use crate::jobs::Job;
use crate::projects::MAIN;
use egui::RichText;
use openecraft_core::error_kind::{kind_of, ErrorKind};
use openecraft_core::store::repair::{self, Plan, Repaired, Source};
use openecraft_i18n::{tr, tr_fmt};
use std::path::{Path, PathBuf};

/// An error with its kind, which only the thread that made it knows (`error_kind`).
type Failed = (ErrorKind, String);

/// A project folder that did not open and its repair.
pub(super) struct Repair {
    /// The manifest.
    name: String,
    /// Why the folder did not open.
    error: String,
    then: Then,
    step: Step,
}

/// Where the repaired project opens.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Then {
    /// In place of the project `target` (none: the one in front); in a new window once that is closed.
    Replace { target: Option<u32> },
    NewWindow,
    /// As the folder of the last session read again at the start: its copy in the main window has
    /// changes the folder lacks when `unsaved`, and may be older than the folder when not. `state`:
    /// of its history when the folder did not open.
    Reopened { unsaved: bool, state: u64 },
}

enum Step {
    /// None: there is nothing to tell but that the folder did not open.
    Planning(Job<Option<Result<Plan, Failed>>>),
    Ask(Plan),
    /// Another program or this editor has the folder open, as the text says.
    Blocked(String),
    Applying { job: Job<Result<PathBuf, Failed>>, complete: bool },
}

impl Repair {
    /// Whether a question waits for its answer, or for the repair agreed to.
    pub(super) fn asks(&self) -> bool {
        !matches!(self.step, Step::Planning(_))
    }
}

fn coded(e: String) -> Failed {
    (kind_of(&e), e)
}

/// Whether the file has everything that was saved in it; none: not known.
fn restored(f: &Repaired) -> Option<bool> {
    if f.source == Source::Lost || f.half_merged { Some(false) } else { f.as_saved }
}

/// Whether the repaired project has everything that was saved.
fn complete(plan: &Plan) -> bool {
    plan.files.iter().all(|f| restored(f) == Some(true))
}

/// What becomes of a file, in a few words.
fn outcome(f: &Repaired) -> &'static str {
    match (f.source, f.as_saved) {
        (Source::Lost, _) => tr("Cannot be recovered"),
        _ if f.half_merged => tr("Restored without the changes of the other side of the merge: the copy has both sides"),
        (_, Some(true)) => tr("Restored as it was last saved"),
        (_, Some(false)) => tr("Restored, but later changes are missing"),
        (_, None) => tr("Restored; whether later changes are missing is not known"),
    }
}

/// What the repair will do.
fn plan_text(ui: &mut egui::Ui, plan: &Plan) {
    ui.label(tr_fmt!("The repair takes the damaged files from the backup of {} and makes the changes kept in the history after it again:", plan.backup));
    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
        for f in &plan.files {
            let text = format!("{}: {}", f.file, outcome(f));
            if restored(f) == Some(false) {
                ui.colored_label(crate::style::error(), text);
            } else {
                ui.label(text);
            }
            ui.label(RichText::new(&f.damage).weak());
        }
    });
    for note in &plan.notes {
        ui.label(note);
    }
    if plan.files.iter().any(|f| f.source == Source::Lost) {
        ui.label(tr("What cannot be recovered is missing from the project afterwards; what is left of it stays in the copies."));
    }
    ui.label(tr("Every file the repair changes is copied beside the project folder first. All other files stay as they are."));
}

impl App {
    /// The project folder of the manifest `name` did not open (`error`, told already): looks
    /// beside the window whether it can be repaired and then asks. A folder that fails while
    /// another one is asked about has its turn after it.
    pub(super) fn offer_repair(&mut self, ctx: &egui::Context, name: String, error: String, then: &AfterReading) {
        if !openecraft_ui::io::has_file_system() || !openecraft_core::store::layout::is_manifest(Path::new(&name)) {
            return;
        }
        let then = match then {
            AfterReading::Loaded { new_window: true, .. } => Then::NewWindow,
            AfterReading::Loaded { target, .. } => Then::Replace { target: *target },
            AfterReading::Reopened { unsaved } => Then::Reopened { unsaved: *unsaved, state: self.session_of(MAIN).map_or(0, |s| s.history.state()) },
        };
        // Tried again meanwhile: what is known of it is old.
        self.repairs.retain(|r| r.name != name || r.asks());
        if !self.repairs.iter().any(|r| r.name == name) {
            let step = self.plan_repair(ctx, &name);
            self.repairs.push(Repair { name, error, then, step });
        }
    }

    /// Another project replaced the main one, the copy of the last session: a repaired folder of
    /// that session opens beside it.
    pub(super) fn forget_reopened_repair(&mut self) {
        for r in self.repairs.iter_mut().filter(|r| matches!(r.then, Then::Reopened { .. })) {
            r.then = Then::NewWindow;
        }
    }

    /// Plans the repair of the folder of `name` beside the window, unless this editor has it open.
    fn plan_repair(&self, ctx: &egui::Context, name: &str) -> Step {
        if let Some(why) = self.open_here(name) {
            return Step::Blocked(why);
        }
        let path = PathBuf::from(name);
        Step::Planning(Job::start(tr("Reading the project folder").to_string(), ctx, move || path.is_file().then(|| repair::plan(&path).map_err(coded))))
    }

    /// Tells that a project window of this editor has the folder of `name` open, if one has.
    fn open_here(&self, name: &str) -> Option<String> {
        self.project_with_folder(name, None).map(|_| tr("This editor has the project open: close it, then try again").to_string())
    }

    /// Whether a question about unsaved changes, the file format or the place of a project is open.
    pub(super) fn project_asked(&self) -> bool {
        self.discard.pending().is_some() || self.upgrade.pending().is_some() || !self.raised.is_empty() || !self.replaces.is_empty()
    }

    /// Whether the copy of the last session can go on in its folder once everything in that is
    /// restored: as at every start, with its unsaved changes, or untouched, when the folder takes
    /// its place. A copy edited since that had none may be older than the folder: written into it, it
    /// would take back what others changed there.
    fn copy_goes_on(&self, unsaved: bool, state: u64) -> bool {
        self.session_of(MAIN).is_some_and(|s| s.file_name.is_none() && (unsaved || s.history.state() == state))
    }

    /// Goes on with the repair planned or made beside the window. A question about the project it
    /// would open over is answered first.
    pub(super) fn poll_repair(&mut self, ctx: &egui::Context) {
        if self.project_asked() {
            return;
        }
        let Some(r) = self.repairs.first_mut() else { return };
        match &r.step {
            Step::Planning(job) => {
                let Some(planned) = job.take() else { return };
                match planned.unwrap_or_else(|e| Some(Err((ErrorKind::Failed, e)))) {
                    Some(Ok(plan)) => r.step = Step::Ask(plan),
                    Some(Err((ErrorKind::Locked, e))) => r.step = Step::Blocked(e),
                    // The message that the folder did not open says it all: a newer format, no folder.
                    Some(Err((ErrorKind::NeedsUpgrade, _))) | None => drop(self.repairs.remove(0)),
                    Some(Err((_, e))) => {
                        let r = self.repairs.remove(0);
                        self.notify_failure(ctx, tr_fmt!("{} cannot be repaired from its backup.", io::short_name(&r.name)), e);
                    }
                }
            }
            Step::Applying { job, complete } => {
                let (Some(applied), complete) = (job.take(), *complete) else { return };
                match applied.unwrap_or_else(|e| Err((ErrorKind::Failed, e))) {
                    Ok(kept) => {
                        let Repair { name, then, .. } = self.repairs.remove(0);
                        self.notify_ok(ctx, tr_fmt!("{} was repaired. The files as they were: {}", io::short_name(&name), openecraft_core::fsys::display_path(&kept)));
                        self.open_repaired(ctx, name, then, complete);
                    }
                    Err((ErrorKind::Locked, e)) => r.step = Step::Blocked(e),
                    Err((_, e)) => {
                        let r = self.repairs.remove(0);
                        self.notify_failure(ctx, tr_fmt!("{} could not be repaired.", io::short_name(&r.name)), e);
                    }
                }
            }
            Step::Ask(_) | Step::Blocked(_) => {}
        }
    }

    /// Opens the repaired project where it was asked for; unsaved changes of the project it
    /// replaces are asked about. The copy of the last session goes on in the folder, with its
    /// unsaved changes, when the repair brought everything back (`complete`) and it can
    /// ([`App::copy_goes_on`]); otherwise it stays open beside the repaired project.
    fn open_repaired(&mut self, ctx: &egui::Context, name: String, then: Then, complete: bool) {
        match then {
            Then::Reopened { unsaved, state } if complete && self.copy_goes_on(unsaved, state) => {
                self.bring_to_front(MAIN);
                self.session.file_name = Some(name.clone());
                self.reopen_folder(ctx, name, unsaved);
            }
            Then::Replace { target } if target.is_none_or(|p| self.session_of(p).is_some()) => {
                if let Some(p) = target {
                    self.bring_to_front(p);
                }
                self.request_replace(ctx, Replace::Path(name));
            }
            Then::NewWindow | Then::Reopened { .. } | Then::Replace { .. } => {
                if let Err(e) = self.io.open_path(&name, Purpose::ProjectInWindow) {
                    self.notify_failure(ctx, tr_fmt!("{} could not be opened as an OpenECraft project.", io::short_name(&name)), e);
                }
            }
        }
    }

    /// The question about the repair of a project folder that did not open. Cancel leaves the
    /// folder as it is.
    pub(super) fn repair_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.repairs.first().filter(|r| r.asks()) else { return };
        let beside = matches!(r.then, Then::Reopened { unsaved, state } if !self.copy_goes_on(unsaved, state));
        let (mut go, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::unique("repair_project_folder")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.heading(tr("Repair project folder"));
            ui.label(RichText::new(&r.name).weak());
            ui.label(&r.error);
            ui.add_space(8.0);
            let button = match &r.step {
                Step::Ask(plan) => {
                    plan_text(ui, plan);
                    if beside || matches!(r.then, Then::Reopened { .. }) && !complete(plan) {
                        ui.label(tr("The copy of the last session may hold changes the repaired folder lacks: it stays open, and the repaired project opens in a window of its own."));
                    }
                    tr("Repair project folder")
                }
                Step::Blocked(why) => {
                    ui.label(why);
                    tr("Try again")
                }
                Step::Planning(_) | Step::Applying { .. } => {
                    ui.label(tr("Repairing the project folder"));
                    ui.add(egui::ProgressBar::new(0.0).animate(true));
                    return;
                }
            };
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                go = ui.button(button).clicked();
                cancel = ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        if cancel {
            self.repairs.remove(0);
        } else if go {
            self.agree_repair(ctx);
        }
    }

    /// The button of the question: makes the repair shown, or plans it again for a folder
    /// that was open somewhere.
    fn agree_repair(&mut self, ctx: &egui::Context) {
        let Some(r) = self.repairs.first() else { return };
        let step = match &r.step {
            Step::Ask(plan) => match self.open_here(&r.name) {
                Some(why) => Step::Blocked(why),
                None => {
                    let (plan, complete) = (plan.clone(), complete(plan));
                    Step::Applying { job: Job::start(tr("Repairing the project folder").to_string(), ctx, move || plan.apply().map_err(coded)), complete }
                }
            },
            Step::Blocked(_) => self.plan_repair(ctx, &r.name),
            Step::Planning(_) | Step::Applying { .. } => return,
        };
        self.repairs[0].step = step;
    }
}

#[cfg(test)]
mod tests;
