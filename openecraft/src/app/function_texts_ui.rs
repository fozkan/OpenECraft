use super::App;
use openecraft_i18n::tr_fmt;
pub(crate) use openecraft_panes::app::function_texts_ui::*;

impl App {
    /// The dialog with the function texts of a device; it closes when the device is gone.
    pub(super) fn function_texts_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.function_texts.take() else { return };
        if !draft.refresh(&self.session) {
            return;
        }
        let title = tr_fmt!("Function texts of {}", self.session.prj.structures.notation.show(&draft.tag));
        let (window, esc) = self.dialogs.window(ctx, &title, "function_texts", None);
        let mut open = !esc;
        let mut answer = None;
        window.open(&mut open).resizable(true).default_width(920.0).show(ctx, |ui| answer = function_texts_form(ui, &mut draft));
        match answer {
            Some(Answer::Cancel) => open = false,
            Some(Answer::Apply) => match draft.apply(&mut self.session, &self.plugins) {
                Ok(()) => open = false,
                Err(e) => draft.error = Some(e),
            },
            None => {}
        }
        if open {
            self.function_texts = Some(draft);
        }
    }
}

#[cfg(test)]
mod tests;
