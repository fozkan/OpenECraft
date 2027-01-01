//! The list of the manufacturers of a parts database, to add, change and delete entries
//! ([`openecraft_parts::Manufacturers`]).

use crate::icons::{self, Icon};
use crate::table::{Column, Table, wrapped_cell_height};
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
    let mut cols = vec![
        Column::new("code", tr("Short name")),
        Column::new("name", tr("Long name")),
    ];
    if editable {
        cols.push(Column::new("actions", "").fixed(56.0));
    }
    let mut table = Table::new(ui, ("manufacturers", editable), &cols).max_height(height);
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => entries.iter().take(500).map(|(c, _)| c.as_str()).collect(),
                1 => entries.iter().take(500).map(|(_, n)| n.as_str()).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, entries.iter().map(|(c, _)| c.as_str())),
            1 => table.fit_content(ui, col, entries.iter().map(|(_, n)| n.as_str())),
            _ => {}
        }
    }
    if let Some(sort) = table.sort() {
        entries.sort_by(|a, b| match sort.column {
            0 => sort.compare(&a.0, &b.0),
            1 => sort.compare(&a.1, &b.1),
            _ => std::cmp::Ordering::Equal,
        });
    }
    let wrap = table.wrap();
    table.show_wrapped(ui, entries.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        entries.iter().map(|(code, name)| {
            [code.as_str(), name.as_str()].iter().enumerate().fold(base_height, |h, (c, txt)| {
                let Some(&w) = widths.get(c) else { return h };
                h.max(wrapped_cell_height(ui, txt, &font, w))
            })
        }).collect()
    }, |_, _| {}, |_, mut row| {
        let (code, name) = &entries[row.index()];
        row.col(|ui| {
            let text = if list.is_own(code) { egui::RichText::new(code).strong() } else { egui::RichText::new(code) };
            let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
            let r = ui.add(label);
            if list.is_own(code) {
                r.on_hover_text(tr("Added or changed"));
            } else {
                r.on_hover_text(code);
            }
        });
        row.col(|ui| {
            let label = if wrap { egui::Label::new(name).wrap() } else { egui::Label::new(name).truncate() };
            ui.add(label).on_hover_text(name);
        });
        if editable {
            row.col(|ui| {
                ui.horizontal(|ui| {
                    if icons::button(ui, Icon::Properties, &tr_fmt!("Change {}", code)).clicked() {
                        state.begin(code, name);
                    }
                    if icons::button(ui, Icon::Delete, &tr_fmt!("Delete {}", code)).clicked() {
                        state.remove(list, code);
                    }
                });
            });
        }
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
