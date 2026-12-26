use openecraft_i18n::tr;
use super::App;
use openecraft_core::forms::FormLibrary;
use crate::io::Purpose;
pub(crate) use openecraft_panes::app::forms_ui::*;

impl App {
    /// Does what the Forms pane asked.
    pub(super) fn forms_asked(&mut self, ctx: &egui::Context, out: FormsOut) {
        for e in out.errors.into_iter().chain(out.templates.errors) {
            self.notify_error(ctx, e);
        }
        self.typed_into(ctx, out.typed.0, out.typed.1);
        if let Some(n) = out.templates.notice {
            self.notify(ctx, n);
        }
        if let Some(t) = out.templates.insert {
            self.insert_template(ctx, &t);
        }
        if let Some(a) = out.templates.action {
            self.template_action(ctx, a);
        }
        if std::mem::take(&mut self.forms_ui.choose_picture) {
            self.io.open(ctx, Purpose::FormImage);
        }
        match out.action {
            Some(Action::LoadCompany) => self.parts_ui.server.library(ctx, openecraft_parts::api::FORMS_LIBRARY),
            Some(Action::PublishCompany) if self.may_export(ctx) => {
                let json = serde_json::to_string(&FormLibrary::of(&self.session.prj)).unwrap_or_default();
                self.parts_ui.server.save_library(ctx, openecraft_parts::api::FORMS_LIBRARY, &json);
            }
            Some(Action::PublishCompany) | None => {}
            Some(Action::Import) => self.io.open(ctx, Purpose::Forms),
            Some(Action::Export) => {
                let lib = FormLibrary::of(&self.session.prj);
                let json = serde_json::to_string_pretty(&lib).unwrap_or_default();
                self.export(ctx, "title_blocks.json".into(), (tr("OpenECraft title blocks"), "json"), json);
            }
        }
    }

    /// Renames by the name typed into a name field, in the project it was typed for whichever is in front, and says
    /// why when the name is refused.
    pub(super) fn forms_rename_typed(&mut self, ctx: &egui::Context) {
        let Some(t) = self.forms_ui.typed_name.take() else { return };
        if self.session_of(t.project).is_none() {
            return;
        }
        let (front, shown) = (self.current, (self.forms_ui.form.clone(), self.forms_ui.scheme.clone()));
        self.activate(t.project);
        let renamed = forms_rename(&mut self.session, &mut self.forms_ui, t.old, &t.typed);
        self.activate(front);
        // The pane shows the project in front.
        if t.project != front {
            (self.forms_ui.form, self.forms_ui.scheme) = shown;
        }
        if let Err(e) = renamed {
            self.notify_error(ctx, e);
        }
    }

    /// Renames by the typed name once its field lost the focus (left, its tab or pane not shown, its window closed);
    /// called every frame after the panes are drawn. The field tells it had the focus where it is drawn (`typed_seen`):
    /// egui keeps the focus per viewport, so the main window does not see a field focused in a pane window.
    pub(super) fn forms_typed_left(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.forms_ui.typed_seen) {
            self.forms_rename_typed(ctx);
        }
    }

    /// Keeps the text typed into a name field (`typed`, when it changed); a name typed before for another field or
    /// form is renamed first. `focused`: the field of the text has the focus.
    fn typed_into(&mut self, ctx: &egui::Context, typed: Option<TypedName>, focused: bool) {
        if let Some(t) = typed {
            if self.forms_ui.typed_name.as_ref().is_some_and(|b| (b.project, b.field, &b.old) != (t.project, t.field, &t.old)) {
                self.forms_rename_typed(ctx);
            }
            self.forms_ui.typed_name = Some(t);
        }
        self.forms_ui.typed_seen |= focused;
    }
}

#[cfg(test)]
mod tests;
