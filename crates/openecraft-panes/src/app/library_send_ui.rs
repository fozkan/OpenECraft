//! Send back… in the *Synchronize library* dialog (roadmap 3.8 PR 3): the library items of the project
//! sent to the folder the dialog compares with, by the rule of `openecraft_core::store::library_send`. The
//! items newer in the project are chosen, a new one only by the user; one the other folder has in a newer or another
//! state is shown and cannot be chosen. One the history does not show to be made from the state in that folder is chosen
//! only by the user, with a warning. Undo of the project does not reach that folder, and the view says so. The
//! choices ([`SendDialog`]) are kept apart from the drawing.

use super::library_items_ui::time_text;
use super::library_sync_ui::{diff_body, folder_of, writes, Source, SyncDialog};
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::fsys::Fs;
use openecraft_core::model::standards::GENERAL;
use openecraft_core::store::library_send::{self, Case, SendPlan, SendRow, Sent};
use openecraft_core::store::library_sync::{self, Field, Side};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The plan of a send and what the user chose.
pub struct SendDialog {
    fs: Fs,
    pub target: PathBuf,
    pub plan: SendPlan,
    project: Side,
    master: Side,
    /// The names of the items to send ([`SendRow::name`]).
    chosen: BTreeSet<String>,
    /// The writes of the project the plan was made for.
    made: (u64, u64),
    /// The row whose diff is shown, with the fields sending it changes there.
    pub shown: Option<(String, Option<Vec<Field>>)>,
}

impl SendDialog {
    /// The plan of a send of the session's project to the folder the sync `dialog` compares with; none for the folder of
    /// the project itself.
    pub fn read(dialog: &SyncDialog, session: &mut Session) -> Result<SendDialog, String> {
        let own = folder_of(session);
        SendDialog::of(Source::read_target(dialog.fs().clone(), own.as_deref(), &dialog.source, dialog.standard(), &|| false)?, session)
    }

    /// [`SendDialog::read`] with the target read already ([`Source::read_target`]).
    pub fn of(target: Source, session: &mut Session) -> Result<SendDialog, String> {
        session.fold_settled();
        let folder = folder_of(session);
        let (fs, target, master) = target.into_parts();
        let project = library_sync::our_side(&*fs, &session.prj, folder.as_deref(), master.standard())?;
        let plan = library_send::plan(&project, &master);
        let chosen = plan.rows.iter().filter(|r| r.by_default()).map(SendRow::name).collect();
        Ok(SendDialog { fs, target, plan, project, master, chosen, made: writes(session), shown: None })
    }

    pub fn is_chosen(&self, row: &SendRow) -> bool {
        self.chosen.contains(&row.name())
    }

    /// Sends the row of the name `name` or leaves it out; one that cannot be sent stays out.
    pub fn choose(&mut self, name: &str, send: bool) {
        if !send {
            self.chosen.remove(name);
        } else if self.plan.rows.iter().any(|r| r.sendable() && r.name() == name) {
            self.chosen.insert(name.to_string());
        }
    }

    /// The number of rows chosen.
    pub fn count(&self) -> usize {
        self.chosen.len()
    }

    /// What the user has to know of the items chosen.
    pub fn warnings(&self) -> Vec<String> {
        self.plan.rows.iter().filter(|r| self.is_chosen(r)).filter_map(SendRow::warning).collect()
    }

    /// Shows what sending the row of the name `name` changes.
    pub fn show(&mut self, name: &str) {
        let row = self.plan.rows.iter().find(|r| r.name() == name);
        self.shown = row.map(|r| (r.name(), library_sync::item_diff(&self.master, &self.project, &r.row)));
    }

    /// Writes the chosen items into the folder. When the project changed since the plan was made, nothing is sent; an item
    /// the folder has in another state than the one shown is kept.
    pub fn send(&self, session: &Session) -> Result<Sent, String> {
        if writes(session) != self.made {
            return Err(super::stale_list().to_string());
        }
        let mut writer = session.writer.beside();
        writer.set_origin(Origin::Editor);
        library_send::send(&self.fs, &self.target, &self.project, &self.plan.choose(|r| self.is_chosen(r)), writer)
    }
}

/// The case of a row as shown.
pub fn case_text(case: Case) -> &'static str {
    match case {
        Case::Newer => tr("Newer in the project"),
        Case::Earlier => tr("Earlier state of the target"),
        Case::New => tr("Only in the project"),
        Case::NewerInMaster => tr("Newer in the target"),
        Case::BothChanged => tr("Changed on both sides"),
        Case::NoHistory => tr("Changed on both sides, no history"),
        Case::RemovedInMaster => tr("Removed in the target"),
        Case::RemovedInProject => tr("Removed in the project"),
    }
}

/// What a click asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendAction {
    Send,
    /// Back to the sync.
    Back,
}

/// The body of the view.
pub fn library_send_body(d: &mut SendDialog, error: Option<&str>, ui: &mut egui::Ui) -> Option<SendAction> {
    let mut action = None;
    ui.label(tr_fmt!("Target: {}", d.target.display()));
    if d.master.standard() != GENERAL {
        ui.label(tr_fmt!("Standard: {}", d.master.standard()));
    }
    ui.colored_label(ui.visuals().warn_fg_color, tr("The items are written into this folder for everyone who uses it. Undo does not take them back there."));
    if let Some(why) = &d.plan.unsure {
        ui.colored_label(ui.visuals().error_fg_color, why);
    }
    if let Some(e) = error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.weak(tr_fmt!("{} library items are the same on both sides.", d.plan.same));
    ui.separator();
    let rows = d.plan.rows.clone();
    if rows.is_empty() {
        ui.label(tr("Nothing to send: the target has every library item of the project as it is."));
    } else {
        let height = (if d.shown.is_some() { (ui.available_height() - 40.0) * 0.5 } else { ui.available_height() - 40.0 }).max(100.0);
        let cols = [
            Column::new("send", tr("Send")).fixed(48.0),
            Column::new("kind", tr("Kind")),
            Column::new("key", tr("Key")),
            Column::new("case", tr("Case")),
            Column::new("project", tr("Project")),
            Column::new("target", tr("Target folder")),
        ];
        let mut table = Table::new(ui, "library_send_grid", &cols).max_height(height);
        let proj_times: Vec<String> = rows.iter().map(|r| r.project_changed().map(time_text).unwrap_or_default()).collect();
        let master_times: Vec<String> = rows.iter().map(|r| r.master_changed().map(time_text).unwrap_or_default()).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    1 => rows.iter().take(500).map(|r| r.row.kind.as_str()).collect(),
                    2 => rows.iter().take(500).map(|r| r.row.key.as_str()).collect(),
                    3 => rows.iter().take(500).map(|r| case_text(r.case)).collect(),
                    4 => proj_times.iter().take(500).map(String::as_str).collect(),
                    5 => master_times.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                1 => table.fit_content(ui, col, rows.iter().map(|r| r.row.kind.as_str())),
                2 => table.fit_content(ui, col, rows.iter().map(|r| r.row.key.as_str())),
                3 => table.fit_content(ui, col, rows.iter().map(|r| case_text(r.case))),
                4 => table.fit_content(ui, col, proj_times.iter().map(String::as_str)),
                5 => table.fit_content(ui, col, master_times.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..rows.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    1 => rows[i].row.kind.as_str(),
                    2 => rows[i].row.key.as_str(),
                    3 => case_text(rows[i].case),
                    4 => proj_times[i].as_str(),
                    5 => master_times[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                let r = &rows[i];
                [(1, r.row.kind.as_str()), (2, r.row.key.as_str()), (3, case_text(r.case)), (4, proj_times[i].as_str()), (5, master_times[i].as_str())]
                    .into_iter()
                    .fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
            }).collect()
        }, |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let r = &rows[i];
            let name = r.name();
            let cell_label = |ui: &mut egui::Ui, txt: &str| {
                let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
                ui.add(label).on_hover_text(txt);
            };
            row.col(|ui| {
                let mut send = d.is_chosen(r);
                let hover = match &r.blocked {
                    Some(why) => why.clone(),
                    None if r.case.sendable() => r.warning().unwrap_or_else(|| tr("Chosen: the item is written into the target with its revisions").to_string()),
                    None => tr("The target's state is never overwritten: synchronize the item first").to_string(),
                };
                if ui.add_enabled(r.sendable(), egui::Checkbox::without_text(&mut send)).on_hover_text(&hover).on_disabled_hover_text(&hover).changed() {
                    d.choose(&name, send);
                }
            });
            row.col(|ui| cell_label(ui, &r.row.kind));
            row.col(|ui| {
                if wrap {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                }
                let selected = d.shown.as_ref().is_some_and(|(n, _)| *n == name);
                if ui.selectable_label(selected, &r.row.key).on_hover_text(&r.row.key).clicked() {
                    d.show(&name);
                }
            });
            row.col(|ui| {
                let txt = case_text(r.case);
                if r.sendable() && r.warning().is_none() {
                    cell_label(ui, txt);
                } else {
                    let rt = egui::RichText::new(txt).color(ui.visuals().warn_fg_color);
                    let label = if wrap { egui::Label::new(rt).wrap() } else { egui::Label::new(rt).truncate() };
                    ui.add(label).on_hover_text(txt);
                }
            });
            row.col(|ui| cell_label(ui, &proj_times[i]));
            row.col(|ui| cell_label(ui, &master_times[i]));
        });
    }
    if let Some((name, fields)) = &d.shown {
        ui.separator();
        diff_body(ui, name, fields.as_deref(), [tr("Target folder"), tr("Project")]);
    }
    ui.separator();
    for warning in d.warnings() {
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(d.count() > 0, egui::Button::new(tr("Send"))).clicked() {
            action = Some(SendAction::Send);
        }
        ui.weak(tr_fmt!("{} of {} items chosen", d.count(), rows.len()));
        if ui.button(tr("Back")).clicked() {
            action = Some(SendAction::Back);
        }
    });
    action
}

#[cfg(test)]
mod tests;
