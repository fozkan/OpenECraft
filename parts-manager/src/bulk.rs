//! What is done with the checked parts of the server (roadmap F13.5): the data of the open part put on them, and a
//! comparison of them. Also the copy of a part with its variants. What is sent is worked out by [`Session`].

use crate::session::Session;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::api::ServerInfo;
use openecraft_parts::areas::Area;
use openecraft_parts::Part;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::part_areas;
use openecraft_ui::ui_kit::card;
use std::collections::BTreeSet;

/// The most parts a comparison takes.
const MOST: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Copy,
    Paste,
    Compare,
}

/// The card of the checked parts above the part editor.
#[derive(Default)]
pub struct Bulk {
    shown: Option<Shown>,
    areas: BTreeSet<Area>,
    differences: bool,
    /// The part to copy, the number of the copy and the variants to copy along.
    copy: (String, String, BTreeSet<String>),
}

/// Parts to send to the server.
#[derive(Debug, PartialEq)]
pub struct Upload {
    pub parts: Vec<Part>,
    /// The part to open once they are there.
    pub open: Option<String>,
}

impl Bulk {
    /// The buttons of the toolbar; `idle`: the server takes a request.
    pub fn buttons(&mut self, ui: &mut egui::Ui, session: &Session, info: Option<&ServerInfo>, idle: bool) {
        let can_paste = idle && !session.paste_targets(info).0.is_empty();
        let can_compare = (2..=MOST).contains(&session.checked.len());
        let mut toggled = None;
        if ui.add_enabled_ui(can_paste, |ui| icons::text_button(ui, Icon::Paste, tr("Paste data…"))).inner
            .on_hover_text(tr("Puts chosen data of the selected part on every checked part"))
            .on_disabled_hover_text(tr("Open a saved part without changes to take the data from and check the parts that get them"))
            .clicked()
        {
            toggled = Some(Shown::Paste);
        }
        if ui.add_enabled_ui(can_compare, |ui| icons::text_button(ui, Icon::Compare, tr("Compare parts"))).inner
            .on_hover_text(tr("Sets the checked parts side by side"))
            .on_disabled_hover_text(tr("Check 2 to 10 parts"))
            .clicked()
        {
            toggled = Some(Shown::Compare);
        }
        if let Some(shown) = toggled {
            self.shown = (self.shown != Some(shown)).then_some(shown);
        }
        // What the card works on is gone.
        let works = match self.shown {
            Some(Shown::Copy) => idle && session.copy_source() == Some(&self.copy.0),
            // A request of its own ends with the card; another only waits.
            Some(Shown::Paste) => !session.paste_targets(info).0.is_empty(),
            Some(Shown::Compare) => can_compare,
            None => true,
        };
        if !works {
            self.shown = None;
        }
    }

    /// Asks for the variants to copy along with the open part. False: it has none.
    pub fn ask_copy(&mut self, session: &Session) -> bool {
        let Some(number) = session.copy_source() else { return false };
        let variants: BTreeSet<String> = session.variants(number).map(|p| p.number.clone()).collect();
        if variants.is_empty() {
            return false;
        }
        self.copy = (number.to_string(), session.copy_number(number), variants);
        self.shown = Some(Shown::Copy);
        true
    }

    /// The card; gives the parts to send.
    pub fn card(&mut self, ui: &mut egui::Ui, session: &Session, info: Option<&ServerInfo>, idle: bool) -> Option<Upload> {
        let upload = match self.shown? {
            Shown::Copy => self.copy_card(ui, session, idle),
            Shown::Paste => self.paste_card(ui, session, info, idle),
            Shown::Compare => {
                self.compare_card(ui, session);
                None
            }
        };
        ui.add_space(6.0);
        if upload.is_some() {
            self.shown = None;
        }
        upload
    }

    fn copy_card(&mut self, ui: &mut egui::Ui, session: &Session, idle: bool) -> Option<Upload> {
        let (number, to, chosen) = &mut self.copy;
        let (mut copy, mut close) = (false, false);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr_fmt!("Number of the copy of {}", number));
                ui.text_edit_singleline(to);
            });
            ui.label(tr("Variants to copy along:"));
            egui::ScrollArea::vertical().id_salt("copied_variants").max_height(160.0).show(ui, |ui| {
                for variant in session.variants(number) {
                    let mut on = chosen.contains(&variant.number);
                    if ui.checkbox(&mut on, format!("{}  {}", variant.number, variant.description)).changed() {
                        if on { chosen.insert(variant.number.clone()); } else { chosen.remove(&variant.number); }
                    }
                }
            });
            let wished = to.trim();
            let problem = if session.has_number(wished) {
                Some(tr("A part with this number exists already"))
            } else {
                (wished.is_empty() || !openecraft_parts::quality::number_problems(wished).is_empty()).then(|| tr("The part number is not allowed"))
            };
            ui.horizontal(|ui| {
                copy = ui.add_enabled(idle && problem.is_none(), egui::Button::new(tr("Copy"))).on_disabled_hover_text(problem.unwrap_or_default()).clicked();
                close = ui.button(tr("Cancel")).clicked();
            });
        });
        if close {
            self.shown = None;
        }
        let to = self.copy.1.trim();
        copy.then(|| session.copied(&self.copy.0, to, &self.copy.2)).flatten().map(|parts| Upload { parts, open: Some(to.to_string()) })
    }

    fn paste_card(&mut self, ui: &mut egui::Ui, session: &Session, info: Option<&ServerInfo>, idle: bool) -> Option<Upload> {
        let from = session.copy_source()?;
        let (targets, held) = session.paste_targets(info);
        let (mut paste, mut close) = (false, false);
        card(ui, |ui| {
            ui.label(tr_fmt!("Put these data of {} on the {} checked parts:", from, targets.len()));
            part_areas::area_boxes(ui, &mut self.areas);
            ui.weak(tr("Each area is taken as a whole: what is empty in the source is empty then. Numbers and manufacturer stay."));
            if held > 0 {
                ui.weak(tr_fmt!("{} checked parts stay as they are: you may not change them.", held));
            }
            ui.weak(tr("This cannot be undone."));
            ui.horizontal(|ui| {
                paste = ui.add_enabled(idle && !self.areas.is_empty(), egui::Button::new(tr("Paste"))).clicked();
                close = ui.button(tr("Cancel")).clicked();
            });
        });
        if close {
            self.shown = None;
        }
        // Nothing to send where every part has the data already; the card closes all the same.
        paste.then(|| Upload { parts: session.pasted(info, &self.areas), open: None })
    }

    fn compare_card(&mut self, ui: &mut egui::Ui, session: &Session) {
        let found = session.compared(MOST);
        card(ui, |ui| {
            let height = (ui.available_height() * 0.5).max(160.0);
            part_areas::comparison(ui, "parts_compared", &found.iter().collect::<Vec<_>>(), &mut self.differences, height);
            if ui.button(tr("Close")).clicked() {
                self.shown = None;
            }
        });
    }
}

#[cfg(test)]
mod tests;
