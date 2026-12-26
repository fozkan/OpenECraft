use super::*;
use crate::insert_center::Entry;
use std::collections::BTreeMap;
pub(crate) use openecraft_panes::app::insert_center_ui::*;

impl App {
    /// Does what a click in the Insert center asked.
    pub(super) fn insert_center_asked(&mut self, ctx: &egui::Context, out: InsertOut) {
        if let Some(json) = out.export {
            self.save_bytes(ctx, "favorites.json".into(), (tr("Favorites (JSON)"), "json"), json.as_bytes());
        }
        if out.import {
            self.io.open(ctx, Purpose::Favorites);
        }
        match out.pick {
            Some(Pick::Insert(e)) => self.insert_entry(ctx, e),
            Some(Pick::MoveSymbol(key, before)) => {
                self.named_step(ctx, "move_symbol", super::plugins_ui::move_args(serde_json::json!({ "symbol": key }), before));
            }
            Some(Pick::Variant(number, key)) => self.arm_part(ctx, &number, Some(&key)),
            Some(Pick::Unplaced(u)) => {
                self.set_tool(Tool::Place(u.symbol));
                self.editor.place_tag = Some(u.tag.clone());
                self.editor.place_once = Some((u.label, u.pins));
            }
            Some(Pick::Favorite(_) | Pick::MoveFavorite(..)) | None => {}
        }
    }

    /// Starts placing an entry.
    fn insert_entry(&mut self, ctx: &egui::Context, e: Entry) {
        match &e {
            Entry::Symbol(k) => {
                let Some(key) = self.session.prj.next_picker_symbol(k) else { return };
                self.set_tool(Tool::Place(key));
                self.editor.place_tag = None;
                self.editor.place_rot = 0;
                self.editor.place_mirror = false;
            }
            Entry::Macro(n) => {
                let Some(m) = self.macro_lib.get(n).cloned() else { return };
                let values = Default::default();
                let page = self.session.page;
                match insert_center_step(&mut self.session, Step::Macro(page, m.clone(), BTreeMap::clone(&values))) {
                    Err(e) => {
                        self.notify_warning(ctx, e);
                        return;
                    }
                    // The dialog asks, then inserts the macro like the macro list does.
                    Ok(Done::Missing(missing)) => self.ask_macro_properties(m, missing),
                    Ok(Done::Page(at)) => self.goto_page(at, 0),
                    Ok(_) if self.place_on_mounting(ctx, &m, &values) => {}
                    Ok(_) => {
                        let m = match self.session.prj.pages.get(page) {
                            Some(page) => m.for_page(page),
                            None => m,
                        };
                        self.set_tool(Tool::Insert);
                        self.editor.insert = Some(m.resolve(&values));
                        self.editor.insert_macro = Some((m, values));
                    }
                }
            }
            Entry::Part(n) => {
                let Some(p) = parts::lookup(&self.session.prj, Some(&self.parts_db), n).cloned() else { return };
                if p.has_eplan_representations() {
                    self.insert_center.variant_part = Some(n.clone());
                    // The representation previews use the selected article's definitions.
                    let variants: Vec<_> = p
                        .eplan_variants
                        .iter()
                        .filter(|data| !data["symbol"]["key"].as_str().is_some_and(|key| self.session.prj.symbol(key).is_some()))
                        .filter_map(|data| serde::Deserialize::deserialize(data.as_ref()).ok())
                        .collect();
                    if !variants.is_empty() {
                        if let Err(e) = self.trial_step(Step::Install(variants)) {
                            self.notify_warning(ctx, e);
                            return;
                        }
                    }
                }
                self.arm_part(ctx, n, None);
            }
        }
        self.insert_center.used(&e);
    }

    pub(super) fn arm_part(&mut self, ctx: &egui::Context, number: &str, key: Option<&str>) {
        let Some(p) = parts::lookup(&self.session.prj, Some(&self.parts_db), number).cloned() else { return };
        let window = p.eplan_variants.iter().find(|v| key.is_some() && v["symbol"]["key"].as_str() == key).and_then(|v| openecraft_core::macros::eplan_window_of(v.as_ref()));
        if let Some((variant, m)) = window {
            // The device symbols too, and an older unedited definition is refreshed, as `install` does.
            if openecraft_core::symlib::ema::install_changes(&self.session.prj.symbols, std::slice::from_ref(&variant)) {
                if let Err(e) = self.trial_step(Step::Install(vec![variant])) {
                    self.notify_warning(ctx, e);
                    return;
                }
            }
            let values = Default::default();
            self.set_tool(Tool::Insert);
            self.editor.insert = Some(m.resolve(&values));
            self.editor.insert_macro = Some((m, values));
            return;
        }
        // Only a definition to put in is a step; the project is not copied for a symbol it has.
        let choice = match openecraft_core::symlib::ema::part_symbol_ready(&self.session.prj, &p, key) {
            openecraft_core::symlib::ema::Ready::Symbol(choice) => choice,
            openecraft_core::symlib::ema::Ready::NeedsInstall => match self.trial_step(Step::PartSymbol(Box::new(p.clone()), key.map(str::to_owned))) {
                Ok(Done::Symbol(choice)) => choice,
                Ok(_) => None,
                Err(e) => {
                    self.notify_warning(ctx, e);
                    return;
                }
            },
        };
        let Some((sym, pins)) = choice.or_else(|| if key.is_none() { openecraft_core::unplaced::part_symbol(&p) } else { None }) else { return };
        self.set_tool(Tool::Place(sym));
        self.editor.place_tag = None;
        if key.is_some() || !self.session.prj.symbol(sym).is_some_and(|d| d.plc_channel.is_some()) {
            self.editor.place_once = Some((String::new(), pins));
        }
        self.editor.place_part = Some(number.into());
    }

    /// [`insert_center_step`] for the symbols of a part put into the project to place the part: taken back again
    /// when the placing ends without a change of the project ([`Self::end_symbol_trial`]), so that looking at parts
    /// leaves no symbols behind. The steps of one placing are joined into one.
    fn trial_step(&mut self, step: Step) -> Result<Done, String> {
        let before = self.session.history.state();
        let pending = self.symbol_trial.as_ref().is_some_and(|(_, at)| *at == before);
        let mark = (!pending).then(|| self.session.history.batch_mark());
        let done = insert_center_step(&mut self.session, step)?;
        if self.session.history.state() != before {
            if let Some(mark) = mark {
                self.symbol_trial = Some((mark, self.session.history.state()));
            } else {
                self.session.history.join_last();
                if let Some((_, at)) = self.symbol_trial.as_mut() {
                    *at = self.session.history.state();
                }
            }
        }
        Ok(done)
    }

    /// Takes the symbols [`Self::trial_step`] put into the project back once the placing ended (another tool) with
    /// the project as they left it: nothing was placed. Any change after them keeps them.
    pub(super) fn end_symbol_trial(&mut self) {
        let Some((_, at)) = &self.symbol_trial else { return };
        if *at != self.session.history.state() {
            self.symbol_trial = None;
            return;
        }
        if matches!(self.editor.tool, Tool::Place(_) | Tool::Insert) {
            return;
        }
        if let Some((mark, _)) = self.symbol_trial.take() {
            if self.session.take_back(mark) {
                // Their previews would show nothing now; selecting the part again puts them back.
                self.insert_center.variant_part = None;
            }
        }
    }
}

#[cfg(test)]
mod tests;
