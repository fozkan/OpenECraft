//! Project › Maintenance: compress the project and drop resolved check messages, through
//! the commands `compress_project` and `remove_resolved_state`, each one undo step, and rewrite
//! the files of the project folder in a job beside the window. That changes no value of the
//! project: it is no undo step and the steps before stay; the copy of the folder is the way back.

use super::App;
use crate::jobs::Job;
use egui::RichText;
use openecraft_core::maintenance::{self, Opts, Plan};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_panes::app::files::{Done, Reorganized};
use serde_json::{json, Value};

/// The open window: what to remove and what that is.
pub struct Maintenance {
    opts: Opts,
    plan: Plan,
    /// The state of the history the plan was made for: an undo or another change makes it again.
    state: u64,
    /// The folder is of an older format, which a reorganisation raises (read from the disk with the plan).
    raises: bool,
    /// What the last reorganisation did.
    reorganized: Option<String>,
}

/// What a reorganisation did, in a sentence.
fn told(done: &Reorganized) -> String {
    let copy = done.backup.display();
    if done.passed {
        tr_fmt!("Project folder reorganised: {} files written or removed. The folder as it was: {}", done.changed, copy)
    } else {
        tr_fmt!("Project folder reorganised: {} files written or removed. The data check found {} problems. The folder as it was: {}", done.changed, done.findings, copy)
    }
}

/// The arguments of `compress_project` that remove what `opts` names.
fn compress_args(opts: &Opts) -> Value {
    json!({ "dry_run": false, "parts": opts.parts, "structure": opts.structure, "translations": opts.translations, "schemes": opts.schemes, "unknown": opts.unknown })
}

impl App {
    pub(super) fn open_maintenance(&mut self) {
        // Values of a newer version are only removed when asked for.
        let opts = Opts { unknown: false, ..Opts::default() };
        self.maintenance = Some(Maintenance { plan: maintenance::plan(&self.session.prj, &Opts::default()), opts, state: self.session.history.state(), raises: self.raises_folder(), reorganized: None });
    }

    /// Whether the project is in a folder of an older file format.
    fn raises_folder(&self) -> bool {
        self.session.saves_per_operation() && self.session.raised_from().is_some()
    }

    /// Rewrites the files of the project folder beside the window; edits go on meanwhile.
    fn start_reorganize(&mut self, ctx: &egui::Context) {
        // The button says that older versions cannot open the folder afterwards.
        if self.session.raised_from().is_some() {
            self.session.agree_raise();
        }
        let hold = match self.session.hold_files() {
            Ok(hold) => hold,
            Err(e) => return self.notify_error(ctx, e),
        };
        self.jobs.push(Job::start(tr("Reorganising the project folder").into(), ctx, move || {
            Done::Reorganized(hold.reorganize().map(|(backup, saved, loaded)| {
                let check = openecraft_core::verify::verify_data(&loaded.project);
                Reorganized { backup, changed: saved.changed, findings: check.findings.len(), passed: check.passed() }
            }))
        }));
    }

    /// The job of [`App::start_reorganize`] ended.
    pub(super) fn reorganized(&mut self, ctx: &egui::Context, done: Result<Reorganized, String>) {
        let text = match &done {
            Ok(done) => told(done),
            Err(e) => return self.notify_error(ctx, tr_fmt!("The project folder could not be reorganised: {}", e)),
        };
        if let Some(m) = &mut self.maintenance {
            m.reorganized = Some(text.clone());
            m.raises = false;
        }
        if done.is_ok_and(|d| d.passed) { self.notify_ok(ctx, text) } else { self.notify_warning(ctx, text) }
    }

    pub(super) fn maintenance_window(&mut self, ctx: &egui::Context) {
        // The counts show every kind, also those left out, of the project as it is now.
        let state = self.session.history.state();
        if self.maintenance.as_ref().is_some_and(|m| m.state != state) {
            let raises = self.raises_folder();
            let Some(m) = &mut self.maintenance else { return };
            m.plan = maintenance::plan(&self.session.prj, &Opts::default());
            m.raises = raises;
            m.state = state;
        }
        let held = self.session.files_held();
        let folder = self.session.saves_per_operation() && !self.session.on_own_file_system();
        let Some(m) = &mut self.maintenance else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Project maintenance"), "project_maintenance", None);
        let mut open = !esc;
        let (mut compress, mut resolved, mut reorganize) = (false, false, false);
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            let r = &m.plan.remove;
            ui.checkbox(&mut m.opts.parts, tr_fmt!("Parts nothing in the project names ({})", r.parts.len()));
            ui.checkbox(&mut m.opts.structure, tr_fmt!("Structure identifiers nothing uses ({})", r.structure.len()));
            ui.checkbox(&mut m.opts.translations, tr_fmt!("Translations of texts that are gone ({})", r.translations.len()));
            ui.checkbox(&mut m.opts.schemes, tr_fmt!("Property arrangements nothing uses ({})", r.schemes.len()));
            ui.checkbox(&mut m.opts.unknown, tr_fmt!("Property values no definition explains ({})", m.plan.unknown));
            let k = &m.plan.kept;
            let kept = k.parts.len() + k.structure.len() + k.translations.len() + k.schemes.len();
            if kept > 0 {
                ui.label(RichText::new(tr_fmt!("{} stay because a revision shows them", kept)).weak());
            }
            let o = &m.opts;
            let any = [(o.parts, r.parts.len()), (o.structure, r.structure.len()), (o.translations, r.translations.len()), (o.schemes, r.schemes.len()), (o.unknown, m.plan.unknown)].iter().any(|&(on, n)| on && n > 0);
            compress = ui.add_enabled(any, egui::Button::new(tr("Compress project"))).clicked();
            ui.separator();
            resolved = ui.button(tr("Remove resolved check messages")).on_hover_text(tr("Drops the accepted check messages that no finding matches any more")).clicked();
            ui.separator();
            ui.horizontal(|ui| {
                reorganize = ui
                    .add_enabled(folder && !held, egui::Button::new(tr("Reorganise project folder")))
                    .on_hover_text(tr("Keeps a copy of the folder beside it, writes every file again in the current layout, removes files of pages and records the project no longer has and checks the data. The project itself and the undo steps stay as they are."))
                    .on_disabled_hover_text(if held { tr("The project folder is being reorganised") } else { tr("Only a project saved in a project folder on this computer can be reorganised") })
                    .clicked();
                if held {
                    ui.spinner();
                }
            });
            if m.raises {
                ui.label(tr("Older versions of OpenECraft cannot open the folder afterwards."));
            }
            if let Some(done) = &m.reorganized {
                ui.label(done);
            }
        });
        let args = compress_args(&m.opts);
        if !open {
            self.maintenance = None;
            return;
        }
        if reorganize {
            self.start_reorganize(ctx);
            return;
        }
        let result = if compress {
            Some(super::plugins_ui::run_named(&mut self.session, &self.plugins, "compress_project", args))
        } else if resolved {
            Some(super::plugins_ui::run_named(&mut self.session, &self.plugins, "remove_resolved_state", json!({})))
        } else {
            None
        };
        match result {
            Some(Ok(v)) if resolved => self.notify(ctx, tr_fmt!("{} resolved check messages removed", v["removed"].as_array().map_or(0, Vec::len))),
            Some(Ok(_)) => self.notify(ctx, tr("Project compressed")),
            Some(Err(e)) => self.notify_error(ctx, e),
            None => {}
        }
        if let (true, Some(m)) = (compress || resolved, &mut self.maintenance) {
            m.plan = maintenance::plan(&self.session.prj, &Opts::default());
            m.state = self.session.history.state();
        }
    }
}

#[cfg(test)]
mod tests;
