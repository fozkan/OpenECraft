//! Project › Maintenance: compress the project and drop resolved check messages, through
//! the commands `compress_project`, `remove_unused_library_items` and `remove_resolved_state`, each one undo step, and rewrite
//! the files of the project folder in a job beside the window. That changes no value of the
//! project: it is no undo step and the steps before stay; the copy of the folder is the way back.

use super::App;
use crate::jobs::Job;
use egui::RichText;
use openecraft_core::maintenance::{self, Opts, Plan};
use openecraft_core::unused_items;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_panes::app::files::{Done, Reorganized};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The open window: what to remove and what that is.
pub struct Maintenance {
    opts: Opts,
    plan: Plan,
    /// The state of the history the plan was made for: an undo or another change makes it again.
    state: u64,
    /// The folder is of an older format, which a reorganisation raises (read from the disk with the plan).
    raises: bool,
    /// The library items nothing refers to, once they were searched; an edit takes the list away.
    library: Option<Unused>,
    /// What the last reorganisation did.
    reorganized: Option<String>,
}

/// The library items nothing refers to.
struct Unused {
    /// Of all kinds, for the list.
    all: unused_items::Plan,
    /// The kinds left out.
    off: BTreeSet<&'static str>,
    /// Without the kinds left out: what they name stays too.
    plan: unused_items::Plan,
}

impl Unused {
    fn of(prj: &openecraft_core::model::Project) -> Result<Unused, String> {
        let all = unused_items::plan(prj, &|_| true)?;
        Ok(Unused { plan: all.clone(), all, off: BTreeSet::new() })
    }

    /// Leaves `kind` out or takes it in again.
    fn toggle(&mut self, prj: &openecraft_core::model::Project, kind: &'static str) -> Result<(), String> {
        if !self.off.remove(kind) {
            self.off.insert(kind);
        }
        self.plan = unused_items::plan(prj, &|k| !self.off.contains(k))?;
        Ok(())
    }

    /// The arguments of `remove_unused_library_items` that remove what is listed.
    fn args(&self) -> Value {
        let kinds: Vec<&str> = unused_items::JUDGED.into_iter().filter(|k| !self.off.contains(k)).collect();
        json!({ "dry_run": false, "kinds": kinds.join(",") })
    }
}

/// Names one below the other, at most 30.
fn listed(names: &[String]) -> String {
    let mut text = names.iter().take(30).map(String::as_str).collect::<Vec<_>>().join("\n");
    if names.len() > 30 {
        text.push_str("\n…");
    }
    text
}

/// The list of the unused items; gives the kind whose box was clicked and whether they are to be removed.
fn unused_list(ui: &mut egui::Ui, u: &Unused) -> (Option<&'static str>, bool) {
    let mut toggled = None;
    if u.all.count() == 0 {
        ui.label(tr("Every library item that can be judged is used."));
    }
    for (kind, names) in &u.all.remove {
        let mut on = !u.off.contains(kind);
        // How many go with the other kinds as they are ticked.
        let n = if on { u.plan.remove.get(kind).map_or(0, Vec::len) } else { names.len() };
        if ui.checkbox(&mut on, format!("{} ({n})", unused_items::title(kind))).on_hover_text(listed(names)).changed() {
            toggled = Some(*kind);
        }
    }
    let all = |names: Vec<(&str, &Vec<String>)>| names.iter().flat_map(|(kind, keys)| keys.iter().map(|k| format!("{}: {k}", unused_items::title(kind)))).collect::<Vec<_>>();
    let kept = all(u.all.kept.iter().map(|(k, v)| (*k, v)).collect());
    if !kept.is_empty() {
        ui.label(RichText::new(tr_fmt!("{} stay because a revision shows them", kept.len())).weak()).on_hover_text(listed(&kept));
    }
    let unjudged = all(u.all.unjudged.iter().map(|((k, _), v)| (*k, v)).collect());
    if !unjudged.is_empty() {
        ui.label(RichText::new(tr_fmt!("{} stay because their use cannot be judged", unjudged.len())).weak())
            .on_hover_text(format!("{}\n\n{}", tr("Nothing in the project refers to these items, but they are used by hand or take the place of a built-in item."), listed(&unjudged)));
    }
    let remove = u.all.count() > 0 && ui.add_enabled(u.plan.count() > 0, egui::Button::new(tr_fmt!("Remove {} library items", u.plan.count()))).clicked();
    (toggled, remove)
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
        self.maintenance = Some(Maintenance { plan: maintenance::plan(&self.session.prj, &Opts::default()), opts, state: self.session.history.state(), raises: self.raises_folder(), library: None, reorganized: None });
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
            m.library = None;
            m.state = state;
        }
        let held = self.session.files_held();
        let folder = self.session.saves_per_operation() && !self.session.on_own_file_system();
        let Some(m) = &mut self.maintenance else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Project maintenance"), "project_maintenance", None);
        let mut open = !esc;
        let (mut compress, mut resolved, mut reorganize) = (false, false, false);
        let (mut find, mut toggled, mut unused) = (false, None, false);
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
            find = ui.button(tr("Find unused library items")).on_hover_text(tr("Lists the symbols, title blocks, plot frames, layers, schemes and other library items of the project that nothing in it refers to")).clicked();
            if let Some(u) = &m.library {
                (toggled, unused) = unused_list(ui, u);
            }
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
        let unused_args = m.library.as_ref().map(Unused::args).filter(|_| unused);
        let searched = if find {
            Unused::of(&self.session.prj).map(|u| m.library = Some(u))
        } else if let (Some(kind), Some(u)) = (toggled, &mut m.library) {
            u.toggle(&self.session.prj, kind)
        } else {
            Ok(())
        };
        if let Err(e) = searched {
            self.notify_error(ctx, e);
            return;
        }
        if let Some(args) = unused_args {
            match super::plugins_ui::run_named(&mut self.session, &self.plugins, "remove_unused_library_items", args) {
                Ok(v) => self.notify(ctx, tr_fmt!("{} library items removed", v["removed"].as_object().map_or(0, |kinds| kinds.values().filter_map(Value::as_array).map(Vec::len).sum()))),
                Err(e) => self.notify_error(ctx, e),
            }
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
