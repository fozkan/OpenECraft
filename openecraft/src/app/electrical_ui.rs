use openecraft_i18n::tr_fmt;
use super::App;
use openecraft_core::rules;
pub(crate) use openecraft_panes::app::electrical_ui::*;

impl App {
    /// Customer rule sets from a file: replace those of the same name, as one undo step.
    pub(super) fn import_rule_sets(&mut self, ctx: &egui::Context, text: &str) {
        match rules::import(text) {
            Ok(sets) => {
                let n = sets.len();
                electrical_step(&mut self.session, "rule_sets", |el| merge_rule_sets(el, sets));
                self.notify(ctx, tr_fmt!("Imported {} rule sets", n));
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
