//! The project parts compared with the parts database: what differs, field by field, and what of
//! it the project takes (F04.15).

use super::PartsAction;
use egui::RichText;
use openecraft_core::model::Project;
use openecraft_core::parts::{self, PartsComparison, PartsDb};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::part_areas::field_title;
use openecraft_ui::ui_kit::card;
use std::collections::BTreeSet;

pub struct Compare {
    pub found: PartsComparison,
    /// What the project keeps as it is: part number and field.
    pub kept: BTreeSet<(String, String)>,
}

impl Compare {
    pub fn new(prj: &Project, db: &PartsDb) -> Compare {
        Compare { found: parts::compare_with_db(prj, db), kept: BTreeSet::new() }
    }

    fn takes(&self, number: &str, field: &str) -> bool {
        // Only what is listed: the database may have changed since.
        let listed = self.found.changes.iter().any(|c| c.number == number && if c.missing { field.is_empty() } else { c.fields.iter().any(|f| f.field == field) });
        listed && !self.kept.contains(&(number.to_string(), field.to_string()))
    }

    /// Writes what is ticked into the project; gives the numbers of the parts that changed.
    pub fn apply(&self, prj: &mut Project, db: &PartsDb) -> Vec<String> {
        parts::sync_with_db(prj, db, |number, field| self.takes(number, field))
    }

    /// How many fields and parts are ticked.
    fn ticked(&self) -> usize {
        self.found.changes.iter().map(|c| c.fields.len().max(usize::from(c.missing))).sum::<usize>() - self.kept.len()
    }

    fn tick(&mut self, ui: &mut egui::Ui, number: &str, field: &str, text: impl Into<egui::WidgetText>) {
        let key = (number.to_string(), field.to_string());
        let mut on = !self.kept.contains(&key);
        if ui.checkbox(&mut on, text).changed() {
            if on {
                self.kept.remove(&key);
            } else {
                self.kept.insert(key);
            }
        }
    }

    /// Draws the comparison; true once it is done with. `held`: why the project parts may not change.
    pub fn ui(&mut self, ui: &mut egui::Ui, db: &PartsDb, prj: &mut Project, held: Option<&str>, actions: &mut Vec<PartsAction>) -> bool {
        let mut done = false;
        card(ui, |ui| {
            if self.found.changes.is_empty() {
                ui.label(tr("The project parts are as in the database."));
            } else {
                ui.label(tr("Ticked fields take the value of the database, the others stay as they are in the project."));
                let changes = std::mem::take(&mut self.found.changes);
                egui::ScrollArea::vertical().id_salt("compare_parts").max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                    for c in &changes {
                        if c.missing {
                            self.tick(ui, &c.number, "", tr_fmt!("{}: new in the project", c.number));
                            continue;
                        }
                        egui::CollapsingHeader::new(RichText::new(tr_fmt!("{} ({} fields)", c.number, c.fields.len())).strong()).id_salt(("compare", &c.number)).default_open(changes.len() < 6).show(ui, |ui| {
                            egui::Grid::new(("compare_fields", &c.number)).num_columns(3).striped(true).show(ui, |ui| {
                                for f in &c.fields {
                                    self.tick(ui, &c.number, &f.field, field_title(&f.field));
                                    ui.add(egui::Label::new(if f.old.is_empty() { "–" } else { &f.old }).truncate()).on_hover_text(tr("In the project"));
                                    ui.add(egui::Label::new(format!("› {}", if f.new.is_empty() { "–" } else { &f.new })).truncate()).on_hover_text(tr("In the database"));
                                    ui.end_row();
                                }
                            });
                        });
                    }
                });
                self.found.changes = changes;
            }
            if !self.found.only_in_project.is_empty() {
                ui.weak(tr_fmt!("Only in the project: {}", self.found.only_in_project.join(", ")));
            }
            ui.horizontal(|ui| {
                let button = ui.add_enabled(self.ticked() > 0 && held.is_none(), egui::Button::new(tr("Take over")));
                if button.on_disabled_hover_text(held.unwrap_or_default()).clicked() {
                    let n = self.apply(prj, db).len();
                    actions.push(PartsAction::Message(tr_fmt!("{} project parts updated", n)));
                    done = true;
                }
                done |= ui.button(tr("Close")).clicked();
            });
        });
        ui.add_space(6.0);
        done
    }
}
