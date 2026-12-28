use super::App;
pub(crate) use openecraft_panes::app::harness_ui::*;

impl App {
    /// The files the harness pane asked for, from the analysis of the project as it is now.
    pub(super) fn harness_outputs(&mut self, ctx: &egui::Context, out: &mut HarnessOut) {
        let Some(tag) = out.nailboard.take() else { return };
        self.when_analysed(ctx, format!("nailboard {tag}"), Vec::new(), move |app, ctx| {
            app.session.analysis_now(&app.plugins);
            if let Some(nb) = openecraft_core::nailboard::layout(&app.session.prj, &app.session.analysis, &tag) {
                let name = format!("nailboard_{}.svg", nb.tag.trim_start_matches(['-', '=', '+']).replace(['/', '\\', ' '], "_"));
                app.export(ctx, name, ("SVG", "svg"), openecraft_core::nailboard::svg(&nb));
            }
        });
    }
}

#[cfg(test)]
mod tests;
