//! Working sections pane (roadmap 2.39): the working sections of the project with their objects and overlaps, and a
//! designer for one with a preview of the objects its filter selects. Both are evaluated by a job beside the window when
//! the project or the filter changed ([`Made`]). Everything is written with the commands `define_working_section` and
//! `delete_working_section`, each one undo step. Every project window has a draft of its own ([`Edit`]).

use super::plugins_ui::run_named;
use super::properties_ui::key_picker;
use crate::jobs::Job;
use crate::session::Session;
use openecraft_api::builtin::working_sections::list;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::model::Project;
use openecraft_core::properties::ObjectClass;
use openecraft_core::working_sections::{all, find, members, Members};
use openecraft_i18n::{lang, tr, tr_const, tr_fmt, with_lang, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use serde_json::{json, Value};
use std::collections::HashMap;

/// What a section can select, with its name in the command.
const OBJECTS: [(ReportRoot, &str); 3] = [(ReportRoot::Page, "page"), (ReportRoot::Device, "device"), (ReportRoot::Cable, "cable")];

/// The seconds without a change after which a list is made again: typing a filter or dragging evaluates nothing per frame.
const PAUSE: f64 = 0.4;

/// The state of the pane: the section edited in each project window.
#[derive(Default)]
pub struct WorkingSectionsUi {
    edits: HashMap<u32, Edit>,
}

impl WorkingSectionsUi {
    /// What is edited in the window `project`, which shows `prj`: its first section to begin with, else a new one.
    fn edit_of(&mut self, project: u32, prj: &Project) -> &mut Edit {
        self.edits.entry(project).or_insert_with(|| {
            let mut edit = Edit::default();
            edit.load(prj, all(prj).next().map(|d| d.name.as_str()).unwrap_or_default());
            edit
        })
    }

    /// Drops the draft of a window that was closed or shows another project now.
    pub fn forget_project(&mut self, project: u32) {
        self.edits.remove(&project);
    }
}

/// What a result was made of: the state of the project (`Prj::generation`), the language and the definition evaluated.
type Of = (u64, Lang, ViewDef);

/// A result a job makes of the project, kept until what it is made of changes.
struct Made<T> {
    /// What it is wanted of, and since when (the time of the window, seconds).
    wanted: Option<(Of, f64)>,
    job: Option<(Of, Job<Result<T, String>>)>,
    made: Option<(Of, Result<T, String>)>,
}

impl<T> Default for Made<T> {
    fn default() -> Self {
        Made { wanted: None, job: None, made: None }
    }
}

impl<T: Send + 'static> Made<T> {
    /// Takes the result a job has made and has it made again of `of` by `work` when that changed, once it did not for
    /// [`PAUSE`]; one job at a time. Answers whether the result is the one of `of`.
    fn refresh(&mut self, of: Of, prj: &Project, ctx: &egui::Context, now: f64, work: fn(&Project, &ViewDef) -> Result<T, String>) -> bool {
        if self.wanted.as_ref().is_none_or(|(wanted, _)| *wanted != of) {
            self.wanted = Some((of.clone(), now));
        }
        if let Some(done) = self.job.as_ref().and_then(|(_, job)| job.take()) {
            self.made = self.job.take().map(|(made_of, _)| (made_of, done.unwrap_or_else(Err)));
        }
        if self.made.as_ref().is_some_and(|(made_of, _)| *made_of == of) {
            return true;
        }
        if self.job.is_some() {
            return false;
        }
        let wait = self.wanted.as_ref().map_or(0.0, |(_, since)| since + PAUSE - now);
        if self.made.is_some() && wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return false;
        }
        let (prj, lang, def) = (prj.clone(), of.1, of.2.clone());
        self.job = Some((of, Job::start(tr("Working sections").to_string(), ctx, move || with_lang(lang, || work(&prj, &def)))));
        false
    }

    fn result(&self) -> Option<&Result<T, String>> {
        self.made.as_ref().map(|(_, result)| result)
    }
}

/// The names of the objects a section selects.
fn names(prj: &Project, def: &ViewDef) -> Result<Vec<String>, String> {
    Ok(match members(prj, def)? {
        pages @ Members::Pages(_) => pages.pages(prj).into_iter().map(|i| prj.pages[i].name.clone()).collect(),
        Members::Devices(tags) | Members::Cables(tags) => tags.into_iter().collect(),
    })
}

/// A section being edited.
#[derive(Default)]
struct Edit {
    draft: ViewDef,
    /// The name of the stored section the draft is of; empty for a new one.
    from: String,
    /// What the draft began as: without a change it follows the project.
    base: ViewDef,
    /// The stored section was changed elsewhere since, while the draft has changes of its own.
    outside: bool,
    /// The section asked for while the draft has changes; empty: a new one.
    ask: Option<String>,
    error: Option<String>,
    sections: Made<Value>,
    preview: Made<Vec<String>>,
}

impl Edit {
    /// Edits the stored section `name`, or a new one when there is none.
    fn load(&mut self, prj: &Project, name: &str) {
        let evaluated = self.evaluated();
        let stored = find(prj, name).ok().cloned();
        self.from = stored.as_ref().map(|d| d.name.clone()).unwrap_or_default();
        self.draft = stored.unwrap_or_else(|| new_section(prj));
        self.base = self.draft.clone();
        (self.outside, self.ask, self.error) = (false, None, None);
        if self.evaluated() != evaluated {
            self.preview = Made::default();
        }
    }

    fn changed(&self) -> bool {
        self.draft != self.base
    }

    /// The part of the draft its objects depend on; the name is in the message of a filter that fails.
    fn evaluated(&self) -> ViewDef {
        ViewDef { title: Default::default(), ..self.draft.clone() }
    }

    /// Edits the section `name` (empty: a new one), after a question when the draft has changes.
    fn open(&mut self, prj: &Project, name: &str) {
        if self.changed() {
            self.ask = Some(name.to_string());
        } else {
            self.load(prj, name);
        }
    }

    /// Follows the project: undo, another user or an agent may have changed the stored section. A draft without changes
    /// shows it as it is now, one with changes is kept.
    fn follow(&mut self, prj: &Project) {
        if self.from.is_empty() && all(prj).any(|d| *d == self.draft) {
            self.from = self.draft.name.clone();
        }
        if self.from.is_empty() {
            return;
        }
        match find(prj, &self.from) {
            Ok(stored) if !self.changed() || *stored == self.draft => (self.draft, self.base, self.outside) = (stored.clone(), stored.clone(), false),
            Ok(stored) => self.outside = *stored != self.base,
            // Gone (undo of its first save, deleted elsewhere): the draft is kept as a new one that is not stored.
            Err(_) => {
                self.from.clear();
                (self.base, self.outside) = (ViewDef::default(), false);
            }
        }
    }

    /// Stores the draft as one undo step.
    fn save(&mut self, session: &mut Session, plugins: &Plugins) -> Result<(), String> {
        let name = self.draft.name.trim().to_string();
        // The command would change the section of this name.
        if self.from.is_empty() && find(&session.prj, &name).is_ok() {
            return Err(tr_fmt!("There is already a working section named {}", name));
        }
        let objects = OBJECTS.iter().find(|(root, _)| *root == self.draft.root).map_or("page", |(_, key)| key);
        run_named(session, plugins, "define_working_section", json!({ "name": name, "title": self.draft.title, "objects": objects, "filter": self.draft.filter }))?;
        self.load(&session.prj, &name);
        Ok(())
    }

    /// Deletes the stored section as one undo step; the next edited is a new one.
    fn delete(&mut self, session: &mut Session, plugins: &Plugins) -> Result<(), String> {
        run_named(session, plugins, "delete_working_section", json!({ "name": self.from }))?;
        self.load(&session.prj, "");
        Ok(())
    }
}

/// A new section: all pages, under a name no view or section has.
fn new_section(prj: &Project) -> ViewDef {
    let name = (1..).map(|i| format!("section_{i}")).find(|n| !prj.forms.view_defs.iter().any(|d| d.name == *n)).unwrap_or_default();
    ViewDef { name, root: ReportRoot::Page, working_section: true, ..Default::default() }
}

/// Draws the pane for the window `project`; `view_only`: its project is only viewed here.
pub fn working_sections_pane(session: &mut Session, st: &mut WorkingSectionsUi, plugins: &Plugins, project: u32, view_only: bool, ui: &mut egui::Ui) {
    let st = st.edit_of(project, &session.prj);
    st.follow(&session.prj);
    let menu = row_menu::actions(ui, "working_section");
    toolbar(session, st, plugins, view_only, ui);
    menu.end_actions(ui.ctx());
    if let Some(name) = st.ask.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().warn_fg_color, tr_fmt!("Discard the unsaved changes of {}?", st.draft.name));
            if ui.button(tr("Discard")).clicked() {
                st.load(&session.prj, &name);
            }
            if ui.button(tr("Cancel")).clicked() {
                st.ask = None;
            }
        });
    }
    if st.outside {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().warn_fg_color, tr("The definition was changed meanwhile: Save replaces that version"));
            if ui.button(tr("Reload")).clicked() {
                let from = st.from.clone();
                st.load(&session.prj, &from);
            }
        });
    }
    if let Some(e) = &st.error {
        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
    }
    ui.separator();
    let (now, generation) = (ui.input(|i| i.time), session.prj.generation());
    let current = st.sections.refresh((generation, lang(), ViewDef::default()), &session.prj, ui.ctx(), now, |prj, _| Ok(list(prj)));
    let picked = table(ui, st.sections.result(), current, &st.from);
    if let Some(name) = picked.filter(|n| *n != st.from) {
        st.open(&session.prj, &name);
    }
    ui.separator();
    definition(ui, st, &session.prj);
    ui.separator();
    let of = (generation, lang(), st.evaluated());
    let current = st.preview.refresh(of, &session.prj, ui.ctx(), now, names);
    preview(ui, st.preview.result(), current);
}

fn toolbar(session: &mut Session, st: &mut Edit, plugins: &Plugins, view_only: bool, ui: &mut egui::Ui) {
    let why = |r: egui::Response| if view_only { r.refused(tr("Read only")) } else { r };
    ui.horizontal_wrapped(|ui| {
        if why(ui.add_enabled_ui(!view_only, |ui| icons::text_button(ui, Icon::Plus, tr("New"))).inner).clicked() {
            st.open(&session.prj, "");
        }
        let can_save = !view_only && (st.from.is_empty() || st.changed());
        if why(ui.add_enabled_ui(can_save, |ui| icons::text_button(ui, Icon::Check, tr("Save"))).inner).clicked() {
            st.error = st.save(session, plugins).err();
        }
        let can_delete = !view_only && !st.from.is_empty();
        let delete = why(ui.add_enabled_ui(can_delete, |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner);
        if delete.on_hover_text(tr("Deletes a working section; the objects it selects stay")).clicked() {
            st.error = st.delete(session, plugins).err();
        }
    });
}

/// The sections as `list_working_sections` gives them; answers the name of the one clicked.
fn table(ui: &mut egui::Ui, sections: Option<&Result<Value, String>>, current: bool, selected: &str) -> Option<String> {
    if !current {
        ui.spinner();
    }
    let sections = match sections? {
        Ok(v) => v.as_array().map(Vec::as_slice).unwrap_or_default(),
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            return None;
        }
    };
    if sections.is_empty() {
        ui.weak(tr("The project has no working sections yet: give one a title and a filter below, then save it."));
        return None;
    }
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
    let title_of = |name: &Value| sections.iter().find(|s| s["name"] == *name).map(|s| text(s, "title")).unwrap_or_default();
    let mut picked = None;
    let cols = [
        Column::new("title", tr(tr_const!("Title"))),
        Column::new("kind", tr(tr_const!("Kind"))),
        Column::new("count", tr(tr_const!("Number of objects"))),
        Column::new("overlaps", tr(tr_const!("Overlaps with"))),
        Column::new("held_by", tr(tr_const!("Held by"))),
    ];
    let mut table = Table::new(ui, "working_sections", &cols).max_height((ui.available_height() * 0.4).max(120.0));
    let rows_data: Vec<(String, String, &str, String, bool, String, &str)> = sections
        .iter()
        .map(|s| {
            let name = text(s, "name");
            let title = text(s, "title");
            let kind = OBJECTS.iter().find(|(_, key)| s["objects"] == *key).map_or("", |(root, _)| root.title());
            let count = s["count"].as_u64().map(|n| n.to_string()).unwrap_or_default();
            let (is_err, overlaps) = if let Some(e) = s["error"].as_str() {
                (true, e.to_string())
            } else {
                let list = s["overlaps"].as_array().into_iter().flatten().map(|o| format!("{} ({})", title_of(&o["name"]), o["count"]));
                (false, list.collect::<Vec<_>>().join(", "))
            };
            let held = s["held_by"].as_str().unwrap_or_default();
            (name, title, kind, count, is_err, overlaps, held)
        })
        .collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => rows_data.iter().take(500).map(|r| r.1.as_str()).collect(),
                1 => rows_data.iter().take(500).map(|r| r.2).collect(),
                2 => rows_data.iter().take(500).map(|r| r.3.as_str()).collect(),
                3 => rows_data.iter().take(500).map(|r| r.5.as_str()).collect(),
                _ => rows_data.iter().take(500).map(|r| r.6).collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, rows_data.iter().map(|r| r.1.as_str())),
            1 => table.fit_content(ui, col, rows_data.iter().map(|r| r.2)),
            2 => table.fit_content(ui, col, rows_data.iter().map(|r| r.3.as_str())),
            3 => table.fit_content(ui, col, rows_data.iter().map(|r| r.5.as_str())),
            _ => table.fit_content(ui, col, rows_data.iter().map(|r| r.6)),
        }
    }
    let mut order: Vec<usize> = (0..rows_data.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => rows_data[i].1.as_str(),
                1 => rows_data[i].2,
                2 => rows_data[i].3.as_str(),
                3 => rows_data[i].5.as_str(),
                _ => rows_data[i].6,
            };
            sort.compare(cell(a), cell(b))
        });
    }
    let wrap = table.wrap();
    table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        order.iter().map(|&i| {
            let r = &rows_data[i];
            [r.1.as_str(), r.2, r.3.as_str(), r.5.as_str(), r.6].iter().enumerate().fold(base_height, |h, (c, txt)| {
                let Some(&w) = widths.get(c) else { return h };
                h.max(wrapped_cell_height(ui, txt, &font, w))
            })
        }).collect()
    }, |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let (ref name, ref title, kind, ref count, is_err, ref overlaps, held) = rows_data[i];
        let menu = row_menu::begin(row_ui, ("section", &sections[i]["name"].to_string()));
        let cell_label = |ui: &mut egui::Ui, txt: &str| {
            let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
            ui.add(label).on_hover_text(txt);
        };
        row.col(|ui| {
            if wrap {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            }
            if ui.selectable_label(name == selected, title).on_hover_text(name).opens("working_section", name, name == selected).clicked() {
                picked = Some(name.clone());
            }
        });
        row.col(|ui| cell_label(ui, kind));
        row.col(|ui| cell_label(ui, count));
        row.col(|ui| {
            if is_err {
                let text = egui::RichText::new(overlaps).color(ui.visuals().error_fg_color);
                let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
                ui.add(label).on_hover_text(overlaps);
            } else {
                cell_label(ui, overlaps);
            }
        });
        row.col(|ui| cell_label(ui, held));
        menu.end_at(row_ui, &[row.response().rect]);
    });
    picked
}

fn definition(ui: &mut egui::Ui, st: &mut Edit, prj: &Project) {
    let (new, d) = (st.from.is_empty(), &mut st.draft);
    egui::Grid::new("working_section_def").num_columns(2).show(ui, |ui| {
        ui.label(tr("Name"));
        let name = ui.add_enabled(new, egui::TextEdit::singleline(&mut d.name).desired_width(320.0));
        name.on_hover_text(tr("Name of the working section (snake_case)")).on_disabled_hover_text(tr("Exports and commands know the section by this name: it stays"));
        ui.end_row();
        ui.label(tr("Title"));
        let mut title = d.title.to_string();
        if ui.add(egui::TextEdit::singleline(&mut title).desired_width(320.0)).changed() {
            d.title = title.into();
        }
        ui.end_row();
        ui.label(tr("Kind"));
        egui::ComboBox::from_id_salt("working_section_objects").selected_text(d.root.title().to_string()).show_ui(ui, |ui| {
            for (root, _) in OBJECTS {
                let title = root.title().to_string();
                ui.selectable_value(&mut d.root, root, title);
            }
        });
        ui.end_row();
        ui.label(tr("Filter"));
        ui.horizontal(|ui| {
            let filter = egui::TextEdit::singleline(&mut d.filter).code_editor().desired_width(320.0);
            ui.add(filter).on_hover_text(tr("A format that gives true for the objects of the working section, e.g. page.location = \"+CAB1\"; empty: all of them"));
            let classes: Vec<ObjectClass> = d.root.class().into_iter().chain([ObjectClass::Project]).collect();
            if let Some(key) = key_picker(ui, prj, &classes, false, tr("Add property")) {
                d.filter = format!("{} {key}", d.filter).trim().to_string();
            }
        });
        ui.end_row();
    });
}

/// The objects the draft selects, or why its filter fails.
fn preview(ui: &mut egui::Ui, names: Option<&Result<Vec<String>, String>>, current: bool) {
    ui.horizontal(|ui| {
        ui.strong(tr("Preview"));
        if let Some(Ok(names)) = names {
            ui.weak(tr_fmt!("Selected objects: {}", names.len()));
        }
        if !current {
            ui.spinner();
        }
    });
    match names {
        Some(Ok(names)) => {
            let height = ui.text_style_height(&egui::TextStyle::Body);
            egui::ScrollArea::vertical().id_salt("working_section_preview").auto_shrink([false, true]).show_rows(ui, height, names.len(), |ui, range| {
                for name in &names[range] {
                    ui.label(name.as_str());
                }
            });
        }
        Some(Err(e)) => _ = ui.colored_label(ui.visuals().error_fg_color, e.as_str()),
        None => {}
    }
}

#[cfg(test)]
mod tests;
