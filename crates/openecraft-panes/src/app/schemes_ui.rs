//! The pane *Schemes* (#1126): one editor for every scheme kind of `openecraft_api::scheme_kinds`. The form is drawn
//! from the fields of the kind and *Apply* runs its command, one undo step; nothing here knows a kind.

use super::plugins_ui::run_named;
use crate::session::Session;
use egui::RichText;
use openecraft_api::scheme_kinds::{self, Edit, Field, SchemeKind, KINDS};
use openecraft_api::Plugins;
use openecraft_core::model::designation_schemes::GroupDevice;
use openecraft_core::model::standards::GENERAL;
use openecraft_core::model::workflow_bundle::Named;
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit;
use serde_json::{json, Value};

/// The scheme being edited.
struct Draft {
    scheme: Value,
    /// As it was chosen: what differs is not applied yet.
    chosen: Value,
    /// Its name in the project; `None`: a new one.
    of: Option<String>,
}

#[derive(Default)]
pub struct SchemesUi {
    pub open: bool,
    /// Index in [`KINDS`].
    kind: usize,
    draft: Option<Draft>,
    /// The state of the project (`Prj::generation`) the list is of, with the kind.
    listed: Option<(u64, usize, Listed)>,
    said: Option<Result<String, String>>,
}

/// The schemes with the standard each comes from; `None`: shipped.
type Listed = Vec<(Value, Option<String>)>;

/// What the pane asks of the window.
#[derive(Default)]
pub struct SchemesOut {
    /// A file to save: its name and its text.
    pub export: Option<(String, String)>,
    /// A file to open, for [`SchemesUi::import`].
    pub import: bool,
}

impl SchemesUi {
    fn kind(&self) -> &'static SchemeKind {
        &KINDS[self.kind]
    }

    /// Takes the scheme of a file as a new one to look at and apply.
    pub fn import(&mut self, text: &str) -> Result<(), String> {
        let (kind, scheme) = scheme_kinds::from_file(text)?;
        self.kind = KINDS.iter().position(|k| k.kind == kind.kind).unwrap_or_default();
        self.draft = Some(Draft { chosen: Value::Null, scheme, of: None });
        self.said = None;
        Ok(())
    }

    /// Chooses the scheme `name` of `prj` among those of the library kind `kind`, or starts a new one.
    pub fn show(&mut self, prj: &Project, kind: &str, name: &str) {
        let Some(i) = KINDS.iter().position(|k| k.kind == kind) else { return };
        let found = KINDS[i].schemes(prj).into_iter().map(|(s, _)| s).find(|s| KINDS[i].name_of(s) == name);
        (self.kind, self.said) = (i, None);
        self.draft = Some(match found {
            Some(scheme) => Draft { chosen: scheme.clone(), scheme, of: Some(name.to_string()) },
            None => Draft { chosen: Value::Null, scheme: KINDS[i].new_scheme(), of: None },
        });
    }

    /// Runs a command of the kind; the message says what was done.
    fn run(&mut self, session: &mut Session, plugins: &Plugins, (command, args): (&'static str, Value), done: String) -> bool {
        let ran = run_named(session, plugins, command, args);
        let ok = ran.is_ok();
        self.said = Some(ran.map(|_| done));
        self.listed = None;
        ok
    }

    /// The draft follows the scheme it was chosen from: what an undo or another pane changed is shown where nothing was
    /// edited here, and one that is gone can be applied again.
    fn follow(&mut self, listed: &[(Value, Option<String>)]) {
        let kind = self.kind();
        let Some(draft) = &mut self.draft else { return };
        let Some(of) = &draft.of else { return };
        match listed.iter().find(|(s, _)| kind.name_of(s) == of.as_str()) {
            Some((now, _)) => {
                if draft.scheme == draft.chosen {
                    draft.scheme = now.clone();
                }
                draft.chosen = now.clone();
            }
            None => (draft.of, draft.chosen) = (None, Value::Null),
        }
    }

    /// Puts the draft into the project. Under another name it is a scheme of its own, and the one it was chosen from
    /// stays: what refers to that one goes on finding it. The name of another scheme of the project is refused.
    fn apply(&mut self, session: &mut Session, plugins: &Plugins) {
        let kind = self.kind();
        let Some(draft) = &self.draft else { return };
        let (scheme, name) = (draft.scheme.clone(), kind.name_of(&draft.scheme).trim().to_string());
        if name.is_empty() {
            self.said = Some(Err(tr("The scheme needs a name").to_string()));
            return;
        }
        let taken = kind.has_names() && draft.of.as_deref() != Some(name.as_str());
        if taken && kind.schemes(&session.prj).iter().any(|(s, standard)| kind.name_of(s) == name && standard.as_deref() == Some(GENERAL)) {
            self.said = Some(Err(tr_fmt!("{} exists already", name)));
            return;
        }
        if self.run(session, plugins, kind.set(&scheme), tr_fmt!("Scheme {} applied", name)) {
            self.draft = Some(Draft { chosen: scheme.clone(), scheme, of: Some(name) });
        }
    }
}

/// Draws the pane and runs what was clicked.
pub fn schemes_pane(session: &mut Session, plugins: &Plugins, st: &mut SchemesUi, ui: &mut egui::Ui) -> SchemesOut {
    let mut out = SchemesOut::default();
    let generation = session.prj.generation();
    if st.listed.as_ref().is_none_or(|(of, kind, _)| (*of, *kind) != (generation, st.kind)) {
        let listed = st.kind().schemes(&session.prj);
        st.follow(&listed);
        st.listed = Some((generation, st.kind, listed));
    }
    let Some((of, at, listed)) = st.listed.take() else { return out };
    let kind = st.kind();
    let chosen = st.draft.as_ref().and_then(|d| d.of.clone());
    let own = listed.iter().any(|(s, standard)| Some(kind.name_of(s)) == chosen.as_deref() && standard.as_deref() == Some(GENERAL));
    let named = kind.has_names();
    let (mut apply, mut delete, mut used) = (false, None, None);
    ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let before = st.kind;
            egui::ComboBox::from_id_salt("scheme_kind").selected_text(tr(kind.title)).width(260.0).show_ui(ui, |ui| {
                for (i, k) in KINDS.iter().enumerate() {
                    ui.selectable_value(&mut st.kind, i, tr(k.title));
                }
            });
            if st.kind != before {
                (st.draft, st.said) = (None, None);
            }
            if icons::text_button(ui, Icon::Plus, tr("New")).clicked() {
                st.draft = Some(Draft { chosen: Value::Null, scheme: kind.new_scheme(), of: None });
            }
            if named && ui.add_enabled_ui(st.draft.is_some(), |ui| icons::text_button(ui, Icon::Copy, tr("Copy"))).inner.clicked() {
                st.draft = st.draft.as_ref().map(|d| copy_of(kind, &d.scheme));
            }
            if ui.add_enabled_ui(own, |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.clicked() {
                delete.clone_from(&chosen);
            }
            out.import = icons::text_button(ui, Icon::FolderOpen, tr("Import…")).clicked();
            if ui.add_enabled_ui(st.draft.is_some(), |ui| icons::text_button(ui, Icon::Save, tr("Export…"))).inner.clicked() {
                out.export = st.draft.as_ref().map(|d| file_of(kind, &d.scheme));
            }
        });
    });
    egui::Panel::left("scheme_list").resizable(true).default_size(200.0).show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (scheme, standard) in &listed {
                let name = kind.name_of(scheme);
                let shown = match kind.name.edit {
                    Edit::Choice(all) => all.iter().find(|(v, _)| *v == name).map_or(name, |(_, title)| tr(title)),
                    _ => name,
                };
                let r = ui.selectable_label(chosen.as_deref() == Some(name), shown).on_hover_text(standard.as_deref().unwrap_or(tr("built-in")));
                if r.clicked() {
                    st.draft = Some(Draft { scheme: scheme.clone(), chosen: scheme.clone(), of: Some(name.to_string()) });
                    st.said = None;
                }
                r.context_menu(|ui| {
                    if named && ui.button(tr("Copy")).clicked() {
                        st.draft = Some(copy_of(kind, scheme));
                        st.said = None;
                        ui.close();
                    }
                    if ui.button(tr("Export…")).clicked() {
                        out.export = Some(file_of(kind, scheme));
                        ui.close();
                    }
                    if ui.add_enabled(standard.as_deref() == Some(GENERAL), egui::Button::new(tr("Delete"))).clicked() {
                        delete = Some(name.to_string());
                        ui.close();
                    }
                });
            }
            if listed.is_empty() {
                ui.weak(tr("(no entries)"));
            }
        });
    });
    st.listed = Some((of, at, listed));
    egui::ScrollArea::both().id_salt("scheme_form").auto_shrink([false, false]).show(ui, |ui| {
        match &st.said {
            Some(Ok(done)) => _ = ui.weak(done),
            Some(Err(e)) => _ = ui.colored_label(crate::style::error(), e),
            None => {}
        }
        let Some(d) = &mut st.draft else {
            ui.weak(tr("Choose a scheme or make a new one."));
            return;
        };
        fields_ui(ui, &session.prj, std::slice::from_ref(&kind.name), &mut d.scheme);
        fields_ui(ui, &session.prj, kind.fields, &mut d.scheme);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let changed = d.scheme != d.chosen;
            apply = ui.add_enabled(changed, egui::Button::new(tr("Apply"))).clicked();
            if d.of.is_some() && ui.add_enabled(changed, egui::Button::new(tr("Revert"))).clicked() {
                d.scheme = d.chosen.clone();
            }
            if let (Some(u), Some(name)) = (kind.uses, &d.of) {
                if ui.add_enabled(!changed, egui::Button::new(tr(u.button))).on_hover_text(tr(u.help)).clicked() {
                    used = Some((u.command, name.clone()));
                }
            }
        });
    });
    if let Some((command, name)) = used {
        st.run(session, plugins, (command, json!({ "name": name })), tr_fmt!("Scheme {} applied", name));
    }
    if apply {
        st.apply(session, plugins);
    }
    if let Some(name) = delete {
        if st.run(session, plugins, kind.remove(&name), tr_fmt!("Scheme {} deleted", name)) && chosen == Some(name) {
            st.draft = None;
        }
    }
    out
}

/// A new scheme with what `scheme` says.
fn copy_of(kind: &SchemeKind, scheme: &Value) -> Draft {
    let mut copy = scheme.clone();
    copy[kind.name.key] = json!(tr_fmt!("{} (copy)", kind.name_of(scheme)));
    Draft { scheme: copy, chosen: Value::Null, of: None }
}

/// The file `scheme` is exported to: its name and its text.
fn file_of(kind: &SchemeKind, scheme: &Value) -> (String, String) {
    (openecraft_core::projects::file_name(kind.name_of(scheme), "json"), kind.to_file(scheme))
}

/// The form of an object: a row for each field.
fn fields_ui(ui: &mut egui::Ui, prj: &Project, fields: &[Field], v: &mut Value) {
    for f in fields {
        let help = |r: egui::Response| if f.help.is_empty() { r } else { r.on_hover_text(tr(f.help)) };
        let v = &mut v[f.key];
        match f.edit {
            Edit::Flag => {
                let mut on = v.as_bool().unwrap_or_default();
                if help(ui.checkbox(&mut on, tr(f.title))).changed() {
                    *v = json!(on);
                }
            }
            Edit::Optional(inner) => {
                let mut on = v.is_object();
                if help(ui.checkbox(&mut on, tr(f.title))).changed() {
                    *v = if on { scheme_kinds::object(inner) } else { Value::Null };
                }
                if on {
                    ui.indent(f.key, |ui| fields_ui(ui, prj, inner, v));
                }
            }
            Edit::Group(inner) => {
                help(ui.label(RichText::new(tr(f.title)).strong()));
                ui.indent(f.key, |ui| fields_ui(ui, prj, inner, v));
            }
            Edit::Choices(all) => {
                ui.horizontal_wrapped(|ui| {
                    help(ui.label(tr(f.title)));
                    for (value, title) in all {
                        let mut on = v.as_array().is_some_and(|l| l.iter().any(|x| x == value));
                        if ui.checkbox(&mut on, tr(title)).changed() {
                            let has = |x: &str| if x == *value { on } else { v.as_array().is_some_and(|l| l.iter().any(|y| y == x)) };
                            *v = all.iter().map(|(x, _)| *x).filter(|x| has(x)).collect();
                        }
                    }
                });
            }
            Edit::List(inner) => {
                help(ui.label(RichText::new(tr(f.title)).strong()));
                ui.indent(f.key, |ui| rows_ui(ui, prj, inner, v));
            }
            _ => {
                ui.horizontal(|ui| {
                    help(ui.label(tr(f.title)));
                    help(value_ui(ui, prj, f, v));
                });
            }
        }
    }
}

/// The field of a single value.
fn value_ui(ui: &mut egui::Ui, prj: &Project, f: &Field, v: &mut Value) -> egui::Response {
    match f.edit {
        Edit::Count(_) => {
            let mut n = v.as_u64().unwrap_or_default();
            let r = ui.add(egui::DragValue::new(&mut n).range(0..=1_000_000).clamp_existing_to_range(false));
            if r.changed() {
                *v = json!(n);
            }
            r
        }
        Edit::Choice(all) => {
            let now = v.as_str().unwrap_or_default().to_string();
            let title = all.iter().find(|(value, _)| *value == now).map_or(now.as_str(), |(_, title)| tr(title));
            egui::ComboBox::from_id_salt(ui.next_auto_id())
                .selected_text(title)
                .show_ui(ui, |ui| {
                    for (value, title) in all {
                        if ui.selectable_label(*value == now, tr(title)).clicked() {
                            *v = json!(value);
                        }
                    }
                })
                .response
        }
        Edit::Scheme(kind) => {
            let named: Option<Named> = serde_json::from_value(v.clone()).ok();
            let now = named.as_ref().and_then(|n| prj.bundled_scheme(kind, n));
            let shown = match (&now, &named) {
                (Some(now), _) => now.name.clone(),
                (None, Some(gone)) => tr_fmt!("{} (missing)", gone.name),
                (None, None) => tr("(unchanged)").to_string(),
            };
            egui::ComboBox::from_id_salt(ui.next_auto_id())
                .selected_text(shown)
                .width(280.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(named.is_none(), tr("(unchanged)")).clicked() {
                        *v = Value::Null;
                    }
                    let keys = prj.resolved_keys().into_iter().find(|(k, _)| *k == kind).map(|(_, keys)| keys).unwrap_or_default();
                    for s in keys.iter().filter_map(|(name, _)| prj.scheme_named(kind, name)) {
                        if ui.selectable_label(now.as_ref() == Some(&s), &s.name).clicked() {
                            *v = json!(s);
                        }
                    }
                })
                .response
        }
        Edit::Device => device_ui(ui, prj, v),
        Edit::Texts | Edit::Map => lines_ui(ui, f, v),
        _ => {
            let mut text = v.as_str().unwrap_or_default().to_string();
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(280.0));
            if r.changed() {
                *v = json!(text);
            }
            r
        }
    }
}

/// The devices of the project by their tags; the scheme keeps the ID of the one chosen.
fn device_ui(ui: &mut egui::Ui, prj: &Project, v: &mut Value) -> egui::Response {
    let chosen: Option<GroupDevice> = serde_json::from_value(v.clone()).ok();
    let tag = chosen.as_ref().map(|d| d.tag(prj));
    let shown = match tag {
        None => tr("No device"),
        Some(None) => tr("(not in this project)"),
        Some(Some(tag)) => tag,
    };
    let shown = shown.to_string();
    let r = egui::ComboBox::from_id_salt(ui.next_auto_id())
        .selected_text(shown)
        .width(280.0)
        .show_ui(ui, |ui| {
            for tag in prj.device_tags() {
                match GroupDevice::of(prj, tag) {
                    Ok(device) => {
                        if ui.selectable_label(chosen.as_ref() == Some(&device), tag).clicked() {
                            *v = json!(device);
                        }
                    }
                    Err(why) => {
                        ui.label(why);
                        break;
                    }
                }
            }
        })
        .response;
    if tag == Some(None) {
        ui.colored_label(crate::style::lock(), tr("This group numbers nothing: choose its device in this project"));
    }
    r
}

/// Texts one per line. What is typed is kept while the field has the focus: a blank line or a name without a value
/// is none of the scheme yet.
fn lines_ui(ui: &mut egui::Ui, f: &Field, v: &mut Value) -> egui::Response {
    let id = ui.next_auto_id().with(f.key);
    let written = |v: &Value| match v {
        Value::Object(o) => o.iter().map(|(k, v)| format!("{k} = {}", v.as_str().unwrap_or_default())).collect::<Vec<_>>().join("\n"),
        v => v.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
    };
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| written(v));
    let r = ui.add(egui::TextEdit::multiline(&mut text).id(id.with("text")).desired_rows(3).desired_width(280.0));
    if r.changed() {
        let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        *v = match f.edit {
            Edit::Map => Value::Object(lines.filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), json!(v.trim()))).collect()),
            _ => lines.collect(),
        };
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    r
}

/// The rows of a list, each with its fields and buttons to move and delete it.
fn rows_ui(ui: &mut egui::Ui, prj: &Project, fields: &[Field], v: &mut Value) {
    let Some(rows) = v.as_array_mut() else { return };
    let (mut swap, mut delete, count) = (None, None, rows.len());
    for (i, row) in rows.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui_kit::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.weak(format!("{}.", i + 1));
                    if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                        swap = Some((i - 1, i));
                    }
                    if ui.add_enabled_ui(i + 1 < count, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                        swap = Some((i, i + 1));
                    }
                    if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                        delete = Some(i);
                    }
                });
                fields_ui(ui, prj, fields, row);
            });
        });
    }
    if let Some((a, b)) = swap {
        rows.swap(a, b);
    }
    if let Some(i) = delete {
        rows.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Add")).clicked() {
        rows.push(scheme_kinds::object(fields));
    }
}

#[cfg(test)]
mod tests;
