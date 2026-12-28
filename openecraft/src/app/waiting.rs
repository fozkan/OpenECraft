//! Commands that print, export or generate from the analysis or its report tables: they wait for the workers
//! that make them instead of holding up the window (roadmap 1.3).

use super::App;
use openecraft_core::model::ReportId;

/// What a command does once it need not wait.
type Run = Box<dyn FnOnce(&mut App, &egui::Context)>;

/// A command that waits for the analysis of its project ([`App::when_analysed`]).
pub(super) struct Waiting {
    project: u32,
    /// What it does: the same one again, clicked while it waits, is not run twice. Empty: always run.
    key: String,
    reports: Vec<ReportId>,
    run: Run,
}

impl App {
    /// Runs `run` once the analysis of the project in `session` is of the project as it is now and the tables of
    /// `reports` are made: at once when they are (and without threads, where `run` builds what it needs), otherwise at the
    /// start of the frame that has them. An edit meanwhile makes it wait for the analysis of the edited project,
    /// so `run` addresses pages and blocks by id or name, not by place. Another project in place of this one drops it.
    pub(super) fn when_analysed(&mut self, ctx: &egui::Context, key: impl Into<String>, reports: Vec<ReportId>, run: impl FnOnce(&mut App, &egui::Context) + 'static) {
        if self.session.reports_ready(&reports) {
            return run(self, ctx);
        }
        let (project, key) = (self.current, key.into());
        if key.is_empty() || !self.waiting.iter().any(|w| w.project == project && w.key == key) {
            self.waiting.push(Waiting { project, key, reports, run: Box::new(run) });
        }
        ctx.request_repaint();
    }

    /// [`App::when_analysed`] for a command that edits the project: what is typed but not committed yet is a step of its
    /// own, committed first.
    pub(super) fn when_analysed_edit(&mut self, ctx: &egui::Context, key: impl Into<String>, reports: Vec<ReportId>, run: impl FnOnce(&mut App, &egui::Context) + 'static) {
        if self.session.has_open_ops() {
            self.session.commit(true);
        }
        self.when_analysed(ctx, key, reports, run);
    }

    /// Runs the waiting commands whose analysis and tables are there, in the order they were given. Before the
    /// frame refreshes the session: what they change is analysed before a pane reads it. `windows_were_busy`: an edit
    /// may go on in a window of a pane.
    pub(super) fn run_waiting(&mut self, ctx: &egui::Context, windows_were_busy: bool) {
        for w in std::mem::take(&mut self.waiting) {
            if self.session_of(w.project).is_none() {
                continue;
            }
            let left = self.with_project(w.project, |app| {
                // A gesture ends on the page it was started on: `run` may insert pages before it.
                if app.editor.busy() || app.panel_ui.busy() {
                    return Some(w);
                }
                // An edit going on ends first; one left open is committed, since `run` may edit too.
                if app.session.has_open_ops() {
                    if windows_were_busy || app.input_busy(ctx) {
                        return Some(w);
                    }
                    app.session.commit(true);
                }
                app.checks_beside(ctx);
                // A project in a window of its own is analysed only while a pane of it is drawn.
                app.session.refresh_analysis(&app.plugins);
                if !app.session.reports_ready(&w.reports) {
                    return Some(w);
                }
                (w.run)(app, ctx);
                None
            });
            self.waiting.extend(left);
        }
    }

    /// Drops the waiting commands of `key`: what they were given is no longer wanted.
    pub(super) fn forget_waiting(&mut self, key: &str) {
        self.waiting.retain(|w| w.key != key);
    }

    /// Drops the commands that wait for the project in `session`: another one takes its place.
    pub(super) fn drop_waiting(&mut self) {
        let current = self.current;
        self.waiting.retain(|w| w.project != current);
    }
}

#[cfg(test)]
mod tests;
