//! What does not go together when the dialog that renames a device merges two (roadmap F04.7): the values to choose
//! from and what is there twice afterwards.

use openecraft_core::device_merge::{conflicts, Conflict};
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// The conflicts of the two devices of the dialog and the properties whose value the joining device brings along.
#[derive(Clone, Debug, Default)]
pub struct MergeConflicts {
    /// The two devices and the state of the project the list was made for.
    of: Option<(String, String, u64)>,
    found: Vec<Conflict>,
    take: BTreeSet<String>,
}

impl MergeConflicts {
    /// Lists the conflicts anew when the devices or the project changed; other devices start without a choice.
    fn read(&mut self, prj: &Project, generation: u64, from: &str, into: &str) {
        let of = Some((from.to_string(), into.to_string(), generation));
        if self.of == of {
            return;
        }
        if self.of.as_ref().is_none_or(|o| (o.0.as_str(), o.1.as_str()) != (from, into)) {
            self.take.clear();
        }
        self.found = conflicts(prj, from, into);
        let found = &self.found;
        self.take.retain(|k| found.iter().any(|c| matches!(c, Conflict::Value { key, .. } if key == k)));
        self.of = of;
    }

    /// The keys of the properties chosen for these two devices.
    pub fn taken(&self, from: &str, into: &str) -> Vec<String> {
        let mine = self.of.as_ref().is_some_and(|o| (o.0.as_str(), o.1.as_str()) == (from, into));
        if mine { self.take.iter().cloned().collect() } else { Vec::new() }
    }

    /// The list for the device `from` that joins `into`; nothing when all goes together.
    pub fn show(&mut self, ui: &mut egui::Ui, prj: &crate::session::Prj, from: &str, into: &str) {
        self.read(prj, prj.generation(), from, into);
        for c in &self.found {
            let text = match c {
                Conflict::Value { .. } => continue,
                Conflict::MainPart { kept, added } => tr_fmt!("Main part: {} stays, {} becomes a further part", kept, added),
                Conflict::MainFunctions { count } => tr_fmt!("The device has {} main functions afterwards", count),
                Conflict::ConnectionPoints { designations } => tr_fmt!("Connection points both have: {}", designations.join(", ")),
            };
            ui.colored_label(crate::style::warning(), text);
        }
        if !self.found.iter().any(|c| matches!(c, Conflict::Value { .. })) {
            return;
        }
        ui.label(tr("Values that differ: choose the one that stays"));
        egui::ScrollArea::vertical().id_salt("merge_conflicts").max_height(240.0).show(ui, |ui| {
            egui::Grid::new("merge_conflicts").num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                ui.strong(tr("Property"));
                ui.strong(into);
                ui.strong(from);
                ui.end_row();
                for c in &self.found {
                    let Conflict::Value { key, title, kept, dropped } = c else { continue };
                    let mut taken = self.take.contains(key);
                    ui.label(title);
                    ui.radio_value(&mut taken, false, kept);
                    ui.radio_value(&mut taken, true, dropped);
                    if taken {
                        self.take.insert(key.clone());
                    } else {
                        self.take.remove(key);
                    }
                    ui.end_row();
                }
            });
        });
    }
}

#[cfg(test)]
mod tests;
