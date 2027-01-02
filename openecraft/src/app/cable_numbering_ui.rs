//! The window of the Number cables dialog.

use super::App;
use openecraft_i18n::tr;
pub(crate) use openecraft_panes::app::cable_numbering_ui::*;

impl App {
    pub(super) fn cable_numbering_window(&mut self, ctx: &egui::Context) {
        if !self.cable_numbering.show {
            return;
        }
        let (window, esc) = self.dialogs.window(ctx, tr("Number cables"), "number_cables", None);
        let mut open = !esc;
        let can = self.plugins.command("number_cables").is_some();
        let mut out = CableNumberingOut::default();
        window.open(&mut open).resizable(true).default_width(420.0).show(ctx, |ui| {
            out = self.cable_numbering.ui(ui, &self.session, can);
        });
        if let Some(args) = out.args {
            self.named_step(ctx, "number_cables", args);
        }
        self.cable_numbering.show = open && !out.close;
    }
}
