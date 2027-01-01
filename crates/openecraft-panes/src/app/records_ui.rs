//! The records of plugins (roadmap 2.47) in Plugin panes: a table per kind, a row per record and a column per field,
//! edited with the commands `set_record` and `delete_record`.

use openecraft_core::model::records::{FieldKind, RecordKind};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{wrapped_cell_height, Column, Table};
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The cell being typed in: the record, the field and the text.
pub type Cell = Option<(u64, String, String)>;

/// The kinds of records to choose from by key: those of the plugins, and those of the project whose plugin is missing.
pub fn kinds(plugins: &openecraft_api::Plugins, prj: &Project) -> BTreeMap<String, (RecordKind, bool)> {
    let mut all: BTreeMap<String, (RecordKind, bool)> = prj.record_kinds.iter().map(|(key, kind)| (key.clone(), (kind.clone(), false))).collect();
    for (key, kind) in plugins.record_kinds() {
        let newer = all.get(&key).filter(|(p, _)| p.version > kind.version).map(|(p, _)| p.clone());
        all.insert(key, (newer.unwrap_or(kind), true));
    }
    all
}

/// The title of the kind `key`.
pub fn title<'a>(key: &'a str, kind: &'a RecordKind) -> &'a str {
    if kind.title.is_empty() { key } else { &kind.title }
}

/// A value as its cell shows it; an object by its device tag, else its ID.
pub fn cell_text(prj: &Project, kind: FieldKind, value: Option<&Value>) -> String {
    match (kind, value) {
        (_, None | Some(Value::Null)) => String::new(),
        (FieldKind::Object, Some(v)) => {
            let id = v.as_u64().unwrap_or_default();
            let tag = prj.names.iter().find(|(_, x)| **x == id).map(|(tag, _)| tag.to_string());
            tag.unwrap_or_else(|| if id == 0 { String::new() } else { id.to_string() })
        }
        (_, Some(Value::String(s))) => s.clone(),
        (_, Some(Value::Array(l))) => l.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).collect::<Vec<_>>().join("; "),
        (_, Some(v)) => v.to_string(),
    }
}

/// The value typed into a cell; nothing typed removes the value.
pub fn cell_value(prj: &Project, kind: FieldKind, text: &str) -> Result<Value, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(Value::Null);
    }
    match kind {
        FieldKind::Text => Ok(text.into()),
        FieldKind::Number => {
            let number = t.parse::<i64>().map(Value::from).ok().or_else(|| t.replace(',', ".").parse::<f64>().ok().and_then(serde_json::Number::from_f64).map(Value::Number));
            number.ok_or_else(|| tr_fmt!("{} is not a number", t))
        }
        FieldKind::Flag => Ok((t == "true").into()),
        FieldKind::List => Ok(t.split(';').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().into()),
        FieldKind::Object => prj.names.get(t).copied().or_else(|| t.parse().ok()).map(Value::from).ok_or_else(|| tr_fmt!("No device or object {}", t)),
    }
}

/// The table of the kind `key`; `editable`: its plugin is there and the user may change the project. Answers the command
/// to run with its arguments, or what is wrong with the value typed.
pub fn table(ui: &mut egui::Ui, cell: &mut Cell, prj: &Project, key: &str, kind: &RecordKind, editable: bool) -> Option<Result<(&'static str, Value), String>> {
    let mut out = None;
    if ui.add_enabled(editable, egui::Button::new(tr("New record"))).clicked() {
        out = Some(Ok(("set_record", json!({ "kind": key, "fields": {} }))));
    }
    let records: Vec<_> = prj.records.iter().filter(|(_, r)| r.kind == key).collect();
    if records.is_empty() {
        ui.weak(tr("(no entries)"));
        return out;
    }
    let fields: Vec<(&String, _)> = kind.fields.iter().collect();
    let mut columns: Vec<Column> = fields.iter().map(|(name, field)| Column::new(name.as_str(), if field.title.is_empty() { name.as_str() } else { field.title.as_str() })).collect();
    columns.push(Column::new("_delete", "").fixed(96.0));
    let mut table = Table::new(ui, ("plugin_records", key), &columns);
    let shown_rows: Vec<Vec<String>> = records.iter().map(|(_, record)| {
        fields.iter().map(|(name, field)| cell_text(prj, field.kind, record.fields.get(*name))).collect()
    }).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |column| -> Vec<&str> {
            if column >= fields.len() {
                Vec::new()
            } else {
                shown_rows.iter().take(500).map(|row| row[column].as_str()).collect()
            }
        });
    } else if let Some(column) = table.auto_size_column().filter(|&column| column < fields.len()) {
        table.fit_content(ui, column, shown_rows.iter().map(|row| row[column].as_str()));
    }
    let mut order: Vec<usize> = (0..records.len()).collect();
    if let Some(sort) = table.sort().filter(|sort| sort.column < fields.len()) {
        order.sort_by(|&left, &right| sort.compare(&shown_rows[left][sort.column], &shown_rows[right][sort.column]));
    }
    // By the record and not by the row, which another record takes when the rows are sorted again.
    let edit_id = |id: u64, name: &str| egui::Id::unique(("plugin_record", key, id, name));
    let wrap = table.wrap();
    let draft_snap = if wrap { cell.clone() } else { None };
    table.hold_order(ui, &mut order);
    table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let pad_x = (ui.spacing().button_padding.x * 2.0 + 4.0).max(8.0);
        let pad_y = (ui.spacing().button_padding.y * 2.0 + 4.0).max(6.0);
        order.iter().map(|&idx| {
            let id = *records[idx].0;
            fields.iter().enumerate().fold(base_height, |max_h, (col, (name, field))| {
                if field.kind == FieldKind::Flag {
                    return max_h;
                }
                let Some(&w) = widths.get(col) else { return max_h };
                let text = draft_snap.as_ref().filter(|(r, f, _)| *r == id && f == *name).map_or(shown_rows[idx][col].as_str(), |(_, _, t)| t.as_str());
                max_h.max(wrapped_cell_height(ui, text, &font, (w - pad_x).max(16.0)) + pad_y)
            })
        }).collect()
    }, |_, _| {}, |row_ui, mut row| {
        let idx = order[row.index()];
        let (&id, record) = records[idx];
        let menu = row_menu::begin(row_ui, ("record", id));
        for (col, (name, field)) in fields.iter().enumerate() {
            row.col(|ui| {
                let value = record.fields.get(*name);
                let set = |v: Value| Ok(("set_record", json!({ "id": id, "fields": { name.as_str(): v } })));
                if field.kind == FieldKind::Flag {
                    let mut on = value.and_then(Value::as_bool).unwrap_or_default();
                    if ui.add_enabled(editable, egui::Checkbox::without_text(&mut on)).changed() {
                        out = Some(set(on.into()));
                    }
                    return;
                }
                let shown = &shown_rows[idx][col];
                let typed = cell.as_ref().filter(|(r, f, _)| *r == id && f == *name).map(|(_, _, t)| t.clone());
                let mut text = typed.unwrap_or_else(|| shown.clone());
                let r = if wrap {
                    ui.add_enabled(editable, egui::TextEdit::multiline(&mut text).id(edit_id(id, name.as_str())).return_key(None::<egui::KeyboardShortcut>).desired_rows(1).desired_width(ui.available_width()))
                } else {
                    ui.add_enabled(editable, egui::TextEdit::singleline(&mut text).id(edit_id(id, name.as_str())).desired_width(ui.available_width()))
                };
                if wrap && r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    r.surrender_focus();
                }
                if r.lost_focus() {
                    *cell = None;
                    if text != *shown {
                        out = Some(cell_value(prj, field.kind, &text).and_then(set));
                    }
                } else if r.changed() {
                    *cell = Some((id, (*name).clone(), text));
                }
            });
        }
        row.col(|ui| {
            if ui.add_enabled(editable, egui::Button::new(tr("Delete"))).offered(tr("Delete")).clicked() {
                out = Some(Ok(("delete_record", json!({ "id": id }))));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    // A cell that was scrolled out of the table is no longer drawn and loses the focus unseen: what was typed is kept.
    let left = cell.as_ref().is_some_and(|(id, name, _)| !ui.memory(|m| m.has_focus(edit_id(*id, name.as_str()))));
    if left && out.is_none() {
        if let Some((id, name, text)) = cell.take() {
            if let Some(field) = kind.fields.get(&name).filter(|_| prj.records.get(&id).is_some_and(|r| r.kind == key)) {
                out = Some(cell_value(prj, field.kind, &text).map(|v| ("set_record", json!({ "id": id, "fields": { name.as_str(): v } }))));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
