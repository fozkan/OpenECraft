use openecraft_i18n::tr_fmt;
use super::App;
use crate::io;
use openecraft_core::report_blocks::{self};
pub(crate) use openecraft_panes::app::report_blocks_ui::*;

impl App {
    /// Generates the pages of block `i` once the analysis and the table of its report are there.
    pub(super) fn request_report_block(&mut self, ctx: &egui::Context, i: usize) {
        self.request_on_block(ctx, i, "report_block", |app, i| app.generate_report_block(i).map(Some));
    }

    /// Runs the command `what` on block `i` once the analysis and the table of its report are there, and shows its message
    /// or why it was refused.
    pub(super) fn request_on_block(&mut self, ctx: &egui::Context, i: usize, what: &str, run: impl FnOnce(&mut App, usize) -> Result<Option<String>, String> + 'static) {
        let Some((name, kind)) = self.session.prj.report_blocks.get(i).map(|b| (b.name.clone(), b.kind)) else { return };
        self.when_analysed_edit(ctx, format!("{what} {name}"), vec![kind], move |app, ctx| {
            let i = app.session.prj.report_blocks.iter().position(|b| b.name == name);
            match i.map_or_else(|| Err(tr_fmt!("No report block {}", name)), |i| run(app, i)) {
                Ok(Some(msg)) => app.notify(ctx, msg),
                Ok(None) => {}
                Err(e) => app.notify_error(ctx, e),
            }
        });
    }

    /// Generates the pages of the report blocks at and below `level` once the analysis and their tables are there.
    pub(super) fn request_report_level(&mut self, ctx: &egui::Context, level: LevelBlocks) {
        let reports = self.session.prj.report_blocks.iter().filter(|b| level.names.contains(&b.name)).map(|b| b.kind).collect();
        self.when_analysed_edit(ctx, format!("report_level {}", level.designation), reports, move |app, ctx| {
            let done = app.generate_report_level(&level);
            app.notify_result(ctx, done);
        });
    }

    pub(super) fn notify_result(&mut self, ctx: &egui::Context, done: Result<String, String>) {
        match done {
            Ok(msg) => self.notify(ctx, msg),
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Generates the pages of block `i` from the analysis of the project as it is now.
    pub(super) fn generate_report_block(&mut self, i: usize) -> Result<String, String> {
        self.on_report_block(i, generate_block).map(|(name, n)| tr_fmt!("Report block {}: {} pages generated", name, n))
    }

    /// Freezes block `i` with what its pages show now, or lets it follow its report again.
    pub(super) fn freeze_report_block(&mut self, i: usize, frozen: bool) -> Result<(), String> {
        self.on_report_block(i, |session, analysis, i, name| freeze_block(session, analysis, i, name, frozen)).map(drop)
    }

    /// Lets block `i` follow the project or not any more.
    pub(super) fn follow_report_block(&mut self, i: usize, auto: bool) -> Result<(), String> {
        self.on_report_block(i, |session, analysis, i, name| follow_block(session, analysis, i, name, auto)).map(drop)
    }

    /// Runs `f` on block `i` with the analysis of the project as it is now; gives the name of the block too.
    fn on_report_block<R>(&mut self, i: usize, f: impl FnOnce(&mut crate::session::Session, &openecraft_core::analysis::Analysis, usize, &str) -> Result<R, String>) -> Result<(String, R), String> {
        let Some(name) = self.session.prj.report_blocks.get(i).map(|b| b.name.clone()) else { return Err(tr_fmt!("No report block {}", i + 1)) };
        // Typing in the block settings still open is a step of its own, not part of the generation.
        if self.session.has_open_ops() {
            self.session.commit(true);
        }
        self.session.analysis_now(&self.plugins);
        // The analysis is only read; it is moved out while the session commits.
        let analysis = std::mem::take(&mut self.session.analysis);
        let result = f(&mut self.session, &analysis, i, &name);
        self.session.analysis = analysis;
        result.map(|r| (name, r))
    }

    /// Generates the pages of the report blocks at and below `level` from the analysis of the project as it is now.
    pub(super) fn generate_report_level(&mut self, level: &LevelBlocks) -> Result<String, String> {
        if self.session.has_open_ops() {
            self.session.commit(true);
        }
        self.session.analysis_now(&self.plugins);
        let analysis = std::mem::take(&mut self.session.analysis);
        let result = generate_level(&mut self.session, &analysis, level);
        self.session.analysis = analysis;
        self.session.page = self.session.page.min(self.session.prj.pages.len() - 1);
        result.map(|done| level_notice(&level.designation, &done))
    }

    /// Generates the pages of every report block once the analysis and their tables are there.
    pub(super) fn generate_report_blocks(&mut self, ctx: &egui::Context) {
        let reports = self.session.prj.report_blocks.iter().filter(|b| !b.frozen).map(|b| b.kind).collect();
        self.when_analysed_edit(ctx, "report_blocks", reports, |app, ctx| {
            app.session.analysis_now(&app.plugins);
            let done = generate_all(&mut app.session).map(|n| tr_fmt!("Report blocks updated: {} pages", n));
            app.notify_result(ctx, done);
            app.session.page = app.session.page.min(app.session.prj.pages.len() - 1);
        });
    }

    /// Writes the chosen report pages into the loaded project file.
    pub(super) fn output_reports(&mut self, ctx: &egui::Context, loaded: io::Loaded) {
        let pages = self.report_blocks_ui.pending_output.take().unwrap_or_else(|| report_blocks::report_pages(&self.session.prj, None));
        let reports = self.reports_on(&pages);
        let ids: Vec<u64> = pages.iter().filter_map(|&i| self.session.prj.pages.get(i)).map(|p| p.id).collect();
        self.when_analysed(ctx, "", reports, move |app, ctx| {
            app.session.analysis_now(&app.plugins);
            let pages: Vec<usize> = ids.iter().filter_map(|id| app.session.prj.pages.iter().position(|p| p.id == *id)).collect();
            let done = report_blocks::output_to_file(&app.session.prj, &app.session.analysis, &pages, &loaded.text())
                .and_then(|(json, n)| app.io.save_to(&loaded.name, &json).map(|_| n))
                .map(|n| tr_fmt!("{} report pages output to {}", n, io::short_name(&loaded.name)))
                .map_err(|e| tr_fmt!("Output failed: {}", e));
            app.notify_result(ctx, done);
        });
    }
}

#[cfg(test)]
mod tests;
