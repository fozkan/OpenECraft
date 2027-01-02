//! The dialog with the function texts of all functions of a device, to carry one over to the others (roadmap F04.7).

use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::function_texts::{self, FunctionText};
use openecraft_i18n::tr;
use openecraft_ui::table::{Column, Table};

/// A function in the dialog and its text as edited.
#[derive(Clone, Debug)]
pub struct Row {
    pub function: FunctionText,
    pub text: String,
}

/// The dialog for the device `tag`.
#[derive(Clone, Debug)]
pub struct Draft {
    pub tag: String,
    pub rows: Vec<Row>,
    /// Why the last Apply was refused.
    pub error: Option<String>,
    /// The state of the project the rows were read from (`generation` of the session's project).
    seen: u64,
}

/// What the user answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Apply,
    Cancel,
}

impl Draft {
    pub fn new(session: &Session, tag: &str) -> Draft {
        let rows = function_texts::of_device(&session.prj, tag).into_iter().map(|function| Row { text: function.text.clone(), function }).collect();
        Draft { tag: tag.to_string(), rows, error: None, seen: session.prj.generation() }
    }

    /// Reads the functions again when the project changed; what was typed stays. False when the device has none.
    pub fn refresh(&mut self, session: &Session) -> bool {
        if self.seen != session.prj.generation() {
            let mut new = Draft::new(session, &self.tag);
            for row in new.rows.iter_mut().filter(|r| !r.function.released) {
                if let Some(old) = self.rows.iter().find(|o| o.function.id == row.function.id && o.text != o.function.text) {
                    row.text.clone_from(&old.text);
                }
            }
            new.error = self.error.take();
            *self = new;
        }
        !self.rows.is_empty()
    }

    /// Carries the text of the row `from` over to all others, apart from those a released page shows.
    pub fn transfer(&mut self, from: usize) {
        let text = self.rows[from].text.clone();
        self.rows.iter_mut().filter(|r| !r.function.released).for_each(|r| r.text.clone_from(&text));
        self.error = None;
    }

    /// Whether a function would get another text by [`Draft::transfer`].
    pub fn can_transfer(&self, from: usize) -> bool {
        let text = &self.rows[from].text;
        !text.trim().is_empty() && self.rows.iter().any(|r| !r.function.released && r.text != *text)
    }

    /// Enters the texts edited as one undo step, by the command `set_function_texts`.
    pub fn apply(&self, session: &mut Session, plugins: &Plugins) -> Result<(), String> {
        let edited: Vec<_> = self.rows.iter().filter(|r| r.text != r.function.text).map(|r| serde_json::json!({ "id": r.function.id, "text": r.text })).collect();
        if edited.is_empty() {
            return Ok(());
        }
        super::plugins_ui::run_named(session, plugins, "set_function_texts", serde_json::json!({ "tag": self.tag, "texts": edited })).map(|_| ())
    }
}

/// The name of a representation type.
fn representation_title(key: &str) -> &'static str {
    match key {
        "multi_line" => tr("Multi-line"),
        "single_line" => tr("Single-line"),
        "pair_cross_reference" => tr("Pair cross-reference"),
        "overview" => tr("Overview"),
        "pid" => tr("P&I diagram"),
        "fluid" => tr("Fluid power"),
        "topology" => tr("Topology"),
        _ => tr("Functional"),
    }
}

/// The contents of the dialog.
pub fn function_texts_form(ui: &mut egui::Ui, draft: &mut Draft) -> Option<Answer> {
    let mut transfer = None;
    let cols = [
        Column::new("position", tr("Position")),
        Column::new("definition", tr("Function definition")),
        Column::new("pins", tr("Connection points")),
        Column::new("representation", tr("Representation type")),
        Column::new("text", tr("Function text")).min(200.0),
        Column::new("actions", "").fixed(96.0),
    ];
    let mut table = Table::new(ui, "function_texts", &cols).max_height(400.0).scrolled();
    let pins: Vec<String> = draft
        .rows
        .iter()
        .map(|row| {
            let f = &row.function;
            std::iter::once(f.label.as_str()).filter(|l| !l.is_empty()).chain(f.pins.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")
        })
        .collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => draft.rows.iter().take(500).map(|r| r.function.position.as_str()).collect(),
                1 => draft.rows.iter().take(500).map(|r| r.function.definition.as_str()).collect(),
                2 => pins.iter().take(500).map(String::as_str).collect(),
                3 => draft.rows.iter().take(500).map(|r| representation_title(r.function.representation)).collect(),
                4 => draft.rows.iter().take(500).map(|r| if r.text.is_empty() { r.function.inherited.as_str() } else { r.text.as_str() }).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, draft.rows.iter().map(|r| r.function.position.as_str())),
            1 => table.fit_content(ui, col, draft.rows.iter().map(|r| r.function.definition.as_str())),
            2 => table.fit_content(ui, col, pins.iter().map(String::as_str)),
            3 => table.fit_content(ui, col, draft.rows.iter().map(|r| representation_title(r.function.representation))),
            4 => table.fit_content(ui, col, draft.rows.iter().map(|r| if r.text.is_empty() { r.function.inherited.as_str() } else { r.text.as_str() })),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..draft.rows.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => draft.rows[i].function.position.as_str(),
                1 => draft.rows[i].function.definition.as_str(),
                2 => pins[i].as_str(),
                3 => representation_title(draft.rows[i].function.representation),
                4 => draft.rows[i].text.as_str(),
                _ => "",
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    let can: Vec<bool> = (0..draft.rows.len()).map(|i| draft.can_transfer(i)).collect();
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let i = order[row.index()];
        let can_transfer = can[i];
        let entry = &mut draft.rows[i];
        let f = &entry.function;
        row.col(|ui| {
            ui.label(&f.position);
        });
        row.col(|ui| {
            ui.label(&f.definition);
        });
        row.col(|ui| {
            ui.monospace(&pins[i]);
        });
        row.col(|ui| {
            ui.label(representation_title(f.representation));
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                let w = ui.available_width().max(80.0);
                let field = egui::TextEdit::multiline(&mut entry.text).desired_rows(1).desired_width(w).hint_text(f.inherited.as_str());
                ui.add_enabled(!f.released, field).on_disabled_hover_text(tr("The function is on a released page and keeps its text"));
            });
        });
        row.col(|ui| {
            if ui.add_enabled(can_transfer, egui::Button::new(tr("Use for all"))).on_hover_text(tr("Carries this function text over to all other functions of the device")).clicked() {
                transfer = Some(i);
            }
        });
    });
    if let Some(i) = transfer {
        draft.transfer(i);
    }
    if let Some(e) = &draft.error {
        ui.colored_label(crate::style::error(), e);
    }
    ui.separator();
    ui.horizontal(|ui| {
        let apply = ui.button(tr("Apply")).clicked();
        if ui.button(tr("Cancel")).clicked() {
            Some(Answer::Cancel)
        } else {
            apply.then_some(Answer::Apply)
        }
    })
    .inner
}

#[cfg(test)]
mod tests;
