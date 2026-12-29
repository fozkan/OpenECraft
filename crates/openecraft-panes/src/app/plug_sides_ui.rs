//! The lines of the plugs, one for each side of a pin (F08.17): the table that the plug window and the list of
//! the Strips / plugs pane draw with the columns of a view of the root `plug_side`, the menu that chooses the
//! columns ([`super::pane_views::set_columns`] stores them with the view), and the list itself.

use super::navigator::free_entry;
use super::pane_views::{self, PaneViews};
use super::plc_pane::PlacesOut;
use super::plugs_ui::kind_text;
use super::properties_ui::key_picker;
use super::remote_ui::kept as why_kept;
use crate::editor::PlacePayload;
use crate::session::Session;
use egui::RichText;
use openecraft_api::params::text;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::forms::{ReportColumn, ReportRoot, ViewDef};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::parts::PinSide;
use openecraft_core::plugs;
use openecraft_core::properties::{self, ObjectClass};
use openecraft_core::symbols::PinKind;
use openecraft_i18n::{tr, tr_fmt, Lang};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_view::{PlugSide, Row, ViewParams};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Width of a column of the relative width 1.
const COLUMN: f32 = 90.0;
const GAP: f32 = 8.0;

/// Lines with the texts of their columns, made once for a state of the project.
#[derive(Default)]
pub struct Lines {
    pub sides: Vec<PlugSide>,
    pub cells: Vec<Vec<String>>,
}

impl Lines {
    pub fn new(prj: &Project, columns: &[ReportColumn], rows: &[Row]) -> Lines {
        let def = ViewDef { columns: columns.to_vec(), ..Default::default() };
        // The columns of properties are read without a walk through the pages.
        let _kept = properties::keep_device_symbols(prj);
        let mut lines = Lines::default();
        for (row, side) in rows.iter().filter_map(|r| Some((r, r.plug_side()?))) {
            let mut cells = openecraft_view::cells(prj, &def, row);
            for (cell, _) in cells.iter_mut().zip(columns).filter(|(_, c)| c.format.trim() == "plug.side") {
                *cell = openecraft_view::side_title(side.row.side).to_string();
            }
            lines.sides.push(side.clone());
            lines.cells.push(cells);
        }
        lines
    }

    /// Orders the lines by the texts of the column `by.0`, downwards with `by.1`.
    fn sort(&mut self, by: (usize, bool)) {
        let mut lines: Vec<(PlugSide, Vec<String>)> = std::mem::take(&mut self.sides).into_iter().zip(std::mem::take(&mut self.cells)).collect();
        let key = |cells: &[String]| cells.get(by.0).cloned().unwrap_or_default();
        lines.sort_by(|a, b| {
            let order = natural_cmp(&key(&a.1), &key(&b.1));
            if by.1 { order.reverse() } else { order }
        });
        (self.sides, self.cells) = lines.into_iter().unzip();
    }
}

/// The columns of a view of sides; those of the shipped one for a view that names none.
pub fn columns_of(def: &ViewDef) -> Vec<ReportColumn> {
    if def.columns.is_empty() { openecraft_view::shipped().into_iter().find(|v| v.root == ReportRoot::PlugSide).map(|v| v.columns).unwrap_or_default() } else { def.columns.clone() }
}

/// The names of the columns and a menu of properties: gives the columns when the user changed them. At least one stays.
pub fn columns_menu(ui: &mut egui::Ui, prj: &Project, columns: &[ReportColumn], can: bool) -> Option<Vec<ReportColumn>> {
    let offered = openecraft_view::side_columns();
    let place = |c: &ReportColumn| offered.iter().position(|o| o.format == c.format.trim()).unwrap_or(usize::MAX);
    let mut chosen = None;
    let menu = ui.add_enabled_ui(can, |ui| {
        ui.menu_button(tr("Columns"), |ui| {
            for c in offered.iter().chain(columns.iter().filter(|c| place(c) == usize::MAX)) {
                let at = columns.iter().position(|x| x.format.trim() == c.format.trim());
                let mut on = at.is_some();
                if !ui.add_enabled(!on || columns.len() > 1, egui::Checkbox::new(&mut on, text(&c.header))).changed() {
                    continue;
                }
                let mut changed = columns.to_vec();
                match at {
                    Some(at) => _ = changed.remove(at),
                    None => changed.insert(columns.iter().position(|x| place(x) > place(c)).unwrap_or(columns.len()), c.clone()),
                }
                chosen = Some(changed);
            }
        });
        if let Some(key) = key_picker(ui, prj, &[ObjectClass::Function, ObjectClass::Device], false, tr("Add property")) {
            let header = properties::def(prj, &key).map_or_else(|| key.clone(), |d| d.title().to_string());
            chosen = Some(columns.iter().cloned().chain([ReportColumn { header: header.into(), format: key, ..Default::default() }]).collect());
        }
    });
    menu.response.on_disabled_hover_text(tr("The plugin of this command is switched off"));
    chosen
}

/// A table of `lines` of one height below the headers of `columns`, of which only those on screen and the one typed in are drawn:
/// `cell` draws the column `Some(c)` of a line, and before them its place of the width `lead` with `None`. Gives the
/// header clicked; `sorted` marks the one sorted by.
pub fn table(ui: &mut egui::Ui, id: &str, columns: &[ReportColumn], sorted: Option<(usize, bool)>, lead: f32, lines: &[PlugSide], cell: &mut dyn FnMut(&mut egui::Ui, usize, Option<usize>)) -> Option<usize> {
    let mut clicked = None;
    egui::ScrollArea::horizontal().id_salt(id).auto_shrink([false, true]).show(ui, |ui| {
        let height = ui.spacing().interact_size.y + 4.0;
        let widths: Vec<f32> = columns.iter().map(|c| COLUMN * if c.width > 0.0 { c.width } else { 1.0 }).collect();
        let width = lead + widths.iter().map(|w| w + GAP).sum::<f32>();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height * (lines.len() + 1) as f32), egui::Sense::hover());
        let clip = ui.clip_rect();
        let on_screen = |line: usize| {
            let top = rect.top() + height * line as f32;
            top <= clip.bottom() && top + height >= clip.top()
        };
        // A line typed in stays drawn when it is scrolled away, else its text would be lost.
        let typed = ui.scope_id().with("typed");
        let held = ui.data_mut(|d| d.remove_temp::<usize>(typed)).filter(|_| ui.memory(|m| m.focused().is_some()));
        // Line 0 holds the headers.
        for line in (0..=lines.len()).filter(|l| on_screen(*l) || held == Some(*l)) {
            let top = rect.top() + height * line as f32;
            if line > 0 && line % 2 == 0 {
                ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(width, height)), 0.0, ui.visuals().faint_bg_color);
            }
            let menu = line.checked_sub(1).map(|l| &lines[l].row).map(|r| row_menu::begin(ui, ("side", &r.plug, &r.label, r.side.name())));
            let mut left = rect.left();
            for (c, w) in std::iter::once((None, lead)).chain(widths.iter().enumerate().map(|(c, w)| (Some(c), *w))) {
                let place = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(w, height));
                left += w + if c.is_some() { GAP } else { 0.0 };
                // An id of its own, which does not change with the lines drawn before it.
                let mut ui = ui.new_child(egui::UiBuilder::new().scope_id(ui.scope_id().with((line, c))).max_rect(place).layout(egui::Layout::left_to_right(egui::Align::Center)));
                ui.set_clip_rect(clip.intersect(place));
                match (line, c) {
                    (0, None) => {}
                    (0, Some(c)) => {
                        let arrow = match sorted {
                            Some((by, down)) if by == c => if down { " ⏷" } else { " ⏶" },
                            _ => "",
                        };
                        if ui.add(egui::Button::new(RichText::new(format!("{}{arrow}", text(&columns[c].header))).strong()).frame(false)).clicked() {
                            clicked = Some(c);
                        }
                    }
                    _ => cell(&mut ui, line - 1, c),
                }
                let focus = ui.memory(|m| m.focused()).and_then(|id| ui.ctx().read_response(id));
                if focus.is_some_and(|r| place.contains(r.rect.center())) {
                    ui.data_mut(|d| d.insert_temp(typed, line));
                }
            }
            if let Some(menu) = menu {
                menu.end_at(ui, &[egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(width, height))]);
            }
        }
    });
    clicked
}

/// A cell that only shows its text, in full when the mouse is on it.
pub fn text_cell(ui: &mut egui::Ui, text: &str) {
    if !text.is_empty() {
        ui.add(egui::Label::new(text).truncate()).on_hover_text(text);
    }
}

/// A text that leads to the symbol of a side; one without a symbol is dragged by it into the page, unless `shut` says why not,
/// and an empty text says there what is missing. `offer`: the menu of the line leads there too.
pub fn place_cell(ui: &mut egui::Ui, s: &PlugSide, shown: &str, shut: Option<&str>, offer: bool, out: &mut PlacesOut) {
    let r = &s.row;
    if let Some(place) = s.place() {
        let link = ui.link(shown);
        let link = if offer { link.offered(tr("Show")) } else { link };
        if link.clicked() {
            out.jump = Some(place);
        }
        return;
    }
    // A pin with both sides open is placed as one symbol.
    let kind = r.open.unwrap_or(match (r.both, r.side) {
        (true, _) => PinKind::Pair,
        (_, PinSide::Male) => PinKind::Male,
        (_, PinSide::Female) => PinKind::Female,
    });
    let payload = PlacePayload { symbol: plugs::pin_symbol(kind), tag: r.plug.clone(), label: r.label.clone(), pins: Vec::new() };
    let shown = if !shown.is_empty() {
        shown.to_string()
    } else if r.open.is_some() {
        tr_fmt!("Not placed: {}", kind_text(&[kind])).to_string()
    } else {
        tr("spare").to_string()
    };
    if free_entry(ui, (r.side.name(), &r.plug, &r.label), payload.clone(), shown, shut) {
        out.place = Some(payload);
    }
}

/// The list of the sides of all plugs: the rows of the view chosen, filtered by its inputs and sorted by a header.
#[derive(Default)]
pub struct SidesList {
    def: ViewDef,
    columns: Vec<ReportColumn>,
    /// The texts typed, by the name of the input.
    pub inputs: BTreeMap<String, String>,
    /// The column sorted by, downwards with `true`; none: the order of the view.
    pub sort: Option<(usize, bool)>,
    /// Drawn since the last [`SidesList::update`]: a hidden list asks for nothing.
    shown: bool,
    /// What the lines were last made for: the project, its analysis, the language and the inputs.
    asked: Option<(u64, u64, Lang, BTreeMap<String, String>)>,
    pub groups: Vec<(String, Lines)>,
    error: Option<String>,
    /// The columns can be stored with a view.
    can_store: bool,
}

/// What a click in the list asks for.
#[derive(Default)]
pub struct SidesOut {
    pub places: PlacesOut,
    /// The view shown with other columns ([`pane_views::set_columns`]).
    pub columns: Option<(ViewDef, Vec<ReportColumn>)>,
}

impl SidesList {
    /// Brings the lines up to date, if the list was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::PlugSide);
        self.can_store = can_store(plugins, &session.prj, &def);
        let inputs: BTreeMap<String, String> = self.inputs.iter().filter(|(name, _)| def.inputs.iter().any(|i| i.name == **name)).map(|(n, t)| (n.clone(), t.clone())).collect();
        let asked = Some((session.prj.generation(), session.analysis.id, openecraft_i18n::lang(), inputs.clone()));
        if self.def == def && self.asked == asked {
            return;
        }
        if self.def.columns != def.columns {
            self.sort = None;
        }
        (self.columns, self.asked) = (columns_of(&def), asked);
        let found = session.view(plugins, &def.name, &ViewParams { inputs, ..Default::default() }).map(|(tree, rows)| {
            let of = |at: Vec<usize>| at.into_iter().map(|i| rows.rows[i].clone()).collect::<Vec<Row>>();
            (pane_views::groups(&def, &tree, &[]).into_iter().map(|(heading, at)| (heading, of(at))).collect::<Vec<_>>(), rows.error.clone())
        });
        self.def = def;
        (self.groups, self.error) = match found {
            Ok((groups, error)) => (groups.into_iter().map(|(heading, rows)| (heading, Lines::new(&session.prj, &self.columns, &rows))).collect(), error),
            Err(e) => (Vec::new(), Some(e)),
        };
        if let Some(by) = self.sort {
            self.groups.iter_mut().for_each(|g| g.1.sort(by));
        }
    }

    /// Draws the list. `sections`: what working sections keep off the project, with the reason.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, sections: &[Arc<ReadOnly>]) -> SidesOut {
        let mut out = SidesOut::default();
        self.shown = true;
        ui.horizontal_wrapped(|ui| {
            for i in &self.def.inputs {
                let typed = self.inputs.entry(i.name.clone()).or_default();
                ui.add(egui::TextEdit::singleline(typed).hint_text(text(&i.label)).desired_width(140.0));
            }
            let chosen = columns_menu(ui, &session.prj, &self.columns, self.can_store);
            out.columns = chosen.map(|c| (self.def.clone(), c));
        });
        if self.asked.as_ref().is_none_or(|a| (a.0, a.1) != (session.prj.generation(), session.analysis.id) || self.def.inputs.iter().any(|i| a.3.get(&i.name).map_or("", String::as_str) != self.inputs.get(&i.name).map_or("", String::as_str))) {
            // The lines follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        if let Some(e) = &self.error {
            ui.label(e.as_str());
        } else if self.groups.iter().all(|g| g.1.sides.is_empty()) {
            ui.weak(tr("(no entries)"));
        }
        let (places, mut clicked) = (&mut out.places, None);
        for (n, (heading, lines)) in self.groups.iter().enumerate() {
            pane_views::headed(ui, n, heading, |ui| {
                let columns = &self.columns;
                let leads = |c: &ReportColumn| matches!(c.format.trim(), "plug.location" | "plug.pin");
                // One entry for the two columns that lead to the place.
                let first = columns.iter().position(leads);
                let by = table(ui, &format!("plug_sides_{n}"), columns, self.sort, 0.0, &lines.sides, &mut |ui, line, c| {
                    let Some(c) = c else { return };
                    let (s, shown) = (&lines.sides[line], &lines.cells[line][c]);
                    // The pin leads there too: the column of the location can be hidden or out of sight.
                    if leads(&columns[c]) {
                        place_cell(ui, s, shown, why_kept(sections, |l| l.symbols(&s.row.plug)), first == Some(c), places);
                    } else {
                        text_cell(ui, shown);
                    }
                });
                clicked = clicked.or(by);
            });
        }
        if let Some(c) = clicked {
            let by = (c, self.sort.is_some_and(|(by, down)| by == c && !down));
            self.sort = Some(by);
            self.groups.iter_mut().for_each(|g| g.1.sort(by));
        }
        out
    }
}

/// Whether the columns of `def` can be stored: with the command that stores views, and a view that exists.
pub fn can_store(plugins: &Plugins, prj: &Project, def: &ViewDef) -> bool {
    plugins.command("define_view").is_some() && plugins.view_of(prj, &def.name).is_some()
}

#[cfg(test)]
mod tests;
