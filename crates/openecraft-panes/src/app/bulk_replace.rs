//! Bulk replace symbols: a pane that lists the symbols placed in the project (`ops::symbol_types`), the placements of
//! the one chosen by their pages, to be checked or left out, and the symbols that fit all of them
//! (`ops::replacements_for`); the checked placements are drawn with the chosen symbol by the command `update_symbol`,
//! all of them in one undo step. Without a selection on the page, unlike the picker of Replace symbol.

use super::replace_symbol::{category_filter, choice_tiles, choices, matches, Choice, Outside, ReplacedAll};
use openecraft_ui::row_menu::{self, Offered};
use crate::editor::symbol_icon;
use crate::session::Session;
use egui::{RichText, Vec2};
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::*;
use openecraft_core::ops::{self, OfSymbolType};
use openecraft_core::symbols::Category;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::Arc;

/// A symbol placed in the project.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeRow {
    /// Its key without a scale.
    pub key: String,
    pub name: &'static str,
    pub category: Category,
    /// The number of its connection points.
    pub pins: usize,
    /// Its placements.
    pub found: OfSymbolType,
}

/// A placement of the chosen symbol on a page that may change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The index and the id of its page and the full name of the page.
    pub page: usize,
    pub page_id: u64,
    pub page_name: String,
    pub id: u64,
    pub tag: String,
    /// Its connection point designations, `/` between them.
    pub points: String,
    /// The function text of its function.
    pub text: String,
}

/// What the pane shows, made again when the project, the pages held by others or the chosen symbol change.
#[derive(Default)]
struct Listing {
    made: Option<(u64, BTreeSet<u64>, Option<String>)>,
    types: Vec<TypeRow>,
    rows: Vec<Row>,
    choices: Vec<Choice>,
    /// The placements of the chosen symbol that working sections keep.
    outside: Option<Outside>,
}

/// The state of the pane.
#[derive(Default)]
pub struct BulkReplace {
    /// The filter of the placed symbols.
    pub query: String,
    /// The symbol whose placements are replaced (its key without a scale).
    pub source: Option<String>,
    /// The placements left out (page id, symbol id); the others are replaced.
    pub off: BTreeSet<(u64, u64)>,
    /// The search of the symbols to draw them with.
    pub target_query: String,
    /// Only the symbols with as many connection points as the chosen one.
    pub same_pins: bool,
    /// Only the symbols of its function category.
    pub same_category: bool,
    /// The symbol to draw them with.
    pub chosen: Option<String>,
    listing: Listing,
}

/// What the user did in the pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Replace the checked placements with this symbol.
    Replace(String),
    /// Show the placement (page index, id).
    Show(usize, u64),
}

impl Row {
    /// How the list names it: its device tag, connection points and function text, its id without them.
    pub fn label(&self) -> String {
        let parts: Vec<&str> = [self.tag.as_str(), self.points.as_str(), self.text.as_str()].into_iter().filter(|t| !t.is_empty()).collect();
        if parts.is_empty() { format!("#{}", self.id) } else { parts.join(" ") }
    }
}

impl BulkReplace {
    /// Makes the listing again when the project (its `generation`), the pages `held` by other users or kept by working
    /// sections (`sections`) or the chosen symbol changed; a chosen symbol no longer placed is chosen no longer.
    pub fn update(&mut self, prj: &Project, generation: u64, held: &BTreeSet<u64>, sections: &[Arc<ReadOnly>]) {
        let made = Some((generation, held.clone(), self.source.clone()));
        if self.listing.made == made {
            return;
        }
        let mut types: Vec<TypeRow> = ops::symbol_types(prj, held)
            .into_iter()
            .filter_map(|(key, found)| prj.symbol(&key).map(|d| TypeRow { name: d.name, category: d.category, pins: d.pins.len(), key, found }))
            .collect();
        types.sort_by_cached_key(|t| (Category::ALL.iter().position(|c| *c == t.category), tr(t.name).to_lowercase(), t.key.clone()));
        if self.source.as_ref().is_some_and(|k| !types.iter().any(|t| t.key == *k)) {
            self.choose(None);
        }
        let source = self.source.as_ref().and_then(|k| types.iter().find(|t| t.key == *k));
        let rows: Vec<Row> = source
            .map(|t| {
                t.found
                    .placed
                    .iter()
                    .filter_map(|(page, id)| {
                        let pg = prj.pages.get(*page)?;
                        let s = pg.symbols.iter().find(|s| s.id == *id)?;
                        let text = prj.function_of(s).function_text.clone();
                        let points = s.pins.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join("/");
                        Some(Row { page: *page, page_id: pg.id, page_name: openecraft_core::structure::page_full_name(pg), id: *id, tag: s.tag.clone(), points, text })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let choices = source.map(|t| choices(prj, ops::replacements_for(prj, &t.found.placed), Some(t.category))).unwrap_or_default();
        let outside = self.source.as_ref().and_then(|k| Outside::of(prj, k, sections));
        self.listing = Listing { made: Some((generation, held.clone(), self.source.clone())), types, rows, choices, outside };
    }

    /// Chooses the symbol whose placements are replaced: all of them checked, no symbol to draw them with yet.
    pub fn choose(&mut self, key: Option<String>) {
        self.source = key;
        self.off.clear();
        self.chosen = None;
        self.target_query.clear();
        self.same_pins = true;
        self.same_category = true;
    }

    /// The symbols placed in the project, those the filter leaves.
    pub fn types(&self) -> Vec<&TypeRow> {
        self.listing.types.iter().filter(|t| matches(&self.query, &Choice { key: t.key.clone(), name: t.name, category: t.category, letter: String::new(), pins: t.pins, same_category: true })).collect()
    }

    /// The chosen symbol.
    pub fn source_row(&self) -> Option<&TypeRow> {
        self.source.as_ref().and_then(|k| self.listing.types.iter().find(|t| t.key == *k))
    }

    /// The placements of the chosen symbol on pages that may change.
    pub fn rows(&self) -> &[Row] {
        &self.listing.rows
    }

    /// The placements to replace: those not left out.
    pub fn checked(&self) -> Vec<&Row> {
        self.listing.rows.iter().filter(|r| !self.off.contains(&(r.page_id, r.id))).collect()
    }

    /// Checks (`on`) or leaves out the placements `rows`.
    pub fn check<'a>(&mut self, rows: impl IntoIterator<Item = &'a Row>, on: bool) {
        for r in rows {
            if on {
                self.off.remove(&(r.page_id, r.id));
            } else {
                self.off.insert((r.page_id, r.id));
            }
        }
    }

    /// Checks only the placements on page `page` (index).
    pub fn only_page(&mut self, page: usize) {
        self.off = self.listing.rows.iter().filter(|r| r.page != page).map(|r| (r.page_id, r.id)).collect();
    }

    /// The symbols the placements can be drawn with, those the search and the filters leave.
    pub fn shown(&self) -> Vec<&Choice> {
        let pins = self.source_row().map(|t| t.pins);
        self.listing.choices.iter().filter(|c| !self.same_pins || pins.is_none_or(|n| c.pins == n)).filter(|c| !self.same_category || c.same_category).filter(|c| matches(&self.target_query, c)).collect()
    }
}

/// Draws the checked placements of `st` with `key`, by the command `update_symbol` of the drawing plugin: all of them as
/// one undo step (an edit still open committed first). The placements are found again on the open project: those on
/// released pages, generated pages and the pages `held` by other users or working sections stay as they are and are counted, those left
/// out stay too. Refused, changing nothing, without a chosen symbol, without a checked placement, with the plugin
/// switched off and when the command refuses a placement.
pub fn bulk_replace_step(session: &mut Session, plugins: &Plugins, st: &BulkReplace, key: &str, held: &BTreeSet<u64>) -> Result<ReplacedAll, String> {
    let command = plugins.command("update_symbol").ok_or_else(|| tr("The plugin of this command is switched off").to_string())?;
    let source = st.source.as_deref().ok_or_else(|| tr("Choose the symbol to replace").to_string())?;
    let found = ops::of_symbol_type(&session.prj, source, held);
    let targets: Vec<(usize, u64)> = found.placed.iter().copied().filter(|(page, id)| !st.off.contains(&(session.prj.pages[*page].id, *id))).collect();
    if targets.is_empty() {
        return Err(tr("No placement to replace is checked").to_string());
    }
    let batch: openecraft_api::Batch = targets
        .iter()
        .map(|(page, id)| {
            let page = openecraft_core::structure::page_full_name(&session.prj.pages[*page]);
            (command.clone(), json!({ "page": page, "id": id, "symbol": key }).as_object().cloned().unwrap_or_default())
        })
        .collect();
    session.run_batch(plugins, &batch, openecraft_core::engine::Origin::Editor)?;
    Ok(ReplacedAll { replaced: targets.len(), released: found.released, generated: found.generated, held: found.held })
}

/// What the pane did, for the window to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub notice: Option<String>,
    pub error: Option<String>,
    /// The placement to show (page index, id).
    pub jump: Option<(usize, u64)>,
}

/// The pane on the open project of `session` ([`bulk_replace_ui`]): Replace runs [`bulk_replace_step`] and chooses no
/// symbol afterwards, Show gives the placement to turn to. `can_replace`: the project may be changed and the command
/// `update_symbol` is there; `held`: the pages locked by other users or kept by
/// working sections, `sections`: the judges of the latter.
pub fn bulk_replace_pane(ui: &mut egui::Ui, session: &mut Session, plugins: &Plugins, st: &mut BulkReplace, can_replace: bool, held: &BTreeSet<u64>, sections: &[Arc<ReadOnly>]) -> Outcome {
    let act = bulk_replace_ui(ui, &session.prj, session.prj.generation(), st, session.page, can_replace, held, sections);
    let mut out = Outcome::default();
    match act {
        Some(Act::Show(page, id)) => out.jump = Some((page, id)),
        Some(Act::Replace(key)) => match bulk_replace_step(session, plugins, st, &key, held) {
            Ok(done) => {
                let name = session.prj.symbol(&key).map_or(key.clone(), |d| tr(d.name).to_string());
                out.notice = Some(super::replace_symbol::replaced_all_message(&name, &done, st.listing.outside.as_ref()));
                st.choose(None);
            }
            Err(e) => out.error = Some(e),
        },
        None => {}
    }
    out
}

/// The body of the pane: the placed symbols, the placements of the chosen one by their pages and the symbols to draw
/// them with. `page` is the index of the current page; `can_replace` whether the placements may be replaced.
#[allow(clippy::too_many_arguments)]
pub fn bulk_replace_ui(ui: &mut egui::Ui, prj: &Project, generation: u64, st: &mut BulkReplace, page: usize, can_replace: bool, held: &BTreeSet<u64>, sections: &[Arc<ReadOnly>]) -> Option<Act> {
    st.update(prj, generation, held, sections);
    let mut act = None;
    ui.weak(tr("Replaces the symbol of many placements throughout the project in one undo step: choose a placed symbol, check its placements and choose the symbol to draw them with."));
    ui.separator();
    if st.listing.types.is_empty() {
        ui.weak(tr("No symbol that can be replaced is placed in the project."));
        return None;
    }
    let height = (ui.available_height() - 2.0 * ui.spacing().interact_size.y - 16.0).max(160.0);
    let (types_width, rows_width) = (250.0, 270.0);
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), height), egui::Layout::left_to_right(egui::Align::Min), |ui| {
        column(ui, types_width, height, |ui| types_ui(ui, prj, st));
        // A symbol just chosen lists its placements at once.
        st.update(prj, generation, held, sections);
        ui.separator();
        column(ui, rows_width, height, |ui| {
            if let Some(shown) = rows_ui(ui, st, page) {
                act = Some(shown);
            }
        });
        ui.separator();
        let width = ui.available_width().max(200.0);
        column(ui, width, height, |ui| {
            if let Some(key) = targets_ui(ui, prj, st, height).filter(|_| can_replace && !st.checked().is_empty()) {
                act = Some(Act::Replace(key));
            }
        });
    });
    ui.separator();
    ui.horizontal(|ui| {
        let count = st.checked().len();
        let target = st.chosen.clone().filter(|k| st.listing.choices.iter().any(|c| c.key == *k));
        let button = ui.add_enabled(can_replace && count > 0 && target.is_some(), egui::Button::new(tr_fmt!("Replace {} symbols", count)));
        let button = if !can_replace {
            button.on_disabled_hover_text(tr("The plugin of this command is switched off"))
        } else if st.source.is_none() {
            button.on_disabled_hover_text(tr("Choose the symbol to replace"))
        } else if count == 0 {
            button.on_disabled_hover_text(tr("No placement to replace is checked"))
        } else if target.is_none() {
            button.on_disabled_hover_text(tr("Choose the symbol to draw instead"))
        } else {
            button.on_hover_text(tr("The device tag, the designation, the function text, the connection point designations, the properties and the parts stay; the wires follow the connection points in their order."))
        };
        if button.clicked() {
            act = target.clone().map(Act::Replace);
        }
        if let Some(c) = target.as_deref().and_then(|k| prj.symbol(k)) {
            ui.label(tr("New symbol"));
            ui.label(RichText::new(tr(c.name)).strong());
            let note = match st.source_row().map(|t| t.pins) {
                Some(n) if c.pins.len() < n => Some(tr_fmt!("Connection points not on the new symbol, their wires stay open: {}", n - c.pins.len())),
                _ => None,
            };
            if let Some(note) = note {
                ui.colored_label(crate::style::warning(), note);
            }
        }
    });
    act
}

/// A column `width` wide and `height` high, its widgets top down.
fn column(ui: &mut egui::Ui, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

/// The placed symbols with the number of their placements; a click chooses one.
fn types_ui(ui: &mut egui::Ui, prj: &Project, st: &mut BulkReplace) {
    ui.label(RichText::new(tr("Symbol to replace")).strong());
    ui.add(egui::TextEdit::singleline(&mut st.query).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(f32::INFINITY));
    let mut choose = None;
    egui::ScrollArea::vertical().id_salt("bulk_replace_types").auto_shrink([false, false]).show(ui, |ui| {
        for t in st.types() {
            ui.horizontal(|ui| {
                symbol_icon(ui, prj, &t.key, Vec2::new(36.0, 24.0));
                let selected = st.source.as_deref() == Some(t.key.as_str());
                let text = format!("{} ({})", tr(t.name), t.found.total());
                let r = ui.add(egui::Button::selectable(selected, text).truncate()).on_hover_ui(|ui| {
                    ui.label(RichText::new(tr(t.name)).strong());
                    ui.label(RichText::new(&t.key).monospace().weak());
                    ui.label(tr_fmt!("Connection points: {}", t.pins));
                });
                if r.clicked() && !selected {
                    choose = Some(t.key.clone());
                }
            });
        }
    });
    if let Some(key) = choose {
        st.choose(Some(key));
    }
}

/// The placements of the chosen symbol by their pages, each to be checked or left out.
fn rows_ui(ui: &mut egui::Ui, st: &mut BulkReplace, page: usize) -> Option<Act> {
    let Some(t) = st.source_row() else {
        ui.weak(tr("Choose the symbol to replace"));
        return None;
    };
    let outside = st.listing.outside.as_ref();
    let left = t.found.released + t.found.generated + t.found.held.saturating_sub(outside.map_or(0, |o| o.count));
    let outside = outside.map(Outside::label);
    let rows = st.listing.rows.clone();
    let mut act = None;
    ui.label(RichText::new(tr_fmt!("Placements: {} of {} checked", st.checked().len(), rows.len())).strong());
    ui.horizontal(|ui| {
        if ui.small_button(tr("All")).clicked() {
            st.off.clear();
        }
        if ui.small_button(tr("None")).clicked() {
            st.check(&rows, false);
        }
        let here = rows.iter().any(|r| r.page == page);
        if ui.add_enabled(here, egui::Button::new(tr("Current page only")).small()).clicked() {
            st.only_page(page);
        }
    });
    if left > 0 {
        ui.weak(tr_fmt!("{} on released or generated pages or on pages locked by other users stay as they are", left));
    }
    if let Some(text) = outside {
        ui.weak(text);
    }
    egui::ScrollArea::vertical().id_salt("bulk_replace_rows").auto_shrink([false, false]).show(ui, |ui| {
        let mut at = 0;
        while at < rows.len() {
            let end = rows[at..].iter().position(|r| r.page != rows[at].page).map_or(rows.len(), |n| at + n);
            let on_page = &rows[at..end];
            let mut all = on_page.iter().all(|r| !st.off.contains(&(r.page_id, r.id)));
            let label = tr_fmt!("Page {}", on_page[0].page_name);
            if ui.checkbox(&mut all, RichText::new(label).strong()).changed() {
                st.check(on_page, all);
            }
            ui.indent(("bulk_replace_page", on_page[0].page_id), |ui| {
                for r in on_page {
                    let menu = row_menu::begin(ui, ("found", r.page_id, r.id));
                    ui.horizontal(|ui| {
                        let mut on = !st.off.contains(&(r.page_id, r.id));
                        let text = r.label();
                        if ui.checkbox(&mut on, text).offered_switch(tr("Select"), &mut on).changed() {
                            st.check([r], on);
                        }
                        if ui.small_button(tr("Show")).offered(tr("Show")).clicked() {
                            act = Some(Act::Show(r.page, r.id));
                        }
                    });
                    menu.end(ui);
                }
            });
            at = end;
        }
    });
    act
}

/// The symbols the placements can be drawn with; gives the key of one double clicked.
fn targets_ui(ui: &mut egui::Ui, prj: &Project, st: &mut BulkReplace, height: f32) -> Option<String> {
    ui.label(RichText::new(tr("New symbol")).strong());
    let pins = st.source_row().map(|t| t.pins)?;
    if st.listing.choices.is_empty() {
        ui.weak(tr("No other symbol fits these placements"));
        return None;
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.target_query).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(220.0));
        ui.checkbox(&mut st.same_pins, tr_fmt!("Only with {} connection points", pins)).on_hover_text(tr("Symbols with other numbers of connection points move the wires they have in their order"));
        category_filter(ui, &mut st.same_category);
    });
    let shown = st.shown();
    let (mut chosen, mut hovered) = (st.chosen.clone(), None);
    let taken = choice_tiles(ui, prj, &shown, &mut chosen, &mut hovered, "bulk_replace_tiles", (height - 60.0).max(80.0));
    st.chosen = chosen;
    taken
}

#[cfg(test)]
mod tests;
