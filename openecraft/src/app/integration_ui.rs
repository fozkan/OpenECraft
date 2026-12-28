use super::App;
use openecraft_integration::integration::{self, Preview, CONNECTORS};
use crate::io::Purpose;
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;
pub(crate) use openecraft_panes::app::integration_ui::*;

/// The key of the command that takes the checked changes of the review over.
const APPLY: &str = "integration_apply";

impl App {
    pub(super) fn integration_action(&mut self, ctx: &egui::Context, a: Action) {
        let c = &CONNECTORS[self.integration_ui.connector.min(CONNECTORS.len() - 1)];
        match a {
            Action::Export => self.when_analysed_edit(ctx, format!("integration {}", c.id), Vec::new(), move |app, ctx| {
                let today = app.today();
                let text = match integration_step(&mut app.session, &app.plugins, Step::Export(c, today)) {
                    Ok(Done::Text(text)) => text,
                    Ok(_) => return,
                    Err(e) => return app.notify_error(ctx, e),
                };
                let name = format!("{}_{}.{}", app.session.prj.info.name, c.id, c.extension);
                let filter = match c.extension {
                    "csv" => "CSV",
                    "json" => "JSON",
                    _ => c.system.title(),
                };
                app.export(ctx, name, (filter, c.extension), text);
            }),
            Action::ExportExchange => self.when_analysed(ctx, "exchange", Vec::new(), |app, ctx| {
                app.session.analysis_now(&app.plugins);
                let text = integration::exchange(&app.session.prj, &app.session.analysis);
                app.export(ctx, format!("{}_exchange.json", app.session.prj.info.name), ("JSON", "json"), text);
            }),
            Action::Import => self.io.open(ctx, Purpose::Integration),
            Action::Apply => {
                let Some(imp) = &self.integration_ui.import else { return };
                let Ok(p) = &imp.preview else { return };
                let picked: Vec<_> = imp.checked.iter().filter_map(|&i| p.changes.get(i).cloned()).collect();
                let connector = &CONNECTORS[imp.connector];
                // Checked conflicts were chosen to overwrite the project's values.
                // Clicked again while it waits: what is checked now counts.
                self.forget_waiting(APPLY);
                self.when_analysed_edit(ctx, APPLY, Vec::new(), move |app, ctx| {
                    let today = app.today();
                    // The review stays when the step fails: the file, the mapping and the checked changes are not lost.
                    match integration_step(&mut app.session, &app.plugins, Step::Apply(connector, picked, today)) {
                        Ok(Done::Count(n)) => {
                            app.integration_ui.import = None;
                            app.notify(ctx, tr_fmt!("{} values taken over", n));
                        }
                        Ok(_) => app.integration_ui.import = None,
                        Err(e) => app.notify_error(ctx, e),
                    }
                });
            }
            Action::Discard => {
                self.forget_waiting(APPLY);
                self.integration_ui.import = None;
            }
            Action::AddProfile => {
                let name = self.integration_ui.new_profile.trim().to_string();
                match integration_step(&mut self.session, &self.plugins, Step::AddProfile(name.clone(), c.id)) {
                    Ok(_) => {
                        self.integration_ui.profile = name;
                        self.integration_ui.new_profile.clear();
                    }
                    Err(e) => self.notify_error(ctx, e),
                }
            }
            Action::RemoveProfile(i, name) => {
                if let Err(e) = integration_step(&mut self.session, &self.plugins, Step::RemoveProfile(i, name)) {
                    self.notify_error(ctx, e);
                }
            }
        }
    }

    /// Loaded file of another system: shown as import preview.
    /// Reviews a file of another system with the connector `id` (e.g. Vault items for plm).
    pub(super) fn integration_review(&mut self, id: &str, name: &str, text: String) {
        if let Some(i) = CONNECTORS.iter().position(|c| c.id == id) {
            if i != self.integration_ui.connector {
                self.integration_ui.connector = i;
                self.integration_ui.profile.clear();
            }
        }
        self.integration_text_loaded(name, text);
    }

    /// A file of another system was opened: files in a format of that system (a KiCad
    /// netlist, a FreeCAD document) are read by the connector first.
    pub(super) fn integration_file_loaded(&mut self, ctx: &egui::Context, name: &str, bytes: &[u8]) {
        let connector = self.integration_ui.connector.min(CONNECTORS.len() - 1);
        match integration::decode(&CONNECTORS[connector], bytes) {
            Ok(text) => self.integration_text_loaded(name, text),
            Err(e) => self.notify_error(ctx, tr_fmt!("Import failed: {}", e)),
        }
    }

    fn integration_text_loaded(&mut self, name: &str, text: String) {
        self.forget_waiting(APPLY);
        let ui_state = &mut self.integration_ui;
        let connector = ui_state.connector.min(CONNECTORS.len() - 1);
        let mapping = self.session.prj.integration.profile(&ui_state.profile).map(|p| p.mapping.clone()).unwrap_or_default();
        ui_state.import = Some(Import { connector, name: crate::io::short_name(name).to_string(), text, mapping, preview: Ok(Preview::default()), rev: u64::MAX, checked: BTreeSet::new() });
        ui_state.tab = Tab::Exchange;
        ui_state.open = true;
    }
}

#[cfg(test)]
mod tests;
