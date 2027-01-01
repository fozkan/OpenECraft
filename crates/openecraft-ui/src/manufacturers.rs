//! The list of the manufacturers of a parts database, to add, change and delete entries
//! ([`openecraft_parts::Manufacturers`]).

use crate::icons::{self, Icon};
use crate::ui_kit::card_header;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::{natural_cmp, Manufacturers, Refused};

/// The entry being typed.
#[derive(Default)]
pub struct State {
    code: String,
    name: String,
    /// The short name of the entry that is changed; none: a new one.
    old: Option<String>,
    refused: Option<Refused>,
    /// Whether to restore the built-in entries is asked.
    confirm: bool,
}

impl State {
    fn begin(&mut self, code: &str, name: &str) {
        *self = State { code: code.into(), name: name.into(), old: Some(code.into()), ..Default::default() };
    }

    /// Enters what was typed into the list; the fields are empty again when it was taken.
    fn enter(&mut self, list: &mut Manufacturers) {
        match list.set(self.old.as_deref(), &self.code, &self.name) {
            Ok(()) => *self = State::default(),
            Err(why) => self.refused = Some(why),
        }
    }

    fn remove(&mut self, list: &mut Manufacturers, code: &str) {
        list.remove(code);
        if self.old.as_deref() == Some(code) {
            *self = State::default();
        }
    }
}

fn reason(why: &Refused) -> String {
    match why {
        Refused::NoCode => tr("The short name is missing.").to_string(),
        Refused::NoName => tr("The long name is missing.").to_string(),
        Refused::Taken(name) => tr_fmt!("This short name is already that of {}.", name),
    }
}

/// The list, at most `height` high, with the fields of a new or changed entry above it unless it
/// is only shown.
pub fn manufacturers(ui: &mut egui::Ui, list: &mut Manufacturers, state: &mut State, height: f32, editable: bool) {
    card_header(ui, tr("Manufacturers"));
    ui.weak(tr("Imports enter the long name (Siemens) for the short name (SIE) as manufacturer and supplier, the export to EPLAN writes the short name. Stored parts are not rewritten."));
    if editable {
        fields(ui, list, state);
    }
    let mut entries: Vec<(String, String)> = list.entries().map(|(c, n)| (c.to_string(), n.to_string())).collect();
    entries.sort_by(|a, b| natural_cmp(&a.0.to_lowercase(), &b.0.to_lowercase()));
    egui::ScrollArea::vertical().id_salt("manufacturers").max_height(height).show(ui, |ui| {
        egui::Grid::new("manufacturers").num_columns(3).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
            ui.strong(tr("Short name"));
            ui.strong(tr("Long name"));
            ui.end_row();
            for (code, name) in &entries {
                if list.is_own(code) {
                    ui.strong(code).on_hover_text(tr("Added or changed"));
                } else {
                    ui.label(code);
                }
                ui.label(name);
                if editable {
                    ui.horizontal(|ui| {
                        if icons::button(ui, Icon::Properties, &tr_fmt!("Change {}", code)).clicked() {
                            state.begin(code, name);
                        }
                        if icons::button(ui, Icon::Delete, &tr_fmt!("Delete {}", code)).clicked() {
                            state.remove(list, code);
                        }
                    });
                }
                ui.end_row();
            }
        });
    });
}

fn fields(ui: &mut egui::Ui, list: &mut Manufacturers, state: &mut State) {
    ui.horizontal_wrapped(|ui| {
        let code = ui.add(egui::TextEdit::singleline(&mut state.code).hint_text(tr("Short name")).desired_width(90.0));
        let name = ui.add(egui::TextEdit::singleline(&mut state.name).hint_text(tr("Long name")).desired_width(200.0));
        if code.changed() || name.changed() {
            state.refused = None;
        }
        let entered = (code.lost_focus() || name.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = match state.old {
            None => icons::text_button(ui, Icon::Plus, tr("Add")).clicked(),
            Some(_) => icons::text_button(ui, Icon::Check, tr("Apply")).clicked(),
        };
        if clicked || entered {
            state.enter(list);
        }
        if state.old.is_some() && ui.button(tr("Cancel")).clicked() {
            *state = State::default();
        }
        if ui.add_enabled(!list.is_built_in(), egui::Button::new(tr("Restore the built-in entries"))).clicked() {
            state.confirm = true;
        }
    });
    if let Some(why) = &state.refused {
        ui.colored_label(crate::style::warning(), reason(why));
    }
    if state.confirm {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Drop every added, changed and deleted entry?"));
            ui.weak(tr("This cannot be undone."));
            if ui.button(tr("Restore")).clicked() {
                *list = Manufacturers::default();
                *state = State::default();
            }
            if ui.button(tr("Cancel")).clicked() {
                state.confirm = false;
            }
        });
    }
}

#[cfg(test)]
mod tests;
