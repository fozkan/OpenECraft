use openecraft_i18n::tr;
use super::App;
use crate::io::Purpose;
use openecraft_core::properties::Library;
pub(crate) use openecraft_panes::app::properties_ui::*;

impl App {
    /// Runs what the Property database pane asks for.
    pub(super) fn property_db_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Import => self.io.open(ctx, Purpose::PropertyLibrary),
            Action::Export => {
                // The values set for this project stay with it, out of the shared file.
                let json = openecraft_core::props::library_for_export(&self.session.prj).to_json();
                self.export(ctx, "properties.json".into(), (tr("OpenECraft property library"), "json"), json);
            }
            Action::EditFormat(key) => self.open_format(&key),
            Action::FormatDraft => self.open_format_of_draft(),
        }
    }

    pub(super) fn import_property_library(&mut self, ctx: &egui::Context, text: &str) {
        match Library::from_json(text) {
            Ok(lib) => match properties_step(&mut self.session, &self.plugins, &mut self.properties_ui, Step::Import(Box::new(lib))) {
                Ok(notice) => notice.into_iter().for_each(|n| self.notify(ctx, n)),
                Err(e) => self.notify_error(ctx, e),
            },
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
