use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::dock::{Pane, ToolPane};
use crate::io::Purpose;
pub(crate) use openecraft_panes::app::plc_ui::*;

impl App {
    /// Does what the PLC pane asked.
    pub(super) fn plc_asked(&mut self, ctx: &egui::Context, out: PlcOut) {
        self.tell(ctx, out.told);
        if let Some((name, filter, text)) = out.export {
            self.export(ctx, name, filter, text);
        }
        if let Some(a) = out.later {
            let key = if matches!(a, Action::ExportAml) { "plc_aml" } else { "plc_variables" };
            self.when_analysed(ctx, key, Vec::new(), move |app, ctx| {
                let mut out = PlcOut::default();
                plc_action(&mut app.session, &app.plugins, &mut app.plc_ui, a, &mut out);
                app.plc_asked(ctx, out);
            });
        }
        if let Some(purpose) = out.open {
            self.io.open(ctx, purpose);
        }
    }

    /// Loaded AutomationML or device description file.
    pub(super) fn plc_file_loaded(&mut self, ctx: &egui::Context, purpose: Purpose, name: &str, text: &str) {
        match purpose {
            // What the file changes is shown first; the preview imports it as one step.
            Purpose::Aml if self.plugins.command("import_automationml").is_none() => self.notify_error(ctx, tr("The PLC plugin is switched off")),
            Purpose::Aml => {
                self.import_preview.set_automationml(crate::io::short_name(name), text.as_bytes().to_vec());
                self.show_pane(Pane::Tool(ToolPane::ImportPreview));
            }
            _ => match openecraft_core::devdesc::import(text, crate::io::short_name(name)) {
                Ok(list) => {
                    let n = list.len();
                    match plc_step(&mut self.session, "import_plc_descriptions", |hw, _| _ = hw.add_descriptions(list)) {
                        Ok(()) => self.notify(ctx, tr_fmt!("{} device descriptions imported", n)),
                        Err(e) => self.notify_error(ctx, e),
                    }
                }
                Err(e) => self.notify_error(ctx, tr_fmt!("Import failed: {}", e)),
            },
        }
    }
}

#[cfg(test)]
mod tests;
