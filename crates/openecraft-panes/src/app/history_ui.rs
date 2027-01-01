//! History pane (roadmap 4.12): the audit of the history of the open project folder, the author,
//! time, front end and change of every operation kept there, for the whole project, the selected
//! object, a page or a revision. It reads the answer of the tool `project_history`
//! (`journal_history::query`) when a filter changes or on *Refresh*; selecting a change shows its
//! object. The rows ([`rows`]) are kept apart from the drawing.

use super::library_items_ui::{folder, time_text};
use crate::session::Session;
use openecraft_api::builtin::history::DEFAULT_LIMIT;
use openecraft_core::engine::{kind_on, PROJECT};
use openecraft_core::model::Project;
use openecraft_core::store::journal_history::{self, Query};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use serde_json::Value;
use std::path::PathBuf;

/// What the changes are listed of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Project,
    /// The object of this ID.
    Object(u64),
    /// The page of this ID: the page itself and what is on it.
    Page(u64),
}

/// The filters of the pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub scope: Scope,
    /// Only the changes of this author; empty: of all.
    pub author: String,
    /// Only the changes made for the revision of this index (`Project::revisions`).
    pub revision: Option<usize>,
}

/// One change of the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// As written ([`time_text`] shows it).
    pub time: String,
    pub author: String,
    pub front_end: String,
    pub command: String,
    /// The kinds of its operations, each once, in their order.
    pub ops: Vec<String>,
    /// The IDs of the objects (and their pages) its operations touch.
    pub objects: Vec<u64>,
}

/// The rows of an answer with how many matched, the number of broken segments and the day a
/// clean-up dropped the lines before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub rows: Vec<Row>,
    pub matched: usize,
    pub broken: usize,
    pub cleaned_before: Option<String>,
}

#[derive(Default)]
pub struct HistoryUi {
    pub filter: Filter,
    /// The author as typed, taken over when the field is left.
    author: String,
    read: Option<Read>,
}

/// A listing with the folder and the filter it was read for.
struct Read {
    dir: PathBuf,
    filter: Filter,
    listing: Listing,
    /// Whether the object of each row was in the project then ([`target`] is too slow for every frame).
    shown: Vec<bool>,
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct HistoryOut {
    /// Select the page (index) and item (0: the page).
    pub jump: Option<(usize, u64)>,
}

/// The query of the history for `filter` on `prj`: a revision is the time from the date of the
/// revision before (none for the first) to its own date, both days included.
/// shortcut: revisions carry a day, no time, so a change on the day of a release counts for both
/// revisions; take the time of the release line of the history if that is asked for.
pub fn query(prj: &Project, filter: &Filter) -> Query {
    let day = |i: usize| prj.revisions.get(i).map(|r| r.date.trim().to_string()).filter(|d| journal_history::is_day(d));
    let (since, until) = match filter.revision {
        Some(i) => (i.checked_sub(1).and_then(day), day(i)),
        None => (None, None),
    };
    let object = match filter.scope {
        Scope::Project => None,
        Scope::Object(id) | Scope::Page(id) => Some(id),
    };
    let author = Some(filter.author.trim().to_string()).filter(|a| !a.is_empty());
    Query { object, author, since, until, limit: DEFAULT_LIMIT, ..Query::default() }
}

/// The rows of the answer of `project_history` in the order of the changes.
pub fn rows(answer: &Value) -> Listing {
    let text = |l: &Value, key: &str| l[key].as_str().unwrap_or_default().to_string();
    let rows = answer["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            let mut ops: Vec<String> = Vec::new();
            let mut objects: Vec<u64> = Vec::new();
            for op in l["ops"].as_array().into_iter().flatten() {
                let Some((kind, body)) = op.as_object().and_then(|o| o.iter().next()) else { continue };
                if !ops.contains(kind) {
                    ops.push(kind.clone());
                }
                // A compressed op names its objects, a whole one its object and page.
                let ids = body["objects"].as_array().into_iter().flatten().chain([&body["object"], &body["page"]]).filter_map(Value::as_u64);
                for id in ids.filter(|&id| id != PROJECT) {
                    if !objects.contains(&id) {
                        objects.push(id);
                    }
                }
            }
            Row { time: text(l, "time"), author: text(l, "author"), front_end: text(l, "front_end"), command: text(l, "command"), ops, objects }
        })
        .collect();
    Listing {
        rows,
        matched: answer["matched"].as_u64().unwrap_or_default() as usize,
        broken: answer["broken"].as_array().map_or(0, Vec::len),
        cleaned_before: answer["cleaned_before"].as_str().map(str::to_string),
    }
}

/// Where a change of `objects` is shown in `prj`: the page (index) of the first object still there
/// and the object (0 for a page itself).
pub fn target(prj: &Project, objects: &[u64]) -> Option<(usize, u64)> {
    objects.iter().find_map(|&id| {
        prj.pages.iter().position(|pg| pg.id == id).map(|i| (i, 0)).or_else(|| prj.pages.iter().position(|pg| kind_on(pg, id).is_some()).map(|i| (i, id)))
    })
}

/// Draws the pane; `selected` is the single object selected in the editor.
#[allow(clippy::too_many_lines)]
pub fn history_pane(session: &mut Session, st: &mut HistoryUi, selected: Option<u64>, ui: &mut egui::Ui) -> HistoryOut {
    let mut out = HistoryOut::default();
    let Some(dir) = folder(session) else {
        ui.label(tr("The history is kept in a project folder (.oecproj)"));
        return out;
    };
    // The objects and revisions of another project are others.
    if st.read.as_ref().is_some_and(|read| read.dir != dir) {
        *st = HistoryUi::default();
    }
    let page_id = session.prj.pages.get(session.page).map_or(PROJECT, |pg| pg.id);
    let mut refresh = false;
    ui.horizontal_wrapped(|ui| {
        let f = &mut st.filter;
        ui.label(tr("Changes of"));
        let shown = match f.scope {
            Scope::Project => tr("Whole project").to_string(),
            Scope::Object(id) => tr_fmt!("Object {}", id),
            Scope::Page(id) => session.prj.pages.iter().find(|pg| pg.id == id).map_or_else(|| tr_fmt!("Object {}", id), |pg| tr_fmt!("Page {}", pg.name)),
        };
        egui::ComboBox::from_id_salt("history_scope").selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut f.scope, Scope::Project, tr("Whole project"));
            if let Some(pg) = session.prj.pages.get(session.page) {
                ui.selectable_value(&mut f.scope, Scope::Page(page_id), tr_fmt!("Page {}", pg.name));
            }
            ui.add_enabled_ui(selected.is_some(), |ui| {
                if ui.selectable_label(selected.is_some_and(|id| f.scope == Scope::Object(id)), tr("Selected object")).on_disabled_hover_text(tr("Select one object on the page")).clicked() {
                    if let Some(id) = selected {
                        f.scope = Scope::Object(id);
                    }
                }
            });
        });
        ui.label(tr("Revision"));
        let shown = f.revision.and_then(|i| session.prj.revisions.get(i)).map_or_else(|| tr("All").to_string(), |r| r.name.clone());
        egui::ComboBox::from_id_salt("history_revision").selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut f.revision, None, tr("All"));
            for (i, r) in session.prj.revisions.iter().enumerate() {
                ui.selectable_value(&mut f.revision, Some(i), &r.name);
            }
        });
        ui.label(tr("Author"));
        if ui.add(egui::TextEdit::singleline(&mut st.author).hint_text(tr("All")).desired_width(120.0)).lost_focus() {
            f.author.clone_from(&st.author);
        }
        refresh = ui.button(tr("Refresh")).clicked();
    });
    let stale = st.read.as_ref().is_none_or(|read| read.filter != st.filter);
    if refresh || stale {
        // The changes of this session are written to the folder first.
        session.fold_committed();
        let answer = journal_history::query(&*session.file_system(), &dir, &query(&session.prj, &st.filter));
        let listing = rows(&answer);
        let shown = listing.rows.iter().map(|r| target(&session.prj, &r.objects).is_some()).collect();
        st.read = Some(Read { dir, filter: st.filter.clone(), listing, shown });
    }
    let Some(Read { listing, shown, .. }) = &st.read else { return out };
    if listing.broken > 0 {
        ui.colored_label(crate::style::error(), tr_fmt!("{} segments of the history are missing or were changed", listing.broken));
    }
    if let Some(day) = &listing.cleaned_before {
        ui.weak(tr_fmt!("The history before {} was cleaned up", day));
    }
    if listing.rows.is_empty() {
        ui.weak(tr("No changes in the history"));
        return out;
    }
    if listing.matched > listing.rows.len() {
        ui.weak(tr_fmt!("The latest {} of {} changes", listing.rows.len(), listing.matched));
    }
    let cols = [
        Column::new("time", tr("Time")),
        Column::new("author", tr("Author")),
        Column::new("front_end", tr("Front end")),
        Column::new("command", tr("Command")),
        Column::new("ops", tr("Kinds of operations")),
    ];
    let mut table = Table::new(ui, "history", &cols);
    let times: Vec<String> = listing.rows.iter().map(|r| time_text(&r.time)).collect();
    let ops_texts: Vec<String> = listing.rows.iter().map(|r| r.ops.join(", ")).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => times.iter().rev().take(500).map(String::as_str).collect(),
                1 => listing.rows.iter().rev().take(500).map(|r| r.author.as_str()).collect(),
                2 => listing.rows.iter().rev().take(500).map(|r| r.front_end.as_str()).collect(),
                3 => listing.rows.iter().rev().take(500).map(|r| r.command.as_str()).collect(),
                _ => ops_texts.iter().rev().take(500).map(String::as_str).collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, times.iter().map(String::as_str)),
            1 => table.fit_content(ui, col, listing.rows.iter().map(|r| r.author.as_str())),
            2 => table.fit_content(ui, col, listing.rows.iter().map(|r| r.front_end.as_str())),
            3 => table.fit_content(ui, col, listing.rows.iter().map(|r| r.command.as_str())),
            _ => table.fit_content(ui, col, ops_texts.iter().map(String::as_str)),
        }
    }
    // Newest first by default.
    let mut order: Vec<usize> = (0..listing.rows.len()).rev().collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => times[i].as_str(),
                1 => listing.rows[i].author.as_str(),
                2 => listing.rows[i].front_end.as_str(),
                3 => listing.rows[i].command.as_str(),
                _ => ops_texts[i].as_str(),
            };
            sort.compare(cell(a), cell(b))
        });
    }
    let wrap = table.wrap();
    table.hold_order(ui, &mut order);
    table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        order.iter().map(|&i| {
            let r = &listing.rows[i];
            [times[i].as_str(), r.author.as_str(), r.front_end.as_str(), r.command.as_str(), ops_texts[i].as_str()]
                .iter()
                .enumerate()
                .fold(base_height, |h, (c, txt)| {
                    let Some(&w) = widths.get(c) else { return h };
                    h.max(wrapped_cell_height(ui, txt, &font, w))
                })
        }).collect()
    }, |_, _| {}, |_, mut row| {
        let i = order[row.index()];
        let r = &listing.rows[i];
        let is_shown = shown[i];
        let cell_label = |ui: &mut egui::Ui, text: &str| {
            let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
            ui.add(label).on_hover_text(text);
        };
        row.col(|ui| {
            if is_shown {
                let link = ui.link(&times[i]).on_hover_text(tr("Show the object of the change"));
                if link.clicked() {
                    out.jump = target(&session.prj, &r.objects);
                }
                link.context_menu(|ui| {
                    if ui.button(tr("Show")).clicked() {
                        out.jump = target(&session.prj, &r.objects);
                        ui.close();
                    }
                });
            } else {
                cell_label(ui, &times[i]);
            }
        });
        row.col(|ui| cell_label(ui, &r.author));
        row.col(|ui| cell_label(ui, &r.front_end));
        row.col(|ui| cell_label(ui, &r.command));
        row.col(|ui| cell_label(ui, &ops_texts[i]));
    });
    out
}

#[cfg(test)]
mod tests;
