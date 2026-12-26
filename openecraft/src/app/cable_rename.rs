use super::App;
use openecraft_core::ops;
use openecraft_i18n::{tr, tr_fmt};
pub(crate) use openecraft_panes::app::cable_rename::*;

impl App {
    pub(super) fn selected_cable(&self) -> Option<u64> {
        selected(&self.session.prj, self.session.page, &self.editor.selection)
    }

    /// Whether a cable can be renamed: the command of the properties plugin is there.
    pub(super) fn can_rename_cable(&self) -> bool {
        can_rename(&self.plugins)
    }

    pub(super) fn open_cable_rename(&mut self, id: u64) {
        if let Some(mut draft) = self.rename_cable.take() { draft.cancel(&mut self.remote); }
        self.rename_cable = self.session.prj.cables.iter().find(|c| c.id == id).map(Draft::new);
    }

    pub(super) fn rename_cable_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.rename_cable.take() else { return; };
        let (window, esc) = self.dialogs.window(ctx, tr("Rename cable"), "rename_cable", None);
        if esc { draft.cancel(&mut self.remote); return; }
        let mut open = true;
        let mut submit = draft.waiting && !self.remote.busy();
        let mut cancel = false;
        let may_start = self.remote.shared.is_none();
        let can_rename = self.can_rename_cable();
        window.open(&mut open).default_width(520.0).show(ctx, |ui| {
            ui.label(tr_fmt!("New tag for {}", draft.old));
            let output = ui.add_enabled_ui(!draft.waiting, |ui| {
                egui::TextEdit::singleline(&mut draft.text).desired_width(f32::INFINITY).show(ui)
            }).inner;
            if std::mem::take(&mut draft.focus) {
                output.response.request_focus();
                let mut state = output.state;
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(draft.text.chars().count()))));
                state.store(ctx, output.response.id);
            }
            if output.response.changed() { draft.error = None; }
            let (problem, released) = ops::cable_rename_problem_split(&self.session.prj, draft.id, &draft.text);
            let problem = problem.or_else(|| (!released.is_empty() && !(released.can_start_revision() && may_start)).then(|| released.message()));
            if released.can_start_revision() && may_start {
                ui.weak(tr_fmt!("The pages {} are released: renaming asks to start the next revision.", released.names.join(", ")));
            }
            if let Some(error) = problem.as_ref().or(draft.error.as_ref()) { ui.colored_label(crate::style::error(), error); }
            if draft.waiting { ui.label(tr("Acquiring locks for the cable rename…")); }
            let enter = (output.response.has_focus() || output.response.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                if !draft.waiting && problem.is_none() && can_rename {
                    submit |= ui.button(tr("Rename")).clicked() || enter;
                } else {
                    let button = ui.add_enabled(false, egui::Button::new(tr("Rename")));
                    if !can_rename { button.on_disabled_hover_text(plugin_off()); }
                }
                cancel = ui.button(tr("Cancel")).clicked();
            });
            if submit || cancel { output.response.surrender_focus(); }
        });
        if !open || cancel { draft.cancel(&mut self.remote); return; }
        let (_, released) = ops::cable_rename_problem_split(&self.session.prj, draft.id, &draft.text);
        if submit && released.can_start_revision() && may_start {
            draft.cancel(&mut self.remote);
            let (id, text) = (draft.id, draft.text.clone());
            self.ask_next_revision("rename_cable", released, move |prj| ops::rename_project_cable(prj, id, &text).map(|_| ()));
            return;
        }
        if submit {
            let result = draft.prepare(&self.session.prj).and_then(|next| locks(&self.remote, &self.session.prj, &next).map(|free| (next, free)));
            match result {
                Ok((_, free)) if free.is_empty() => match rename_step(&mut self.session, &self.plugins, &draft) {
                    Ok(tag) => {
                        if self.editor.cable_target == draft.old { self.editor.cable_target = tag; }
                        return;
                    }
                    Err(error) => { draft.cancel(&mut self.remote); draft.waiting = false; draft.error = Some(error); }
                },
                Ok((_, free)) if !draft.waiting => {
                    draft.request_locks(&mut self.remote, free);
                }
                Ok(_) => {
                    draft.cancel(&mut self.remote);
                    draft.waiting = false;
                    draft.error = Some(tr("Could not acquire all locks. The cable was not renamed.").into());
                }
                Err(error) => { draft.cancel(&mut self.remote); draft.waiting = false; draft.error = Some(error); }
            }
        }
        self.rename_cable = Some(draft);
    }
}

#[cfg(test)]
mod tests;
