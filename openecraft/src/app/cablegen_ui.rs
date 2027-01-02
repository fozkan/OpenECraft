//! The window of the Generate cables dialog.

use super::App;
use openecraft_i18n::tr;
pub(crate) use openecraft_panes::app::cablegen_ui::*;

impl App {
    /// Opens the dialog, for the devices selected when there are any.
    pub(super) fn open_cable_generation(&mut self) {
        self.cable_gen.show = true;
        self.cable_gen.range = if selected_devices(&self.session, &self.editor.selection).is_empty() { Range::Project } else { Range::Selection };
    }

    pub(super) fn cable_generation_window(&mut self, ctx: &egui::Context) {
        if !self.cable_gen.show {
            return;
        }
        let (window, esc) = self.dialogs.window(ctx, tr("Generate cables"), "generate_cables", None);
        let mut open = !esc;
        let selected = selected_devices(&self.session, &self.editor.selection);
        let can = self.plugins.command("generate_lines").is_some();
        let mut out = CableGenOut::default();
        window.open(&mut open).resizable(true).default_width(560.0).show(ctx, |ui| {
            out = self.cable_gen.ui(ui, &self.session, &selected, can);
        });
        if let Some((name, args)) = out.command {
            self.named_step(ctx, name, args);
        }
        self.cable_gen.show = open && !out.close;
    }
}

#[cfg(test)]
mod tests;
