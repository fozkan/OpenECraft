//! What does not go together when the dialog that renames a device merges two (roadmap F04.7): the values to choose
//! from and what is there twice afterwards.

use openecraft_core::device_merge::{conflicts, Conflict};
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::table::{Column, Table};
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
        let values: Vec<(&str, &str, &str, &str)> = self
            .found
            .iter()
            .filter_map(|c| match c {
                Conflict::Value { key, title, kept, dropped } => Some((key.as_str(), title.as_str(), kept.as_str(), dropped.as_str())),
                _ => None,
            })
            .collect();
        if values.is_empty() {
            return;
        }
        ui.label(tr("Values that differ: choose the one that stays"));
        let cols = [Column::new("property", tr("Property")), Column::new("into", into), Column::new("from", from)];
        let mut table = Table::new(ui, "merge_conflicts", &cols).max_height(240.0).scrolled();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => values.iter().take(500).map(|v| v.1).collect(),
                    1 => values.iter().take(500).map(|v| v.2).collect(),
                    _ => values.iter().take(500).map(|v| v.3).collect(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, values.iter().map(|v| v.1)),
                1 => table.fit_content(ui, col, values.iter().map(|v| v.2)),
                _ => table.fit_content(ui, col, values.iter().map(|v| v.3)),
            }
        }
        let mut order: Vec<usize> = (0..values.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => values[i].1,
                    1 => values[i].2,
                    _ => values[i].3,
                };
                sort.compare(cell(a), cell(b))
            });
        }
        table.show(ui, order.len(), |_, _| {}, |_, mut row| {
            let (key, title, kept, dropped) = values[order[row.index()]];
            let mut taken = self.take.contains(key);
            row.col(|ui| {
                ui.label(title);
            });
            row.col(|ui| {
                ui.radio_value(&mut taken, false, kept).on_hover_text(kept);
            });
            row.col(|ui| {
                ui.radio_value(&mut taken, true, dropped).on_hover_text(dropped);
            });
            if taken {
                self.take.insert(key.to_string());
            } else {
                self.take.remove(key);
            }
        });
    }
}

#[cfg(test)]
mod tests;
