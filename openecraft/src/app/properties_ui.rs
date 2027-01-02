use openecraft_i18n::{tr, tr_fmt};
use super::after_files::Need;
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
            Action::Show(object) => match uses::place(&self.session.prj, &object) {
                Some((page, id)) => self.goto(page, id),
                None => {
                    let text = tr_fmt!("{} has no place on a page", object.title(&self.session.prj));
                    self.notify(ctx, text);
                }
            },
        }
    }

    pub(super) fn import_property_library(&mut self, ctx: &egui::Context, text: &str) {
        match Library::from_json(text) {
            // The project's newer revisions are found in the history of its folder.
            Ok(lib) => self.after_files(ctx, Need::Import, move |app, ctx| match properties_step(&mut app.session, &app.plugins, &mut app.properties_ui, Step::Import(Box::new(lib))) {
                Ok(notice) => notice.into_iter().for_each(|n| app.notify(ctx, n)),
                Err(e) => app.notify_error(ctx, e),
            }),
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
