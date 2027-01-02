use openecraft_i18n::tr_fmt;
use super::App;
use openecraft_core::tables::TableKind;
pub(crate) use openecraft_panes::app::tables_ui::*;

impl App {
    /// Applies a CSV or Excel file to the table it was exported from; asks first when working sections keep some of its
    /// cells as they are.
    pub(super) fn import_table(&mut self, ctx: &egui::Context, kind: TableKind, bytes: &[u8]) {
        let bytes = bytes.to_vec();
        self.when_analysed_edit(ctx, "", Vec::new(), move |app, ctx| {
            let sections = app.sections();
            match import_kept(&mut app.session, &app.plugins, kind, &bytes, &sections) {
                Some(kept) => app.import_kept = Some(((app.current, kind), bytes, kept)),
                None => app.import_open_cells(ctx, kind, &bytes),
            }
        });
    }

    /// Reads the file into the table without the cells working sections keep. The analysis is there.
    fn import_open_cells(&mut self, ctx: &egui::Context, kind: TableKind, bytes: &[u8]) {
        let sections = self.sections();
        match import_csv(&mut self.session, &self.plugins, kind, bytes, &sections) {
            Ok(done) => {
                let n = done.changed;
                let text = match (done.created.is_empty(), done.problems.is_empty()) {
                    (true, true) => tr_fmt!("{} cells changed", n),
                    (true, false) => tr_fmt!("{} cells changed, {} problems: {}", n, done.problems.len(), done.problems.join("; ")),
                    (false, true) => tr_fmt!("{} cells changed, new: {}", n, done.created.join(", ")),
                    (false, false) => tr_fmt!("{} cells changed, new: {}, {} problems: {}", n, done.created.join(", "), done.problems.len(), done.problems.join("; ")),
                };
                self.notify(ctx, text)
            }
            Err(e) => self.notify_error(ctx, tr_fmt!("Table import failed: {}", e)),
        }
    }

    /// The question of [`App::import_table`].
    pub(super) fn import_kept_window(&mut self, ctx: &egui::Context) {
        let Some((_, _, kept)) = &self.import_kept else { return };
        let Some(import) = import_question(ctx, kept) else { return };
        let Some(((project, kind), bytes, _)) = self.import_kept.take().filter(|_| import) else { return };
        // Another project may have come to the front since the file was read.
        if self.session_of(project).is_some() {
            self.with_project(project, |app| app.when_analysed_edit(ctx, "", Vec::new(), move |app, ctx| app.import_open_cells(ctx, kind, &bytes)));
        }
    }
}

#[cfg(test)]
mod tests;
