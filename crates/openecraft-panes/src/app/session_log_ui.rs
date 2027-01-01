//! The session log (roadmap F15.5): the messages of the program since it was started, with date and time, their
//! level and how often each came in a row. Errors nobody has looked at yet mark the status bar.

use super::Message;
use crate::style::Level;
use egui::RichText;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::csv_escape;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use openecraft_ui::ui_kit;

/// The most entries kept; the oldest go first.
const MAX_ENTRIES: usize = 2000;

/// A message of the log.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// When it came first and last in a row, ms since 1970 (UTC).
    pub first: u64,
    pub last: u64,
    pub count: u32,
    pub level: Level,
    pub text: String,
    pub detail: String,
}

#[derive(Default)]
pub struct SessionLog {
    pub open: bool,
    entries: Vec<Entry>,
    /// Errors since the pane was last seen.
    unseen: u32,
    /// The lowest level shown.
    pub least: Least,
}

/// The lowest level the pane shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Least {
    #[default]
    All,
    Warnings,
    Errors,
}

impl Least {
    fn shows(self, level: Level) -> bool {
        match self {
            Least::All => true,
            Least::Warnings => matches!(level, Level::Warning | Level::Error),
            Least::Errors => level == Level::Error,
        }
    }
}

/// The level in the CSV file, which is not translated.
fn code(level: Level) -> &'static str {
    match level {
        Level::Info => "info",
        Level::Ok => "done",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

fn title(level: Level) -> &'static str {
    match level {
        Level::Info => tr("Info"),
        Level::Ok => tr("Done"),
        Level::Warning => tr("Warning"),
        Level::Error => tr("Error"),
    }
}

impl SessionLog {
    /// Adds a message that came at `now` (ms since 1970); the same one again in a row only counts.
    pub fn add(&mut self, now: u64, msg: &Message) {
        self.unseen += u32::from(msg.level == Level::Error);
        match self.entries.last_mut() {
            Some(e) if (e.level, &e.text, &e.detail) == (msg.level, &msg.text, &msg.detail) => {
                e.count += 1;
                e.last = now;
            }
            _ => self.entries.push(Entry { first: now, last: now, count: 1, level: msg.level, text: msg.text.clone(), detail: msg.detail.clone() }),
        }
        if self.entries.len() > MAX_ENTRIES {
            self.entries.remove(0);
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The errors that came since the pane was last shown.
    pub fn unseen(&self) -> u32 {
        self.unseen
    }

    /// The errors so far were looked at.
    pub fn seen(&mut self) {
        self.unseen = 0;
    }

    /// The log as CSV, oldest first; the times in UTC.
    pub fn to_csv(&self) -> String {
        let mut out = String::from("First;Last;Count;Level;Message;Detail\n");
        for e in &self.entries {
            let time = openecraft_core::engine::journal::utc_time;
            let cells = [time(e.first), time(e.last), e.count.to_string(), code(e.level).into(), e.text.clone(), e.detail.clone()];
            out.push_str(&cells.map(|c| csv_escape(&c)).join(";"));
            out.push('\n');
        }
        out
    }
}

/// `2026-12-31 14:05:09`, in UTC as all times of the program.
fn shown(ms: u64) -> String {
    openecraft_core::engine::journal::utc_time(ms).chars().take(19).collect::<String>().replace('T', " ")
}

/// Draws the log, the newest message first; the content of a CSV file to save when asked for one.
pub fn session_log_pane(log: &mut SessionLog, ui: &mut egui::Ui) -> Option<String> {
    log.seen();
    let mut export = false;
    ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (least, name) in [(Least::All, tr("All")), (Least::Warnings, tr("Warnings and errors")), (Least::Errors, tr("Errors"))] {
                ui.selectable_value(&mut log.least, least, name);
            }
            export = ui.add_enabled_ui(!log.entries.is_empty(), |ui| icons::text_button(ui, Icon::Download, tr("Export CSV")).clicked()).inner;
        });
    });
    let dark = ui.visuals().dark_mode;
    let entries: Vec<&Entry> = log.entries.iter().rev().filter(|e| log.least.shows(e.level)).collect();
    if entries.is_empty() {
        ui.weak(tr("(no entries)"));
    } else {
        let cols = [
            Column::new("time", tr("Time")),
            Column::new("level", ""),
            Column::new("message", tr("Message")),
        ];
        let mut table = Table::new(ui, "session_log", &cols);
        let times: Vec<String> = entries.iter().map(|e| shown(e.last)).collect();
        let levels: Vec<&str> = entries.iter().map(|e| title(e.level)).collect();
        let msgs: Vec<String> = entries.iter().map(|e| {
            let head = if e.count > 1 { format!("{} ({}×)", e.text, e.count) } else { e.text.clone() };
            if e.detail.is_empty() { head } else { format!("{head}\n{}", e.detail) }
        }).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => times.iter().take(500).map(String::as_str).collect(),
                    1 => levels.iter().take(500).copied().collect(),
                    _ => msgs.iter().take(500).map(String::as_str).collect(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, times.iter().map(String::as_str)),
                1 => table.fit_content(ui, col, levels.iter().copied()),
                _ => table.fit_content(ui, col, msgs.iter().map(String::as_str)),
            }
        }
        let mut order: Vec<usize> = (0..entries.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => times[i].as_str(),
                    1 => levels[i],
                    _ => msgs[i].as_str(),
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                [times[i].as_str(), levels[i], msgs[i].as_str()].iter().enumerate().fold(base_height, |h, (col, txt)| {
                    let Some(&w) = widths.get(col) else { return h };
                    h.max(wrapped_cell_height(ui, txt, &font, w))
                })
            }).collect()
        }, |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let e = entries[i];
            row.col(|ui| {
                ui.add(egui::Label::new(RichText::new(&times[i]).monospace()).truncate())
                    .on_hover_text(tr_fmt!("UTC; first at {}", shown(e.first)));
            });
            row.col(|ui| {
                ui.add(egui::Label::new(RichText::new(levels[i]).color(e.level.color(dark, ui.visuals().text_color()))).truncate());
            });
            row.col(|ui| {
                let label = if wrap {
                    egui::Label::new(&msgs[i]).wrap().sense(egui::Sense::click())
                } else {
                    egui::Label::new(msgs[i].replace('\n', " — ")).truncate().sense(egui::Sense::click())
                };
                let resp = ui.add(label).on_hover_text(&msgs[i]);
                resp.context_menu(|ui| {
                    if ui.button(tr("Copy")).clicked() {
                        let lines = [e.text.as_str(), e.detail.as_str()];
                        ui.ctx().copy_text(lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"));
                        ui.close();
                    }
                });
            });
        });
    }
    export.then(|| log.to_csv())
}

#[cfg(test)]
mod tests;
