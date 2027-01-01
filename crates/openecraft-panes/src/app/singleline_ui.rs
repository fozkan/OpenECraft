//! Single-line and multi-line engineering: the devices of the single-line diagram and
//! the schematic with their status, and the transformation between both.

use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use super::edit_copy;
use crate::session::Session;
use openecraft_core::singleline::{self, Status};
use egui::{Color32, RichText};

#[derive(Default)]
pub struct SingleLineUi {
    pub open: bool,
    /// Result of the last action.
    pub message: String,
}

pub fn status_color(s: Status) -> Color32 {
    match s {
        Status::Planned => crate::style::neutral(),
        Status::Engineered => crate::style::ok(),
        Status::NotInSingleLine => crate::style::warning(),
        Status::Mismatch => crate::style::error(),
    }
}

/// A click of the pane: one undo step each.
pub enum Step {
    /// The schematic of the single-line symbols of the page of the row and the id, on a new page.
    ToMultiline(usize, u64),
    /// The single-line diagram of the power devices after the page of the row and the id, on a new page.
    ToSingleline(usize, u64),
    /// Copies the function texts between both representations where one is empty.
    Synchronize,
}

/// What a step did.
#[derive(Debug, PartialEq)]
pub enum Done {
    /// A page was generated: its index, the symbols and the wires on it.
    Generated(usize, usize, usize),
    /// How many function texts were copied.
    Synchronized(usize),
}

/// Runs the click `step` as one undo step; a refusal gives the reason and changes nothing.
pub fn singleline_step(session: &mut Session, step: Step) -> Result<Done, String> {
    let generate = |session: &mut Session, name: &str, page: usize, id: u64, run: fn(&mut openecraft_core::model::Project, usize) -> Result<singleline::Generated, String>| {
        let mut done = None;
        edit_copy(session, name, |prj| {
            if prj.pages.get(page).map(|p| p.id) != Some(id) {
                return Err(tr("No such page").to_string());
            }
            let g = run(prj, page)?;
            done = Some(Done::Generated(g.page, g.symbols, g.wires));
            Ok(())
        })?;
        Ok(done.unwrap_or(Done::Generated(page, 0, 0)))
    };
    match step {
        Step::ToMultiline(page, id) => generate(session, "singleline_to_multiline", page, id, singleline::to_multiline),
        Step::ToSingleline(page, id) => generate(session, "singleline_to_singleline", page, id, singleline::to_singleline),
        Step::Synchronize => {
            let mut n = 0;
            edit_copy(session, "singleline_synchronize", |prj| {
                n = singleline::synchronize(prj);
                Ok(())
            })?;
            Ok(Done::Synchronized(n))
        }
    }
}

/// The sentence for what a step did; a generated page becomes the current one.
pub fn report(session: &mut Session, done: Result<Done, String>) -> String {
    match done {
        Ok(Done::Generated(page, symbols, wires)) => {
            session.page = page;
            tr_fmt!("{} symbols and {} wires generated on page {}", symbols, wires, session.prj.pages[page].name)
        }
        Ok(Done::Synchronized(n)) => tr_fmt!("{} function texts copied", n),
        Err(e) => e,
    }
}

/// Draws the pane; returns the item a click asked to jump to.
pub fn singleline_pane(session: &mut Session, st: &mut SingleLineUi, ui: &mut egui::Ui) -> Option<(usize, u64)> {
    let mut jump = None;
    let mut step = None;
    ui.scope(|ui| {
        let page = session.page;
        let page_id = session.prj.pages[page].id;
        let page_name = session.prj.pages[page].name.clone();
        let can_edit = !session.prj.pages[page].locked;
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                openecraft_ui::ui_kit::chip_mono(ui, &page_name);
                let multi = ui
                    .add_enabled(can_edit, egui::Button::new(tr("Generate schematic from this page")))
                    .on_hover_text(tr("Multi-line power symbols and conductors for the single-line symbols of the current page, on a new page"));
                if multi.clicked() {
                    step = Some(Step::ToMultiline(page, page_id));
                }
                let single = ui.button(tr("Generate single-line diagram")).on_hover_text(tr("Single-line symbols for the power devices of the schematic that have none yet, on a new overview page"));
                if single.clicked() {
                    step = Some(Step::ToSingleline(page, page_id));
                }
                if ui.button(tr("Synchronize function texts")).on_hover_text(tr("Copies function texts between both representations where one is empty")).clicked() {
                    step = Some(Step::Synchronize);
                }
            });
            ui.weak(tr("Devices are planned with single-line symbols and engineered in the multi-line schematic; both share the device tag."));
            if !st.message.is_empty() {
                ui.label(RichText::new(&st.message).small());
            }
        });
        let idx = openecraft_core::index::Index::build(&session.prj);
        let devices = singleline::devices(&session.prj, &idx);
        if devices.is_empty() {
            ui.weak(tr("No single-line symbols and no power devices in the schematic."));
            return;
        }
        let cols = [
            Column::new("device", tr("Device")),
            Column::new("single", tr("Single-line")),
            Column::new("multi", tr("Schematic")),
            Column::new("status", tr("Status")),
        ];
        let mut table = Table::new(ui, "singleline", &cols);
        let side_text = |side: &Option<(String, (usize, u64))>| match side {
            Some((key, at)) => {
                let name = session.prj.symbol(key).map(|s| tr(s.name)).unwrap_or_default();
                format!("{} ({})", name, session.prj.pages[at.0].name)
            }
            None => "–".to_string(),
        };
        let singles: Vec<String> = devices.iter().map(|d| side_text(&d.single)).collect();
        let multis: Vec<String> = devices.iter().map(|d| side_text(&d.multi)).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => devices.iter().take(500).map(|d| d.tag.as_str()).collect(),
                    1 => singles.iter().take(500).map(String::as_str).collect(),
                    2 => multis.iter().take(500).map(String::as_str).collect(),
                    _ => devices.iter().take(500).map(|d| d.status.title()).collect(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, devices.iter().map(|d| d.tag.as_str())),
                1 => table.fit_content(ui, col, singles.iter().map(String::as_str)),
                2 => table.fit_content(ui, col, multis.iter().map(String::as_str)),
                _ => table.fit_content(ui, col, devices.iter().map(|d| d.status.title())),
            }
        }
        let mut order: Vec<usize> = (0..devices.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => devices[i].tag.as_str(),
                    1 => singles[i].as_str(),
                    2 => multis[i].as_str(),
                    _ => devices[i].status.title(),
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                [devices[i].tag.as_str(), singles[i].as_str(), multis[i].as_str(), devices[i].status.title()]
                    .iter()
                    .enumerate()
                    .fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
            }).collect()
        }, |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let d = &devices[i];
            let menu = row_menu::begin(row_ui, &d.tag);
            row.col(|ui| {
                let label = if wrap { egui::Label::new(&d.tag).wrap() } else { egui::Label::new(&d.tag).truncate() };
                ui.add(label).on_hover_text(&d.tag);
            });
            for (side, text) in [(&d.single, &singles[i]), (&d.multi, &multis[i])] {
                row.col(|ui| {
                    if wrap {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    }
                    match side {
                        Some((_, at)) => {
                            if ui.link(text).offered(text).clicked() {
                                jump = Some(*at);
                            }
                        }
                        None => {
                            ui.weak("–");
                        }
                    }
                });
            }
            row.col(|ui| {
                let text = RichText::new(d.status.title()).color(status_color(d.status));
                let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
                ui.add(label).on_hover_text(d.status.title());
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    });
    if let Some(step) = step {
        let done = singleline_step(session, step);
        st.message = report(session, done);
        ui.ctx().request_repaint();
    }
    jump
}
