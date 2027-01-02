//! The Number cables dialog (roadmap F09.8): the settings of a run with the old and new tags. The
//! run itself is the command `number_cables` of the plugin `routing`.

use crate::session::Session;
use openecraft_core::cable_numbering::{self, Options, Plan};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::table::{Column, Table};
use serde_json::{json, Value};

#[derive(Default)]
pub struct CableNumbering {
    pub show: bool,
    pub options: Options,
    /// The new tags, with the project, the analysis and the settings they are of.
    preview: Option<((u64, u64, Options), Plan)>,
}

/// What a click in the dialog asks for.
#[derive(Default)]
pub struct CableNumberingOut {
    /// The arguments of `number_cables`: one undo step.
    pub args: Option<Value>,
    pub close: bool,
}

/// The arguments of `number_cables` for these settings.
pub fn args(o: &Options) -> Value {
    json!({ "start": o.start, "step": o.step, "keep_existing": o.keep_existing, "keep_letters": o.keep_letters, "manual_first": o.manual_first, "by_ends": o.by_ends })
}

impl CableNumbering {
    /// The new tags; `None` while the project is analysed.
    pub fn preview(&mut self, session: &Session) -> Option<&Plan> {
        // The connections of an older analysis can name what is gone.
        if !session.analysis_current() {
            return None;
        }
        let state = (session.prj.generation(), session.analysis.id, self.options.clone());
        if self.preview.as_ref().is_none_or(|(of, _)| *of != state) {
            let plan = cable_numbering::plan(&session.prj, &session.analysis.connections, &state.2);
            self.preview = Some((state, plan));
        }
        self.preview.as_ref().map(|(_, plan)| plan)
    }

    /// The contents of the dialog; `can`: the command is there.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, can: bool) -> CableNumberingOut {
        let mut out = CableNumberingOut::default();
        ui.label(tr("Numbers the cables per structure and identifying letters in the order of the drawing."));
        ui.add_space(4.0);
        let o = &mut self.options;
        egui::Grid::new("cable_numbering").num_columns(2).show(ui, |ui| {
            ui.label(tr("Start at"));
            ui.add(egui::DragValue::new(&mut o.start).range(0..=100_000).clamp_existing_to_range(false));
            ui.end_row();
            ui.label(tr("Step"));
            ui.add(egui::DragValue::new(&mut o.step).range(1..=1000).clamp_existing_to_range(false));
            ui.end_row();
        });
        ui.checkbox(&mut o.keep_existing, tr("Keep existing cable tags")).on_hover_text(tr("Only cables with a question mark in their tag get a number"));
        ui.checkbox(&mut o.keep_letters, tr("Keep the identifying letters of each cable"));
        ui.checkbox(&mut o.manual_first, tr("Cables made by hand before the generated ones"));
        ui.checkbox(&mut o.by_ends, tr("Cables between the same devices one after another"));
        ui.separator();
        let mut work = false;
        match self.preview(session) {
            None => {
                ui.weak(tr("The project is being analysed…"));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            Some(plan) => {
                work = !plan.renamed.is_empty();
                if !work && plan.released.is_empty() {
                    ui.label(tr("All cables are numbered already."));
                }
                if !plan.renamed.is_empty() {
                    let cols = [Column::new("current", tr("Before")), Column::new("new", tr("After"))];
                    let mut table = Table::new(ui, "cable_numbering_plan", &cols).max_height(260.0).scrolled();
                    if table.fit_all_requested() {
                        table.fit_all_content(ui, |col| -> Vec<&str> {
                            match col {
                                0 => plan.renamed.iter().take(500).map(|(_, old, _)| old.as_str()).collect(),
                                _ => plan.renamed.iter().take(500).map(|(_, _, new)| new.as_str()).collect(),
                            }
                        });
                    } else if let Some(col) = table.auto_size_column() {
                        match col {
                            0 => table.fit_content(ui, col, plan.renamed.iter().map(|(_, old, _)| old.as_str())),
                            _ => table.fit_content(ui, col, plan.renamed.iter().map(|(_, _, new)| new.as_str())),
                        }
                    }
                    let mut order: Vec<usize> = (0..plan.renamed.len()).collect();
                    if let Some(sort) = table.sort() {
                        order.sort_by(|&a, &b| {
                            let cell = |i: usize| if sort.column == 0 { plan.renamed[i].1.as_str() } else { plan.renamed[i].2.as_str() };
                            sort.compare(cell(a), cell(b))
                        });
                    }
                    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
                        let (_, old, new) = &plan.renamed[order[row.index()]];
                        row.col(|ui| {
                            ui.monospace(old);
                        });
                        row.col(|ui| {
                            ui.monospace(new);
                        });
                    });
                }
                if !plan.released.is_empty() {
                    ui.label(tr_fmt!("Unchanged, on released pages: {}", plan.released.join(", ")));
                }
            }
        }
        ui.horizontal(|ui| {
            let button = ui.add_enabled(can && work, egui::Button::new(tr("Number cables")));
            let button = if can { button } else { button.on_disabled_hover_text(tr_fmt!("The plugin {} is switched off", tr("Routing"))) };
            if button.clicked() {
                out.args = Some(args(&self.options));
            }
            out.close = ui.button(tr("Close")).clicked();
        });
        out
    }
}

#[cfg(test)]
mod tests;
