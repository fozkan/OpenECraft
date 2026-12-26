use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_core::document;
use crate::io::{Loaded, Purpose};
use openecraft_core::page_templates::{self, Library};
pub(crate) use openecraft_panes::app::pages_ui::*;

impl App {
    pub(super) fn insert_template(&mut self, ctx: &egui::Context, t: &page_templates::PageTemplate) {
        let at = (self.session.page + 1).min(self.session.prj.pages.len());
        match pages_step(&mut self.session, Step::InsertTemplate(Box::new(t.clone()), at)) {
            Ok(Some(i)) => self.goto_page(i, 0),
            Ok(None) => {}
            Err(e) => self.notify_error(ctx, e),
        }
    }

    pub(super) fn template_action(&mut self, ctx: &egui::Context, action: TemplateAction) {
        match action {
            TemplateAction::Import => self.io.open(ctx, Purpose::PageTemplates),
            TemplateAction::Export => {
                let lib = Library { page_templates: self.session.prj.page_templates.clone() };
                self.export(ctx, "page_templates.json".into(), (tr("OpenECraft page templates"), "json"), lib.to_json());
            }
        }
    }

    pub(super) fn open_save_template(&mut self) {
        self.pages_ui.open_save_template(&self.session);
    }

    pub(super) fn save_template_window(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.pages_ui.template_name.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Save page as template"), "save_page_template", None);
        let mut open = !esc;
        let mut save = false;
        let mut cancel = false;
        let exists = self.session.prj.page_templates.iter().any(|t| t.name == name.trim());
        let shadowed = self.session.prj.shadowed("page_template", name.trim()).map(str::to_string);
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(tr("The page type, plot frame, title block, structure, description and the whole content are saved."));
            ui.horizontal(|ui| {
                ui.label(tr("Name"));
                ui.text_edit_singleline(&mut name);
            });
            if let Some(standard) = &shadowed {
                ui.colored_label(crate::style::lock(), tr_fmt!("The standard {} has a template of this name: choose another name", standard));
            } else if exists {
                ui.colored_label(crate::style::lock(), tr("A template of this name is replaced."));
            }
            ui.horizontal(|ui| {
                save = ui.add_enabled(!name.trim().is_empty() && shadowed.is_none(), egui::Button::new(tr("Save"))).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        if save {
            let t = page_templates::from_page(&self.session.prj, self.session.page, &name);
            match pages_step(&mut self.session, Step::SaveTemplate(Box::new(t))) {
                Ok(_) => self.notify(ctx, tr_fmt!("Page template {} saved", name.trim())),
                Err(e) => self.notify_error(ctx, e),
            }
        } else if open && !cancel {
            self.pages_ui.template_name = Some(name);
        }
    }

    /// A file chosen for a document page: replaces the file of the page waiting for
    /// one, otherwise becomes a new page after the current one.
    pub(super) fn load_document(&mut self, ctx: &egui::Context, loaded: &Loaded) {
        let name = crate::io::short_name(&loaded.name).to_string();
        let step = Step::Document { replace: self.pages_ui.replace_document.take(), after: self.session.page, name: name.clone(), bytes: loaded.bytes.clone() };
        match pages_step(&mut self.session, step) {
            Ok(added) => {
                if let Some(i) = added {
                    self.goto_page(i, 0);
                }
                self.notify(ctx, tr_fmt!("Document {} embedded ({})", name, document::size_text(loaded.bytes.len())));
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }

    pub(super) fn save_document(&mut self, ctx: &egui::Context, page: usize) {
        if !self.may_export(ctx) {
            return;
        }
        let Some(doc) = self.session.prj.pages[page].graphics().document().cloned() else { return };
        match doc.bytes() {
            Ok(bytes) => {
                let ext = doc.extension();
                match self.io.save_bytes_as(&doc.name, (doc.kind().title(), &ext), &bytes) {
                    Ok(Some(path)) => self.notify_ok(ctx, tr_fmt!("Exported {}", crate::io::short_name(&path))),
                    Ok(None) => {}
                    Err(e) => self.notify_error(ctx, tr_fmt!("Export failed: {}", e)),
                }
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
