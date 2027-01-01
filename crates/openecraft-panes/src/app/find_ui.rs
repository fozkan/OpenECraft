//! Project-wide find and replace window (Edit › Find, Ctrl+F).

use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{wrapped_cell_height, Column, Table};
use crate::session::Session;
use super::edit_copy;
use crate::dock::{LeftTab, Pane, ToolPane};
use openecraft_core::search::{self, Hit, Kind, Mode, Query};
use egui::RichText;

#[derive(Default)]
pub struct FindUi {
    pub open: bool,
    pub query: Query,
    pub with: String,
    pub hits: Vec<Hit>,
    /// Revision of the history the hits were found in.
    pub rev: u64,
    pub searched: bool,
    /// Only the page shown when the search starts.
    pub this_page: bool,
}

impl FindUi {
    pub fn clear_results(&mut self) {
        self.hits.clear();
        self.rev = 0;
        self.searched = false;
    }
}

pub fn kind_title(k: Kind) -> &'static str {
    match k {
        Kind::Page => tr("Pages"),
        Kind::Device => tr("Devices"),
        Kind::FunctionText => tr("Function texts"),
        Kind::Text => tr("Texts"),
        Kind::WireNumber => tr("Wire numbers"),
        Kind::Terminal => tr("Terminals and pins"),
        Kind::Cable => tr("Cables"),
        Kind::Part => tr("Parts"),
        Kind::Description => tr("Descriptions"),
        Kind::Property => tr("Properties"),
        Kind::Potential => tr("Potentials"),
        Kind::Macro => tr("Macros"),
    }
}

fn mode_title(m: Mode) -> (&'static str, &'static str) {
    match m {
        Mode::Text => (tr("Text"), tr("The text as it is written")),
        Mode::Wildcard => (tr("Wildcards"), tr("* stands for any characters but blanks, ? for one: M1* finds -M1 and -M12, not -KM1")),
        Mode::Regex => (tr("Regular expression"), tr("In the replacement $1 is the first group of the match")),
    }
}

/// The pane that shows a hit without a page: parts in the parts management, cables
/// in the cables, devices and descriptions in the device navigator.
pub fn pane_of(kind: Kind) -> Option<Pane> {
    match kind {
        Kind::Part => Some(Pane::Tool(ToolPane::Parts)),
        Kind::Cable => Some(Pane::Tool(ToolPane::Cables)),
        Kind::Device | Kind::Description => Some(Pane::Navigator(LeftTab::Devices)),
        _ => None,
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct FindOut {
    /// Message about a replacement.
    pub notice: Option<String>,
    /// Select the item (page, id).
    pub jump: Option<(usize, u64)>,
    /// Show the pane of a hit without a page.
    pub show: Option<Pane>,
}

/// A click of the pane that writes: one undo step.
pub enum Step {
    /// Replaces the text of the query by the second text in the project.
    ReplaceAll(Query, String),
}

/// Runs the click `step` as one undo step (an edit still open is committed first); gives how many texts changed. A
/// replacement that finds nothing writes nothing.
pub fn find_step(session: &mut Session, step: Step) -> Result<usize, String> {
    match step {
        Step::ReplaceAll(query, with) => {
            let mut n = 0;
            edit_copy(session, "replace_all", |prj| {
                n = search::replace(prj, &query, &with)?;
                Ok(())
            })?;
            Ok(n)
        }
    }
}

/// How and where to search: the pattern, the page or structure and the kinds.
fn query_options(st: &mut FindUi, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        for m in Mode::ALL {
            let (title, tip) = mode_title(m);
            ui.radio_value(&mut st.query.mode, m, title).on_hover_text(tip);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.query.case_sensitive, tr("Match case"));
        ui.add_enabled(st.query.mode != Mode::Wildcard, egui::Checkbox::new(&mut st.query.whole_word, tr("Whole words")));
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.this_page, tr("Only the current page"));
        ui.label(tr("In the structure"));
        ui.add(egui::TextEdit::singleline(&mut st.query.structure).hint_text("=A1+L1").desired_width(90.0))
            .on_hover_text(tr("Only below these identifiers: devices, terminals and cables by their tag, the rest by its page"));
    });
    ui.horizontal_wrapped(|ui| {
        for k in Kind::ALL {
            let mut on = st.query.kinds.is_empty() || st.query.kinds.contains(&k);
            if ui.checkbox(&mut on, kind_title(k)).changed() {
                if st.query.kinds.is_empty() {
                    st.query.kinds = Kind::ALL.to_vec();
                }
                st.query.kinds.retain(|x| *x != k);
                if on {
                    st.query.kinds.push(k);
                }
                if st.query.kinds.len() == Kind::ALL.len() {
                    st.query.kinds.clear();
                }
            }
        }
    });
}

pub fn find_pane(session: &mut Session, st: &mut FindUi, ui: &mut egui::Ui) -> FindOut {
    let mut search_now = false;
    let mut replace = false;
    let mut jump = None;
    let mut show = None;
    let rev = session.history.rev;
    let mut notice = None;
    ui.scope(|ui| {
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::row_from_right(ui, |ui| {
                search_now |= ui.button(tr("Find")).clicked();
                let w = ui.available_width().max(100.0);
                let r = ui.add(egui::TextEdit::singleline(&mut st.query.text).hint_text(tr("Text to find")).desired_width(w));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    search_now = true;
                }
            });
            query_options(st, ui);
            openecraft_ui::ui_kit::hairline(ui);
            openecraft_ui::ui_kit::row_from_right(ui, |ui| {
                replace = ui
                    .add_enabled(!st.query.text.is_empty(), egui::Button::new(tr("Replace all")))
                    .on_hover_text(tr("Replaces in free texts, function texts, page, device and cable descriptions; released pages stay"))
                    .clicked();
                let w = ui.available_width().max(100.0);
                ui.add(egui::TextEdit::singleline(&mut st.with).hint_text(tr("Replace with")).desired_width(w));
            });
        });
        ui.add_space(6.0);
        if st.searched && st.rev != rev {
            ui.weak(tr("The project changed since the search."));
        }
        if st.searched {
            ui.label(if st.hits.len() == 1 { tr("1 found").to_string() } else { tr_fmt!("{} found", st.hits.len()) });
        }
        if !st.hits.is_empty() {
            let table_columns = [Column::new("type", tr("Type")), Column::new("page", tr("Page")), Column::new("text", tr("Text"))];
            let mut table = Table::new(ui, "find_hits", &table_columns);
            let pages: Vec<String> = st.hits.iter().map(|h| h.page.map(|p| openecraft_core::structure::page_full_name(&session.prj.pages[p])).unwrap_or_default()).collect();
            let types: Vec<&str> = st.hits.iter().map(|h| kind_title(h.kind)).collect();
            if table.fit_all_requested() {
                table.fit_all_content(ui, |column| -> Vec<&str> {
                    match column {
                        0 => types.iter().take(500).copied().collect(),
                        1 => pages.iter().take(500).map(String::as_str).collect(),
                        _ => st.hits.iter().take(500).map(|h| h.text.as_str()).collect(),
                    }
                });
            } else if let Some(column) = table.auto_size_column() {
                match column {
                    0 => table.fit_content(ui, column, types.iter().copied()),
                    1 => table.fit_content(ui, column, pages.iter().map(String::as_str)),
                    _ => table.fit_content(ui, column, st.hits.iter().map(|h| h.text.as_str())),
                }
            }
            let mut order: Vec<usize> = (0..st.hits.len()).collect();
            if let Some(sort) = table.sort() {
                order.sort_by(|&left, &right| {
                    let cell = |i: usize| match sort.column {
                        0 => types[i],
                        1 => pages[i].as_str(),
                        _ => st.hits[i].text.as_str(),
                    };
                    sort.compare(cell(left), cell(right))
                });
            }
            let wrap = table.wrap();
            table.hold_order(ui, &mut order);
            table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                order.iter().map(|&i| {
                    [types[i], pages[i].as_str(), st.hits[i].text.as_str()].iter().enumerate().fold(base_height, |max_h, (col, text)| {
                        let Some(&w) = widths.get(col) else { return max_h };
                        max_h.max(wrapped_cell_height(ui, text, &font, w))
                    })
                }).collect()
            }, |_, _| {}, |row_ui, mut row| {
                let i = order[row.index()];
                let h = &st.hits[i];
                let menu = row_menu::begin(row_ui, (h.page, h.item, &h.text));
                row.col(|ui| {
                    let label = if wrap { egui::Label::new(RichText::new(types[i]).weak()).wrap() } else { egui::Label::new(RichText::new(types[i]).weak()).truncate() };
                    ui.add(label).on_hover_text(types[i]);
                });
                row.col(|ui| {
                    let text = RichText::new(&pages[i]).monospace();
                    let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
                    ui.add(label).on_hover_text(&pages[i]);
                });
                row.col(|ui| {
                    if wrap {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    }
                    match (h.page, pane_of(h.kind)) {
                        (Some(p), _) => {
                            if ui.link(&h.text).on_hover_text(&h.text).offered(tr("Show")).clicked() {
                                jump = Some((p, h.item));
                            }
                        }
                        (None, Some(pane)) => {
                            if ui.link(&h.text).on_hover_text(&h.text).on_hover_text(tr("Not on a page: shows it in its pane")).offered(tr("Show")).clicked() {
                                show = Some(pane);
                            }
                        }
                        (None, None) => {
                            let label = if wrap { egui::Label::new(h.text.as_str()).wrap() } else { egui::Label::new(h.text.replace('\n', " ")).truncate() };
                            ui.add(label).on_hover_text(tr("Not on a page"));
                        }
                    }
                });
                menu.end_at(row_ui, &[row.response().rect]);
            });
        }
    });
    if replace || search_now {
        st.query.pages = if st.this_page { session.prj.pages.get(session.page).map(|p| p.id).into_iter().collect() } else { Vec::new() };
    }
    if replace {
        notice = Some(match find_step(session, Step::ReplaceAll(st.query.clone(), st.with.clone())) {
            Ok(1) => tr("1 text changed").to_string(),
            Ok(n) => tr_fmt!("{} texts changed", n),
            Err(error) => error,
        });
        search_now = true;
    }
    if search_now {
        st.hits = search::find(&session.prj, &st.query).unwrap_or_else(|error| {
            notice = Some(error);
            Vec::new()
        });
        st.rev = session.history.rev;
        st.searched = true;
    }
    FindOut { notice, jump, show }
}
