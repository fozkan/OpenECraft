//! The Generate terminals dialog (roadmap F08.10): the numbering pattern with the designations it
//! gives. The run itself is the command `generate_terminals`.

use openecraft_core::model::Project;
use openecraft_core::terminal_gen::{self, Pattern};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

/// The most terminals the dialog lists.
const LISTED: usize = 30;

#[derive(Clone, Debug, PartialEq)]
pub struct GenerateUi {
    /// The number of the open project the strip is of, set by the window.
    pub project: Option<u32>,
    pub strip: String,
    pub designations: String,
    pub count: u32,
    /// Every designation is a terminal of its own.
    pub single: bool,
}

impl GenerateUi {
    pub fn new(strip: &str) -> GenerateUi {
        GenerateUi { project: None, strip: strip.to_string(), designations: "1".into(), count: 1, single: false }
    }

    /// The arguments of `generate_terminals` for these settings.
    fn args(&self) -> Value {
        json!({ "strip": self.strip, "designations": self.designations, "count": self.count, "single": self.single })
    }

    /// The contents of the dialog; gives the arguments of the command when it is to run.
    pub fn ui(&mut self, ui: &mut egui::Ui, prj: &Project) -> Option<Value> {
        ui.label(tr_fmt!("New terminals of {}, to be placed from the navigator later", self.strip));
        ui.add_space(4.0);
        egui::Grid::new("generate_terminals").num_columns(2).show(ui, |ui| {
            ui.label(tr("Designations"));
            ui.text_edit_singleline(&mut self.designations).on_hover_text(tr("Those of the first terminal, separated by commas, the bottom level first: 1, 1a, 1b, 1PE. Their first number counts up. A range at the end says how many: 1, 1a, 1b, 1PE, 2-4PE or 1-6."));
            ui.end_row();
            ui.label(tr("Number of terminals"));
            ui.add(egui::DragValue::new(&mut self.count).range(1..=openecraft_core::strips::MAX_SPARES).clamp_existing_to_range(true));
            ui.end_row();
        });
        ui.checkbox(&mut self.single, tr("Every designation is a terminal of its own")).on_hover_text(tr("Otherwise the designations are the levels of one terminal"));
        ui.separator();
        let plan = Pattern::read(&self.designations, self.count, self.single).and_then(|p| terminal_gen::plan(prj, &self.strip, &p));
        match &plan {
            Err(problem) => {
                ui.colored_label(crate::style::error(), problem);
            }
            Ok(blocks) => {
                ui.label(tr_fmt!("{} designations:", blocks.iter().map(Vec::len).sum::<usize>()));
                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    for block in blocks.iter().take(LISTED) {
                        ui.monospace(block.join(if self.single { ", " } else { " / " }));
                    }
                    if blocks.len() > LISTED {
                        ui.weak("…");
                    }
                });
            }
        }
        let run = ui.add_enabled(plan.is_ok(), egui::Button::new(tr("Generate"))).clicked();
        run.then(|| self.args())
    }
}

#[cfg(test)]
mod tests;
