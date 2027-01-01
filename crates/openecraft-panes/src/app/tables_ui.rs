//! Table editing window: devices, connections and terminals in a table with a filter,
//! cells edited in place, fill / find and replace for the filtered rows and the CSV
//! round trip through a spreadsheet.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_i18n::{tr, tr_fmt};
use super::edit_copy;
use super::remote_ui::{kept, Answers};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::Project;
use openecraft_core::netlist::Netlist;
use openecraft_core::tables::{self, Imported, TableKind};
use egui::RichText;
use std::collections::HashMap;
use std::sync::Arc;

pub struct TablesUi {
    pub open: bool,
    pub kind: TableKind,
    pub filter: String,
    /// Cells being edited: (row key, column) → text.
    pub buffer: HashMap<(String, usize), String>,
    pub column: usize,
    pub find: String,
    pub replace: String,
    /// Unit of the quantity columns of defined properties, by property key.
    pub units: tables::ViewUnits,
    /// What working sections keep of the rows drawn.
    pub answers: Answers,
}

impl Default for TablesUi {
    fn default() -> Self {
        TablesUi { open: false, kind: TableKind::Devices, filter: String::new(), buffer: HashMap::new(), column: 0, find: String::new(), replace: String::new(), units: tables::ViewUnits::new(), answers: Answers::default() }
    }
}

pub enum Action {
    Export,
    ExportXlsx,
    Import,
    Jump(usize, u64),
}

/// A change of the pane, collected while drawing and run by [`tables_step`] after it: one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The cell of the row with the key and of the column gets the text (a line break written as `\n`).
    Set(String, usize, String),
    /// Finds the text in the column of the rows and replaces it; with no text to find the column is filled.
    Replace { rows: Vec<tables::Row>, column: usize, find: String, replace: String },
}

impl TablesUi {
    /// Shows a kind of rows (from a navigator), filtered.
    pub fn show(&mut self, kind: TableKind, filter: &str) {
        if self.kind != kind {
            self.buffer.clear();
        }
        self.kind = kind;
        self.filter = filter.to_string();
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct TablesOut {
    /// Messages about changed cells and problems.
    pub notices: Vec<String>,
    /// The table as CSV to save (file name, text).
    pub csv: Option<(String, String)>,
    /// The table as a workbook to save (file name, bytes).
    pub xlsx: Option<(String, Vec<u8>)>,
    /// Ask for a file to import into this table.
    pub import: Option<TableKind>,
    /// Select the item (page, id).
    pub jump: Option<(usize, u64)>,
}

/// How many rows of the replacement `step` working sections keep, and why the first of them is read only: found by making it
/// on a copy, as a value may be refused in one row and not in another.
pub fn kept_rows(prj: &Project, open: &Netlist, kind: TableKind, units: &tables::ViewUnits, step: &Step, sections: &[Arc<ReadOnly>]) -> Option<String> {
    let Step::Replace { rows, column, find, replace } = step else { return None };
    let (done, _) = tables::replace(&mut prj.clone(), open, kind, rows, *column, find, replace, units, &|prj, row, column, value| entry(sections, prj, open, kind, row, column, value));
    done.kept.map(rows_stay)
}

/// [`kept_rows`] of the replacement of `find` that `st` has in the rows shown.
fn rows_told(session: &Session, st: &TablesUi, kind: TableKind, answers: &mut Answers, rows: &[&tables::Row], find: &str, sections: &[Arc<ReadOnly>]) -> Option<String> {
    if sections.is_empty() {
        return None;
    }
    let asked = format!("{:?}", (kind.key(), st.column, find, &st.replace, &st.filter, &st.units));
    let told = || vec![kept_rows(&session.prj, &session.analysis.open, kind, &st.units, &replacement(rows, st.column, find, &st.replace), sections)];
    answers.of(session, sections, &asked, told)[0].clone()
}

/// Why each cell of `row` is read only, by column; nothing without sections.
fn kept_cells<'a>(session: &Session, answers: &'a mut Answers, kind: TableKind, row: &tables::Row, editable: &[usize], sections: &[Arc<ReadOnly>]) -> &'a [Option<String>] {
    if sections.is_empty() {
        return &[];
    }
    let why = |c: usize| kept(sections, |l| l.cell(&session.prj, &session.analysis.open, kind, row, c)).filter(|_| editable.contains(&c));
    answers.of(session, sections, &format!("{} {}", kind.key(), row.key), || (0..row.cells.len()).map(|c| why(c).map(str::to_string)).collect())
}

fn rows_stay((n, why): (usize, String)) -> String {
    tr_fmt!("{} rows are read only and stay as they are: {}", n, why)
}

/// Before the cells of a row: the button that shows it in the schematic, and the lock with what keeps cells of it.
fn row_start(ui: &mut egui::Ui, r: &tables::Row, kept: Option<&str>, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if let Some((page, id)) = r.target {
            if icons::button(ui, Icon::SchematicPage, tr("Show in the schematic")).clicked() {
                actions.push(Action::Jump(page, id));
            }
        }
        if let Some(why) = kept {
            ui.label(RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
        }
    });
}

/// `sections`: what working sections keep off the project; their cells are shown read only and left out of a change of
/// many rows.
pub fn tables_pane(session: &mut Session, st: &mut TablesUi, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> TablesOut {
    let kind = st.kind;
    let all = {
        let values = session.values();
        tables::rows_with(&session.prj, &|o, k| values.get(o, k), &session.analysis.netlist, &session.analysis.open, &session.analysis.connections, kind, &st.units)
    };
    let (rows, filter_error) = tables::filter_rows(&session.prj, kind, &all, &st.filter).map_or_else(|e| (Vec::new(), Some(e)), |rows| (rows, None));
    let columns = kind.columns();
    let prop_columns = tables::property_columns(&session.prj, kind, &st.units);
    let total = columns.len() + prop_columns.len();
    let name_of = |c: usize| -> String { columns.get(c).map_or_else(|| prop_columns[c - columns.len()].name.clone(), |col| tr(col.name).to_string()) };
    let column_editable = |c: usize| columns.get(c).map_or_else(|| prop_columns.get(c - columns.len()).is_some_and(|p| p.editable), |col| col.editable);
    let editable: Vec<usize> = (0..total).filter(|&c| column_editable(c)).collect();
    if !editable.contains(&st.column) {
        st.column = editable[0];
    }
    let mut actions: Vec<Action> = Vec::new();
    let mut fill = None;
    let mut answers = std::mem::take(&mut st.answers);
    let mut steps: Vec<Step> = Vec::new();
    ui.scope(|ui| {
        let tabs: Vec<(TableKind, &str)> = TableKind::ALL.iter().map(|&k| (k, k.title())).collect();
        let prev = st.kind;
        openecraft_ui::ui_kit::segmented_tabs(ui, "tables_tabs", &tabs, &mut st.kind);
        if st.kind != prev {
            st.buffer.clear();
        }
        ui.add_space(4.0);
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Filter"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.filter, 140.0));
                filter_error.iter().for_each(|e| drop(ui.colored_label(crate::style::error(), e)));
                ui.label(tr_fmt!("{} of {} rows", rows.len(), all.len()));
                ui.separator();
                if ui.button(tr("Export CSV…")).clicked() {
                    actions.push(Action::Export);
                }
                if ui.button(tr("Export Excel…")).clicked() {
                    actions.push(Action::ExportXlsx);
                }
                if ui.button(tr("Import CSV / Excel…")).on_hover_text(tr("Changed cells of a CSV or Excel file exported here (rows by their key)")).clicked() {
                    actions.push(Action::Import);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Column"));
                egui::ComboBox::from_id_salt("tblcol").selected_text(name_of(st.column)).show_ui(ui, |ui| {
                    for &c in &editable {
                        ui.selectable_value(&mut st.column, c, name_of(c));
                    }
                });
                ui.label(tr("Find"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.find, 110.0));
                ui.label(tr("Replace with"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.replace, 110.0));
                // Told before the change; the rows are counted only while the text is shown.
                let mut tip = |ui: &mut egui::Ui, text: &str, find: &str| {
                    ui.label(text);
                    rows_told(session, st, kind, &mut answers, &rows, find, sections).iter().for_each(|t| drop(ui.label(t)));
                };
                if ui.add_enabled(!st.find.is_empty(), egui::Button::new(tr("Replace"))).on_hover_ui(|ui| tip(ui, tr("In the filtered rows"), &st.find)).clicked() {
                    fill = Some(false);
                }
                if ui.button(tr("Fill")).on_hover_ui(|ui| tip(ui, tr("Sets the column of all filtered rows to the replacement"), "")).clicked() {
                    fill = Some(true);
                }
            });
        });
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new(("tbl", kind.key())).striped(true).num_columns(total + 1).spacing([8.0, 3.0]).show(ui, |ui| {
                ui.label("");
                for c in columns {
                    ui.label(RichText::new(tr(c.name)).strong());
                }
                for c in &prop_columns {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&c.name).strong());
                        if c.units.len() > 1 {
                            egui::ComboBox::from_id_salt(("tbl_unit", &c.key)).selected_text(&c.unit).width(60.0).show_ui(ui, |ui| {
                                for u in &c.units {
                                    if ui.selectable_label(c.unit == *u, *u).clicked() {
                                        st.units.insert(c.key.clone(), u.to_string());
                                    }
                                }
                            });
                        }
                    });
                }
                ui.end_row();
                for r in &rows {
                    let menu = row_menu::begin(ui, (kind.key(), &r.key));
                    let whys = kept_cells(session, &mut answers, kind, r, &editable, sections);
                    let why = |c: usize| whys.get(c).and_then(Option::as_deref);
                    row_start(ui, r, editable.iter().find_map(|&c| why(c)), &mut actions);
                    for (c, cell) in r.cells.iter().enumerate() {
                        if !column_editable(c) || r.locked {
                            ui.label(cell.replace('\n', " "));
                            continue;
                        }
                        if let Some(why) = why(c) {
                            ui.label(cell.replace('\n', " ")).on_hover_text(why);
                            continue;
                        }
                        let id = (r.key.clone(), c);
                        let mut text = st.buffer.get(&id).cloned().unwrap_or_else(|| cell.replace('\n', "\\n"));
                        let width = if c == 0 { 90.0 } else { 130.0 };
                        // The least size: a field in a grid is otherwise no wider than its column was, the heading.
                        let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width).min_size(egui::vec2(width, 0.0)));
                        if resp.changed() {
                            st.buffer.insert(id.clone(), text.clone());
                        }
                        if resp.lost_focus() {
                            if let Some(t) = st.buffer.remove(&id) {
                                if t != cell.replace('\n', "\\n") {
                                    steps.push(Step::Set(r.key.clone(), c, t));
                                }
                            }
                        }
                    }
                    ui.end_row();
                    menu.end(ui);
                }
            });
        });
        ui.weak(tr("Rows on released pages cannot be changed. A line break in a text is written as \\n."));
    });
    st.answers = answers;
    let mut out = TablesOut::default();
    let mut problems: Vec<String> = Vec::new();
    if let Some(fill) = fill {
        steps.push(replacement(&rows, st.column, if fill { "" } else { &st.find }, &st.replace));
    }
    run_steps(session, &st.units, kind, steps, sections, &mut out, &mut problems);
    for a in actions {
        match a {
            Action::Export => out.csv = Some((format!("{}.csv", kind.key()), tables::to_csv(&session.prj, kind, &all))),
            Action::ExportXlsx => out.xlsx = Some((format!("{}.xlsx", kind.key()), tables::to_xlsx(&session.prj, kind, &all))),
            Action::Import => out.import = Some(kind),
            Action::Jump(page, id) => out.jump = Some((page, id)),
        }
    }
    if let Some(p) = problems.first() {
        out.notices.push(if problems.len() > 1 { tr_fmt!("{} (and {} more)", p, problems.len() - 1) } else { p.clone() });
    }
    out
}

/// The replacement in the rows of `rows` that are on no released page.
fn replacement(rows: &[&tables::Row], column: usize, find: &str, replace: &str) -> Step {
    Step::Replace { rows: rows.iter().filter(|r| !r.locked).map(|r| (*r).clone()).collect(), column, find: find.into(), replace: replace.into() }
}

/// Runs the steps collected while drawing; a refused one is a problem to show.
fn run_steps(session: &mut Session, units: &tables::ViewUnits, kind: TableKind, steps: Vec<Step>, sections: &[Arc<ReadOnly>], out: &mut TablesOut, problems: &mut Vec<String>) {
    for step in steps {
        let replace = matches!(step, Step::Replace { .. });
        match tables_step(session, kind, units, step, sections) {
            Ok(done) => {
                problems.extend(done.problems);
                out.notices.extend(done.kept.map(rows_stay));
                if replace {
                    out.notices.push(tr_fmt!("{} cells changed", done.changed));
                }
            }
            Err(e) => problems.push(e),
        }
    }
}

/// Runs the change `step` of the table `kind` (quantities in `units`) as one undo step, an edit still open committed
/// first; a replacement leaves out what `sections` keep. Gives what changed and the problems of single rows. A cell refused, or of a row that is not
/// there any more, changes nothing and makes no step; so does a replace that changes no cell.
pub fn tables_step(session: &mut Session, kind: TableKind, units: &tables::ViewUnits, step: Step, sections: &[Arc<ReadOnly>]) -> Result<Imported, String> {
    let open = session.analysis.open.clone();
    let mut done = Imported::default();
    match step {
        Step::Set(key, column, value) => edit_copy(session, "set_table_cell", |prj| {
            done.changed = usize::from(tables::set_cell(prj, &open, kind, &key, column, &value, units)?);
            Ok(())
        })?,
        Step::Replace { rows, column, find, replace } => edit_copy(session, "replace_in_table", |prj| {
            done = tables::replace(prj, &open, kind, &rows, column, &find, &replace, units, &|prj, row, column, value| entry(sections, prj, &open, kind, row, column, value)).0;
            Ok(())
        })?,
    }
    Ok(done)
}

/// Applies the CSV or Excel file `file` to the table `kind` it was exported from (`tables::apply_file`) as one undo step named
/// `import_table`, from the analysis as it is now, without the cells `sections` keep.
/// A file that is refused as a whole (empty, no key column) changes nothing and makes no step.
pub fn import_csv(session: &mut Session, plugins: &Plugins, kind: TableKind, file: impl AsRef<[u8]>, sections: &[Arc<ReadOnly>]) -> Result<Imported, String> {
    session.analysis_now(plugins);
    let (netlist, open) = (session.analysis.netlist.clone(), session.analysis.open.clone());
    let mut done = Imported::default();
    edit_copy(session, "import_table", |prj| {
        done = tables::apply_file(prj, &netlist, &open, kind, file.as_ref(), &|prj, row, column, value| entry(sections, prj, &open, kind, row, column, value))?;
        Ok(())
    })?;
    Ok(done)
}

fn entry(sections: &[Arc<ReadOnly>], prj: &Project, open: &Netlist, kind: TableKind, row: &tables::Row, column: usize, value: &str) -> Option<String> {
    kept(sections, |l| l.entry(prj, open, kind, row, column, value)).map(str::to_string)
}

/// What [`import_csv`] would leave out of `file`, to be told before it is applied: the number of cells and why. Nothing is
/// read without `sections`; a file that is refused tells nothing.
pub fn import_kept(session: &mut Session, plugins: &Plugins, kind: TableKind, file: &[u8], sections: &[Arc<ReadOnly>]) -> Option<String> {
    if sections.is_empty() {
        return None;
    }
    session.analysis_now(plugins);
    let open = &session.analysis.open;
    let keeps = |prj: &Project, row: &tables::Row, column: usize, value: &str| entry(sections, prj, open, kind, row, column, value);
    let done = tables::apply_file(&mut Project::clone(&session.prj), &session.analysis.netlist, open, kind, file, &keeps).ok()?;
    done.kept.map(|(n, why)| tr_fmt!("{} cells are read only and stay as they are: {}", n, why))
}

/// Asks whether a file is read into a table without the cells `kept` tells about; the answer.
pub fn import_question(ctx: &egui::Context, kept: &str) -> Option<bool> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("import_table_kept")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(kept);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Import the other cells")).clicked() {
                answer = Some(true);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
    });
    answer
}

#[cfg(test)]
mod tests;
