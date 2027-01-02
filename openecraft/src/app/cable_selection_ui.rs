//! The window of the Select cable parts dialog.

use super::App;
use openecraft_i18n::tr;
pub(crate) use openecraft_panes::app::cable_selection_ui::*;

impl App {
    pub(super) fn cable_selection_window(&mut self, ctx: &egui::Context) {
        if !self.cable_selection.show {
            return;
        }
        let (window, esc) = self.dialogs.window(ctx, tr("Select cable parts"), "select_cable_parts", None);
        let mut open = !esc;
        let can = self.plugins.command("select_cable_parts").is_some();
        let mut out = CablePartOut::default();
        window.open(&mut open).resizable(true).default_width(560.0).show(ctx, |ui| {
            out = self.cable_selection.ui(ui, &self.session, &self.parts_db, can);
        });
        if let Some((name, args)) = out.command {
            self.named_step(ctx, name, args);
        }
        if let Some(Err(e)) = out.settings.map(|set| choose_from(&mut self.session, &self.parts_db, set)) {
            self.notify_error(ctx, e);
        }
        self.cable_selection.show = open && !out.close;
    }
}

/// One undo step: the settings of the selection, with the parts new in its list.
fn choose_from(session: &mut crate::session::Session, db: &openecraft_core::parts::PartsDb, set: openecraft_core::model::cable_selection::CableSelection) -> Result<(), String> {
    super::edit_step(session, "cable_selection", |prj| {
        set_selection(prj, db, set.clone());
        Ok(())
    })
}

#[cfg(test)]
mod tests;
