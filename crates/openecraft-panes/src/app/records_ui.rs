//! The records of plugins (roadmap 2.47) in Plugin panes: a table per kind, a row per record and a column per field,
//! edited with the commands `set_record` and `delete_record`.

use openecraft_core::model::records::{FieldKind, RecordKind};
use openecraft_ui::row_menu::{self, Offered};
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
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new(("plugin_records", key)).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
            for (name, field) in &kind.fields {
                ui.label(egui::RichText::new(if field.title.is_empty() { name } else { &field.title }).strong());
            }
            ui.end_row();
            for (&id, record) in records {
                let menu = row_menu::begin(ui, ("record", id));
                for (name, field) in &kind.fields {
                    let value = record.fields.get(name);
                    let set = |v: Value| Ok(("set_record", json!({ "id": id, "fields": { name.as_str(): v } })));
                    if field.kind == FieldKind::Flag {
                        let mut on = value.and_then(Value::as_bool).unwrap_or_default();
                        if ui.add_enabled(editable, egui::Checkbox::without_text(&mut on)).changed() {
                            out = Some(set(on.into()));
                        }
                        continue;
                    }
                    let shown = cell_text(prj, field.kind, value);
                    let typed = cell.as_ref().filter(|(r, f, _)| *r == id && f == name).map(|(_, _, t)| t.clone());
                    let mut text = typed.unwrap_or_else(|| shown.clone());
                    let r = ui.add_enabled(editable, egui::TextEdit::singleline(&mut text).id_salt((key, id, name)).desired_width(140.0));
                    if r.lost_focus() {
                        *cell = None;
                        if text != shown {
                            out = Some(cell_value(prj, field.kind, &text).and_then(set));
                        }
                    } else if r.changed() {
                        *cell = Some((id, name.clone(), text));
                    }
                }
                if ui.add_enabled(editable, egui::Button::new(tr("Delete"))).offered(tr("Delete")).clicked() {
                    out = Some(Ok(("delete_record", json!({ "id": id }))));
                }
                ui.end_row();
                menu.end(ui);
            }
        });
    });
    out
}

#[cfg(test)]
mod tests;
