use openecraft_i18n::tr;
use super::App;
use crate::io::Purpose;
use openecraft_core::letter_codes::{self, LetterScheme};
use openecraft_core::structure::Aspect;
pub(crate) use openecraft_panes::app::structure_ui::*;

impl App {
    /// Runs a click of the Structure pane.
    pub(super) fn structure_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::LoadTemplate => self.io.open(ctx, Purpose::StructureTemplate),
            Action::SaveTemplate => {
                let json = self.session.prj.structures.to_json();
                self.export(ctx, "structure.json".into(), (tr("OpenECraft structure template"), "json"), json);
            }
            Action::SortPages => self.run(ctx, crate::commands::Cmd::SortPages),
            Action::Edit(Step::Rename(a, old, new)) => self.rename_level(ctx, a, old, new),
            Action::Edit(Step::ConvertLetters(s)) => self.convert_letter_codes(ctx, s),
            Action::Edit(step) => match structure_step(&mut self.session, &self.plugins, step) {
                Ok(Some(text)) => self.notify(ctx, text),
                Ok(None) => {}
                Err(e) => self.notify_error(ctx, e),
            },
        }
    }

    /// Renames a level of the structure; on released pages the prompt offers the next revision, which takes the rename.
    pub(super) fn rename_level(&mut self, ctx: &egui::Context, a: Aspect, old: String, new: String) {
        openecraft_core::model::released::clear();
        match structure_step(&mut self.session, &self.plugins, Step::Rename(a, old.clone(), new.clone())) {
            Ok(text) => self.notify(ctx, text.unwrap_or_default()),
            Err(e) => {
                let asked = openecraft_core::model::released::take(&e).is_some_and(|refusal| self.ask_next_revision("rename_structure", refusal, move |prj| openecraft_core::ops::rename_level(prj, a, &old, &new).map(|_| ())));
                if !asked {
                    self.notify_error(ctx, e);
                }
            }
        }
    }

    /// Renames the devices to the letter codes of the scheme `s`; released pages are offered the next revision.
    pub(super) fn convert_letter_codes(&mut self, ctx: &egui::Context, s: LetterScheme) {
        openecraft_core::model::released::clear();
        match structure_step(&mut self.session, &self.plugins, Step::ConvertLetters(s.clone())) {
            Ok(text) => self.notify(ctx, text.unwrap_or_default()),
            Err(e) => {
                let asked = openecraft_core::model::released::take(&e).is_some_and(|refusal| self.ask_next_revision("convert_letter_codes", refusal, move |prj| letter_codes::convert(prj, &s).map(|_| ())));
                if !asked {
                    self.notify_error(ctx, e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
