//! Project management window: project database (folders, search, batch changes of
//! project properties, verification of many projects), subprojects, options that
//! show or hide model content, archives and the verification of the open project.

use openecraft_i18n::{tr, tr_fmt};
use super::{edit_copy, plugins_ui};
use crate::io;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::{Project, NEWEST_FORMAT};
use openecraft_core::projects::{self, Batch, Database, Entry};
use openecraft_core::issue::Severity;
use openecraft_core::project_copy::Scope;
use openecraft_core::restore::{self, Change, Plan};
use openecraft_core::{options, subproject, verify};
use egui::RichText;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::io as fs;
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, TableRow, wrapped_cell_height};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Database,
    Subprojects,
    Options,
    Archive,
    Verification,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BatchOp {
    #[default]
    Set,
    Remove,
    Replace,
    Rename,
}

impl BatchOp {
    pub fn title(self) -> &'static str {
        match self {
            BatchOp::Set => tr("Set value"),
            BatchOp::Remove => tr("Remove property"),
            BatchOp::Replace => tr("Replace text"),
            BatchOp::Rename => tr("Rename property"),
        }
    }
}

#[derive(Default)]
pub struct ProjectsUi {
    pub open: bool,
    pub tab: Tab,
    /// Stored by the app.
    pub db: Database,
    pub query: String,
    /// Files of the selected entries.
    pub selected: BTreeSet<String>,
    pub verify_scan: bool,
    pub op: BatchOp,
    pub key: String,
    /// Value to set, text to find or new property name.
    pub value: String,
    pub with: String,
    pub log: Vec<String>,
    pub sub_name: String,
    pub sub_description: String,
    pub sub_structure: String,
    pub sub_pages: BTreeSet<u64>,
    pub new_option: String,
    /// The group typed for an option, until the field is left: its name and the group.
    pub option_group: Option<(String, String)>,
    /// The switched-off option the pane asks about: what becomes of its content.
    pub option_leaving: Option<String>,
    /// The name or group the options are filtered by, the state shown (none: both) and the groups folded.
    pub option_filter: String,
    pub option_state: Option<bool>,
    pub closed_groups: BTreeSet<String>,
    /// The section what is assigned goes into (empty: what is in one stays there).
    pub option_section: String,
    /// The name typed for a section, until the field is left: the option, its section and the name.
    pub section_name: Option<(String, String, String)>,
    pub comment: String,
    pub pdf: bool,
    pub compact: bool,
    pub no_history: bool,
    /// What the archive holds of the project.
    pub archive_scope: Scope,
    /// What the last archive or restore said.
    pub messages: Vec<String>,
    pub restoring: Option<Restoring>,
    pub result: Option<verify::Verification>,
    pub repaired: Vec<String>,
    /// What the copies of the selected projects hold.
    pub copy_scope: openecraft_core::project_copy::Scope,
}

/// An archive chosen to be restored.
pub struct Restoring {
    pub file: String,
    pub bytes: Vec<u8>,
    pub folder: String,
    /// What restoring it into the folder does; none before a folder is chosen.
    pub plan: Option<Result<Plan, String>>,
    pub replace: bool,
}

impl Restoring {
    pub fn new(file: String, bytes: Vec<u8>) -> Restoring {
        Restoring { file, bytes, folder: String::new(), plan: None, replace: false }
    }

    /// Takes the folder and looks at what the restore does there.
    pub fn choose(&mut self, folder: String) {
        self.plan = Some(restore::plan(&self.bytes, std::path::Path::new(&folder)));
        (self.folder, self.replace) = (folder, false);
    }

    /// Whether the restore can start: the project in the folder is given up by the user.
    pub fn ready(&self) -> bool {
        matches!(&self.plan, Some(Ok(p)) if p.refused.is_none() && (p.there.is_none() || self.replace))
    }
}

pub enum Action {
    /// Chooses the archive to restore.
    RestoreFrom,
    /// Chooses the folder it is restored into.
    RestoreInto,
    Restore,
    Open(String),
    Goto(usize, u64),
    Extract,
    Insert,
    OpenArchive,
    Archive,
    Batch(Vec<String>),
    /// Reads the projects of the folders into the database.
    Scan(Vec<String>),
    /// Copies the selected projects into a folder.
    Copy(Vec<String>),
}

/// The value a batch sets, read as the editor's other value fields read it: a quantity typed as a
/// bare number is in the unit of its property, not SI (#1211). `Batch` itself takes SI, as the
/// command line does.
pub fn batch_value(prj: &Project, key: &str, value: &str) -> String {
    openecraft_core::properties::valid_key(prj, key.trim()).map_or_else(|| value.to_string(), |d| d.entry_text(value, &d.unit))
}

pub fn scan(folder: &str, verify: bool) -> Vec<Entry> {
    fs::files_in(folder, projects::is_project_file).into_iter().map(|p| Entry::load(&p, verify.then_some(openecraft_analysis::checked_analysis as verify::Analyse))).collect()
}

pub fn severity_icon(ui: &egui::Ui, s: Severity) -> RichText {
    match s {
        Severity::Error => RichText::new("⛔").color(crate::style::error()),
        Severity::Warning => RichText::new("⚠").color(crate::style::warning()),
        Severity::Info => RichText::new("ℹ").color(ui.visuals().weak_text_color()),
    }
}

/// The commands of the project management plugin the pane runs.
const COMMANDS: [&str; 9] = ["check_project_data", "discard_subproject", "define_model_option", "remove_model_option", "assign_model_option", "unassign_model_option", "set_model_option_section", "set_model_option", "apply_model_options"];

/// The commands of the project management plugin are there (the plugin is switched on).
pub fn commands_on(plugins: &Plugins) -> bool {
    COMMANDS.iter().all(|c| plugins.command(c).is_some())
}

/// Why the clicks that run its commands are unavailable.
pub fn plugin_off() -> &'static str {
    tr("The plugin Project management is switched off")
}

/// A click of the pane that changes the project: one undo step each.
pub enum Step {
    /// Changes the project properties of the open project (the batch of the project database).
    Batch(Batch),
    /// Gives up the subproject of the name: its pages are unlocked again.
    Discard(String),
    /// Takes the pages out as the subproject of the name and description on the date (its file is saved already).
    Extract { name: String, description: String, pages: Vec<u64>, date: String },
    /// Inserts the edited subproject on the date.
    Insert(Box<Project>, String),
    /// Adds the model option of the name (an option of the name keeps its description and condition).
    Define(String),
    /// Puts the option of the name into the group, or out of its group (empty).
    Group(String, String),
    /// Shows or hides the content of the option of the name.
    SetActive(String, bool),
    /// Makes the pages or page items of the ids content of the option of the name.
    Assign(String, Vec<u64>),
    /// Puts them into the section of the option too.
    AssignSection(String, String, Vec<u64>),
    /// A section of an option gets another name, or is dissolved (none).
    Section(String, String, Option<String>),
    /// Takes the pages or page items of the ids out of their option.
    Unassign(Vec<u64>),
    /// Removes the option of the name; its content stays in the project.
    Remove(String),
    /// Removes the switched-off option of the name and deletes its content.
    RemoveContent(String),
    /// Switches the options with a condition by the configurator options.
    ApplyConditions,
    /// Repairs the repairable findings of the verification.
    Repair,
}

/// What a step did, for the message of the pane.
#[derive(Debug, PartialEq)]
pub enum Done {
    Nothing,
    /// Changes of the batch.
    Changes(usize),
    Inserted(subproject::Inserted),
    /// Options switched by their conditions.
    Switched(usize),
    /// The findings repaired.
    Repaired(Vec<String>),
    /// Done with a note: the regions an assignment left out.
    Note(String),
}

/// Runs the click `step` as one undo step (an edit still open, a description typed, is committed first). Discarding a
/// subproject, the clicks on model options and the repair run the commands of the project management plugin; with the
/// plugin switched off they give [`plugin_off`] and change nothing (the pane disables them). The batch and taking out
/// and inserting a subproject have no command of their own and are steps of the pane. A step refused changes nothing.
pub fn projects_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<Done, String> {
    let command_step = matches!(step, Step::Discard(_) | Step::Define(_) | Step::Group(..) | Step::SetActive(..) | Step::Assign(..) | Step::Unassign(_) | Step::Remove(_) | Step::RemoveContent(_) | Step::AssignSection(..) | Step::Section(..) | Step::ApplyConditions | Step::Repair);
    if command_step && !commands_on(plugins) {
        return Err(plugin_off().to_string());
    }
    let mut run = |name: &str, args: serde_json::Value| plugins_ui::run_named(session, plugins, name, args);
    match step {
        Step::Discard(name) => run("discard_subproject", json!({ "name": name })).map(|_| Done::Nothing),
        Step::Define(name) => run("define_model_option", json!({ "name": name.trim() })).map(|_| Done::Nothing),
        Step::Group(name, group) => run("define_model_option", json!({ "name": name, "group": group.trim() })).map(|_| Done::Nothing),
        Step::SetActive(name, active) => run("set_model_option", json!({ "name": name, "active": active })).map(|_| Done::Nothing),
        Step::Assign(name, ids) => run("assign_model_option", json!({ "name": name, "ids": ids })).map(|a| a["note"].as_str().map_or(Done::Nothing, |note| Done::Note(note.into()))),
        Step::AssignSection(name, section, ids) => run("assign_model_option", json!({ "name": name, "section": section.trim(), "ids": ids })).map(|a| a["note"].as_str().map_or(Done::Nothing, |note| Done::Note(note.into()))),
        Step::Section(name, section, new) => {
            let mut args = json!({ "name": name, "section": section });
            if let Some(new) = new {
                args["new_name"] = json!(new.trim());
            }
            run("set_model_option_section", args).map(|_| Done::Nothing)
        }
        Step::Unassign(ids) => run("unassign_model_option", json!({ "ids": ids })).map(|_| Done::Nothing),
        Step::Remove(name) => run("remove_model_option", json!({ "name": name })).map(|_| Done::Nothing),
        Step::RemoveContent(name) => run("remove_model_option", json!({ "name": name, "content": true })).map(|_| Done::Nothing),
        Step::ApplyConditions => run("apply_model_options", json!({})).map(|a| Done::Switched(a["switched"].as_array().map_or(0, Vec::len))),
        Step::Batch(b) => {
            let mut n = 0;
            edit_copy(session, "change_project_properties", |prj| {
                n = b.apply(prj)?.len();
                Ok(())
            })?;
            Ok(Done::Changes(n))
        }
        Step::Extract { name, description, pages, date } => {
            edit_copy(session, "extract_subproject", |prj| subproject::extract(prj, &name, &description, &pages, &date).map(|_| ()))?;
            Ok(Done::Nothing)
        }
        Step::Insert(sub, date) => {
            let mut done = None;
            edit_copy(session, "insert_subproject", |prj| {
                done = Some(subproject::insert(prj, &sub, &date)?);
                Ok(())
            })?;
            Ok(done.map_or(Done::Nothing, Done::Inserted))
        }
        Step::Repair => run("check_project_data", json!({ "repair": true }))
            .map(|a| Done::Repaired(a["repaired"].as_array().map(|r| r.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default())),
    }
}

/// The description and condition typed into the row `row` of the model options, for the option `name`.
#[derive(Clone, Debug, PartialEq)]
pub struct OptionFields {
    pub row: usize,
    pub name: String,
    pub description: String,
    pub condition: String,
}

/// The descriptions and conditions `typed` instead of the project's, as an edit that stays open while the user types:
/// one undo step at the commit after the gesture. Each row names its option: the row when it still holds the option,
/// otherwise the option of the name; one that is gone is left out. Only these texts are compared (the content an
/// option hides holds measures, which may not be numbers).
pub fn open_model_options(session: &mut Session, typed: &[OptionFields]) -> Result<(), String> {
    let now = &session.prj.model_options;
    let row = |f: &OptionFields| now.options.get(f.row).is_some_and(|o| o.name == f.name).then_some(f.row).or_else(|| now.options.iter().position(|o| o.name == f.name));
    let changed: Vec<(usize, &OptionFields)> = typed.iter().filter_map(|f| row(f).map(|i| (i, f))).filter(|(i, f)| now.options[*i].description != f.description || now.options[*i].condition != f.condition).collect();
    if changed.is_empty() {
        return Ok(());
    }
    let mut after = now.clone();
    for (i, f) in changed {
        after.options[i].description = f.description.clone();
        after.options[i].condition = f.condition.clone();
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::model_options(now.clone()), FieldValue::model_options(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// What the pane asks the window to do.
#[derive(Default)]
pub struct ProjectsOut {
    pub notices: Vec<String>,
    pub action: Option<Action>,
}

/// The project management; `selection` holds the objects selected on the page, which an option may take or hide.
pub fn projects_pane(session: &mut Session, plugins: &Plugins, st: &mut ProjectsUi, selection: &mut BTreeSet<u64>, ui: &mut egui::Ui) -> ProjectsOut {
    let mut out = ProjectsOut::default();
    let mut step = None;
    let mut typed = Vec::new();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::segmented_tabs(
            ui,
            "projects_tabs",
            &[
                (Tab::Database, tr("Project database")),
                (Tab::Subprojects, tr("Subprojects")),
                (Tab::Options, tr("Options")),
                (Tab::Archive, tr("Archive and version")),
                (Tab::Verification, tr("Verification")),
            ],
            &mut st.tab,
        );
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("projects_tab_scroll").auto_shrink([false, false]).show(ui, |ui| match st.tab {
            Tab::Database => out.action = database_tab(st, session.file_name.as_deref(), ui),
            Tab::Subprojects => (out.action, step) = subprojects_tab(&session.prj, plugins, st, ui),
            Tab::Options => step = options_tab(session, plugins, st, selection, ui, &mut typed),
            Tab::Archive => out.action = archive_tab(st, ui),
            Tab::Verification => (out.action, step) = verification_tab(&session.prj, plugins, st, ui),
        });
    });
    // The typing first: a click after it commits it as a step of its own.
    out.notices.extend(open_model_options(session, &typed).err());
    if let Some(step) = step {
        out.notices.extend(run_step(session, plugins, st, selection, step));
    }
    out
}

/// Runs the click `step` of the pane; one refused changes nothing and keeps what the pane shows. Gives what to tell.
pub fn run_step(session: &mut Session, plugins: &Plugins, st: &mut ProjectsUi, selection: &mut BTreeSet<u64>, step: Step) -> Option<String> {
    let define = matches!(step, Step::Define(_));
    let told = match projects_step(session, plugins, step) {
        Ok(Done::Switched(n)) => Some(tr_fmt!("{} options switched", n)),
        Ok(Done::Note(note)) => Some(note),
        Ok(Done::Repaired(repaired)) => {
            st.repaired = repaired;
            st.result = Some(verify::verify_with(&session.prj, &openecraft_analysis::checked_analysis(&session.prj)));
            None
        }
        Ok(_) => {
            if define {
                st.new_option.clear();
            }
            None
        }
        Err(e) => Some(e),
    };
    // Hidden objects can no longer be selected.
    selection.retain(|id| options::in_pages(&session.prj, *id));
    told
}

#[allow(clippy::too_many_lines)]
fn database_tab(st: &mut ProjectsUi, open_file: Option<&str>, ui: &mut egui::Ui) -> Option<Action> {
    if !fs::has_file_system() {
        ui.label(tr("The project database needs the desktop version: the browser cannot search folders."));
        return None;
    }
    let mut action = None;
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::FolderOpen, tr("Add folder…")).on_hover_text(tr("Adds the project files and archives of a folder and its subfolders")).clicked() {
                if let Some(folder) = fs::pick_folder() {
                    action = Some(Action::Scan(vec![folder]));
                }
            }
            if icons::text_button(ui, Icon::Rotate, tr("Update all")).clicked() {
                action = Some(Action::Scan(st.db.folders.clone()));
            }
            ui.checkbox(&mut st.verify_scan, tr("Verify while reading"));
        });
        let mut remove = None;
        for f in &st.db.folders {
            let menu = row_menu::begin(ui, ("folder", f));
            ui.horizontal(|ui| {
                if icons::button(ui, Icon::Delete, tr("Remove the folder from the database")).clicked() {
                    remove = Some(f.clone());
                }
                ui.label(f);
            });
            menu.end(ui);
        }
        if let Some(f) = remove {
            st.db.remove_folder(&f);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Search"));
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.query, 240.0))
                .on_hover_text(tr("Terms separated by ';': key=value (equal), key~text (contains) or text found anywhere"));
            if ui.button(tr("Select all")).clicked() {
                st.selected = st.db.search(&st.query).iter().map(|e| e.path.clone()).collect();
            }
            if ui.button(tr("Select none")).clicked() {
                st.selected.clear();
            }
        });
    });
    let found: Vec<Entry> = st.db.search(&st.query).into_iter().cloned().collect();
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        let cols = [
            Column::new("select", "").fixed(28.0),
            Column::new("name", tr("Name")),
            Column::new("description", tr("Description")),
            Column::new("company", tr("Company")),
            Column::new("date", tr("Date")),
            Column::new("revision", tr("Revision")),
            Column::new("pages", tr("Pages")),
            Column::new("check", tr("Check")),
            Column::new("file", tr("File")),
        ];
        let mut table = Table::new(ui, "project_db_grid", &cols).max_height(260.0);
        let row_texts: Vec<[String; 8]> = found.iter().map(|e| {
            let mut file = io::short_name(&e.path).to_string();
            if e.archive {
                file = tr_fmt!("{} (archive)", file);
            }
            if !e.parent.is_empty() {
                file = tr_fmt!("{} (subproject of {})", file, e.parent);
            }
            if !e.error.is_empty() {
                [e.error.clone(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), file]
            } else {
                let check = match e.verified {
                    Some((0, 0)) => "✔".to_string(),
                    Some((err, warn)) => super::errors_warnings(err, warn),
                    None => "–".to_string(),
                };
                [e.name.clone(), e.description.clone(), e.company.clone(), e.date.clone(), e.revision.clone(), e.pages.to_string(), check, file]
            }
        }).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                if col == 0 {
                    Vec::new()
                } else {
                    row_texts.iter().take(500).map(|r| r[col - 1].as_str()).collect()
                }
            });
        } else if let Some(col) = table.auto_size_column().filter(|&c| c > 0) {
            table.fit_content(ui, col, row_texts.iter().map(|r| r[col - 1].as_str()));
        }
        let mut order: Vec<usize> = (0..found.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| sort.compare(&row_texts[a][sort.column - 1], &row_texts[b][sort.column - 1]));
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                row_texts[i].iter().enumerate().fold(base_height, |h, (c, txt)| {
                    let Some(&w) = widths.get(c + 1) else { return h };
                    h.max(wrapped_cell_height(ui, txt, &font, w))
                })
            }).collect()
        }, |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let e = &found[i];
            let texts = &row_texts[i];
            let menu = row_menu::begin(row_ui, ("project", &e.path));
            let cell_label = |ui: &mut egui::Ui, txt: &str| {
                let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
                ui.add(label).on_hover_text(txt);
            };
            row.col(|ui| {
                let mut on = st.selected.contains(&e.path);
                if ui.checkbox(&mut on, "").changed() {
                    if on {
                        st.selected.insert(e.path.clone());
                    } else {
                        st.selected.remove(&e.path);
                    }
                }
            });
            if !e.error.is_empty() {
                row.col(|ui| {
                    let text = RichText::new(&e.error).color(crate::style::error());
                    let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
                    ui.add(label).on_hover_text(&e.error);
                });
                for _ in 0..6 {
                    row.col(|_| {});
                }
            } else {
                row.col(|ui| {
                    if wrap {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    }
                    let name = if open_file == Some(e.path.as_str()) { RichText::new(&e.name).strong() } else { RichText::new(&e.name) };
                    if ui.link(name).on_hover_text(tr("Open the project")).offered(tr("Open the project")).clicked() {
                        action = Some(Action::Open(e.path.clone()));
                    }
                });
                for text in &texts[1..7] {
                    row.col(|ui| cell_label(ui, text));
                }
            }
            row.col(|ui| {
                let label = if wrap { egui::Label::new(&texts[7]).wrap() } else { egui::Label::new(&texts[7]).truncate() };
                ui.add(label).on_hover_text(&e.path);
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
        if found.is_empty() {
            ui.weak(tr("No projects. Add a folder with project files."));
        }
        let selected: Vec<String> = st.selected.iter().filter(|p| st.db.entries.iter().any(|e| &e.path == *p && e.error.is_empty())).cloned().collect();
        openecraft_ui::ui_kit::hairline(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr_fmt!("{} projects selected", selected.len()));
            if ui.add_enabled(!selected.is_empty(), egui::Button::new(tr("Verify selected"))).clicked() {
                for p in &selected {
                    if let Ok(bytes) = fs::read_file(p) {
                        st.db.upsert(Entry::read(p, &bytes, Some(openecraft_analysis::checked_analysis)));
                    }
                }
            }
            egui::ComboBox::from_id_salt("copy_scope").selected_text(st.copy_scope.title()).show_ui(ui, |ui| {
                for scope in openecraft_core::project_copy::Scope::ALL {
                    ui.selectable_value(&mut st.copy_scope, scope, scope.title()).on_hover_text(scope.tip());
                }
            });
            if ui.add_enabled(!selected.is_empty(), egui::Button::new(tr("Copy selected…"))).on_hover_text(tr("Copies the selected projects into a folder, each stored as its original")).clicked() {
                action = Some(Action::Copy(selected.clone()));
            }
        });
    });
    let selected: Vec<String> = st.selected.iter().filter(|p| st.db.entries.iter().any(|e| &e.path == *p && e.error.is_empty())).cloned().collect();
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Change project properties of the selected projects"));
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("batch_op").selected_text(st.op.title()).show_ui(ui, |ui| {
                for op in [BatchOp::Set, BatchOp::Remove, BatchOp::Replace, BatchOp::Rename] {
                    ui.selectable_value(&mut st.op, op, op.title());
                }
            });
            ui.label(tr("Property"));
            let keys: Vec<String> = projects::FIELDS.iter().map(|f| f.to_string()).chain(st.db.property_keys()).collect();
            egui::ComboBox::from_id_salt("batch_key").selected_text(st.key.clone()).show_ui(ui, |ui| {
                if st.op == BatchOp::Replace {
                    ui.selectable_value(&mut st.key, "*".into(), tr("* (all)"));
                }
                for k in keys {
                    ui.selectable_value(&mut st.key, k.clone(), k);
                }
            });
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.key, 140.0)).on_hover_text(tr("Field (name, description, company, creator, date, revision) or project property"));
            match st.op {
                BatchOp::Set => {
                    ui.label(tr("Value"));
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.value, 160.0));
                }
                BatchOp::Remove => {}
                BatchOp::Replace => {
                    ui.label(tr("Find"));
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.value, 110.0));
                    ui.label(tr("Replace with"));
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.with, 110.0));
                }
                BatchOp::Rename => {
                    ui.label(tr("New name"));
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.value, 140.0));
                }
            }
            if ui.add_enabled(!selected.is_empty() && !st.key.trim().is_empty(), egui::Button::new(tr_fmt!("Apply to {} projects", selected.len()))).clicked() {
                action = Some(Action::Batch(selected.clone()));
            }
        });
        if !st.log.is_empty() {
            egui::ScrollArea::vertical().id_salt("batch_log").max_height(120.0).show(ui, |ui| {
                for l in &st.log {
                    ui.label(l);
                }
            });
        }
    });
    action
}

fn subprojects_tab(prj: &Project, plugins: &Plugins, st: &mut ProjectsUi, ui: &mut egui::Ui) -> (Option<Action>, Option<Step>) {
    let mut action = None;
    let page_name = |id: &u64| prj.pages.iter().find(|p| p.id == *id).map(|p| p.name.clone()).unwrap_or_else(|| "?".into());
    let mut discard = None;
    let on = commands_on(plugins);
    openecraft_ui::ui_kit::card(ui, |ui| {
        if let Some(p) = &prj.subprojects.parent {
            ui.label(tr_fmt!("This project is subproject {} of {} (taken out {}). Save it and insert it into the main project when the work is done.", p.name, p.project, p.exported));
            openecraft_ui::ui_kit::hairline(ui);
        }
        if prj.subprojects.children.is_empty() {
            ui.weak(tr("No subprojects were taken out of this project."));
        } else {
            let cols = [
                Column::new("name", tr("Name")),
                Column::new("pages", tr("Pages")),
                Column::new("state", tr("State")),
                Column::new("actions", "").fixed(88.0),
            ];
            let mut table = Table::new(ui, "subprojects_grid", &cols).max_height(220.0);
            let sub_pages: Vec<String> = prj.subprojects.children.iter().map(|c| c.pages.iter().map(page_name).collect::<Vec<_>>().join(", ")).collect();
            let sub_states: Vec<String> = prj.subprojects.children.iter().map(|c| if c.out { tr_fmt!("Out since {} (pages locked)", c.exported) } else { tr_fmt!("Inserted {}", c.inserted) }).collect();
            if table.fit_all_requested() {
                table.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => prj.subprojects.children.iter().take(500).map(|c| c.name.as_str()).collect(),
                        1 => sub_pages.iter().take(500).map(String::as_str).collect(),
                        2 => sub_states.iter().take(500).map(String::as_str).collect(),
                        _ => Vec::new(),
                    }
                });
            } else if let Some(col) = table.auto_size_column() {
                match col {
                    0 => table.fit_content(ui, col, prj.subprojects.children.iter().map(|c| c.name.as_str())),
                    1 => table.fit_content(ui, col, sub_pages.iter().map(String::as_str)),
                    2 => table.fit_content(ui, col, sub_states.iter().map(String::as_str)),
                    _ => {}
                }
            }
            let mut order: Vec<usize> = (0..prj.subprojects.children.len()).collect();
            if let Some(sort) = table.sort() {
                order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => prj.subprojects.children[i].name.as_str(),
                        1 => sub_pages[i].as_str(),
                        2 => sub_states[i].as_str(),
                        _ => "",
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            let wrap = table.wrap();
            table.hold_order(ui, &mut order);
            table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                order.iter().map(|&i| {
                    [prj.subprojects.children[i].name.as_str(), sub_pages[i].as_str(), sub_states[i].as_str()].iter().enumerate().fold(base_height, |h, (col, txt)| {
                        let Some(&w) = widths.get(col) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
                }).collect()
            }, |_, _| {}, |row_ui, mut row| {
                let i = order[row.index()];
                let c = &prj.subprojects.children[i];
                let menu = row_menu::begin(row_ui, ("subproject", &c.name));
                row.col(|ui| {
                    let label = if wrap { egui::Label::new(&c.name).wrap() } else { egui::Label::new(&c.name).truncate() };
                    ui.add(label).on_hover_text(&c.description);
                });
                row.col(|ui| {
                    let label = if wrap { egui::Label::new(&sub_pages[i]).wrap() } else { egui::Label::new(&sub_pages[i]).truncate() };
                    ui.add(label).on_hover_text(&sub_pages[i]);
                });
                row.col(|ui| {
                    let label = if wrap { egui::Label::new(&sub_states[i]).wrap() } else { egui::Label::new(&sub_states[i]).truncate() };
                    ui.add(label).on_hover_text(&sub_states[i]);
                });
                row.col(|ui| {
                    if c.out
                        && ui.add_enabled(on, egui::Button::new(tr("Discard"))).on_hover_text(tr("Gives up a subproject: its pages are unlocked again")).offered(tr("Discard")).refused(plugin_off()).clicked()
                    {
                        discard = Some(c.name.clone());
                    }
                });
                menu.end_at(row_ui, &[row.response().rect]);
            });
        }
        if ui.button(tr("Insert edited subproject…")).on_hover_text(tr("Its pages replace the pages taken out")).clicked() {
            action = Some(Action::Insert);
        }
    });
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Take out a subproject"));
        egui::Grid::new("new_subproject").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label(tr("Name"));
            ui.text_edit_singleline(&mut st.sub_name);
            ui.end_row();
            ui.label(tr("Description"));
            ui.text_edit_singleline(&mut st.sub_description);
            ui.end_row();
            ui.label(tr("Structure"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut st.sub_structure).hint_text(tr("=A1+CAB1")).desired_width(140.0));
                if ui.button(tr("Choose pages")).on_hover_text(tr("Chooses the pages whose structure starts with this")).clicked() {
                    if let Ok(ids) = subproject::select_pages(prj, &[], &st.sub_structure) {
                        st.sub_pages = ids.into_iter().collect();
                    }
                }
            });
            ui.end_row();
        });
        egui::ScrollArea::vertical().id_salt("sub_pages").max_height(220.0).show(ui, |ui| {
            for pg in &prj.pages {
                if pg.kind.enclosure().is_some() {
                    continue;
                }
                let mut on = st.sub_pages.contains(&pg.id);
                let label = format!("{} {}", openecraft_core::structure::page_full_name(pg), pg.description);
                if ui.add_enabled(!pg.locked || on, egui::Checkbox::new(&mut on, label)).changed() {
                    if on {
                        st.sub_pages.insert(pg.id);
                    } else {
                        st.sub_pages.remove(&pg.id);
                    }
                }
            }
        });
        let n = st.sub_pages.len();
        if ui.add_enabled(n > 0 && !st.sub_name.trim().is_empty(), egui::Button::new(tr_fmt!("Take out {} pages…", n))).clicked() {
            action = Some(Action::Extract);
        }
    });
    (action, discard.map(Step::Discard))
}

/// The options the pane lists, by their place in the project: those without a group, then each group by its name.
/// `text` is looked for in the name and the group; `state` leaves only the active or the inactive ones.
pub fn option_rows(prj: &Project, text: &str, state: Option<bool>) -> Vec<(String, Vec<usize>)> {
    let text = text.trim().to_lowercase();
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, o) in prj.model_options.options.iter().enumerate() {
        if state.is_some_and(|s| s != o.active) || ![&o.name, &o.group].iter().any(|t| t.to_lowercase().contains(&text)) {
            continue;
        }
        match groups.iter_mut().find(|(name, _)| *name == o.group) {
            Some((_, rows)) => rows.push(i),
            None => groups.push((o.group.clone(), vec![i])),
        }
    }
    groups.sort_by(|(a, _), (b, _)| b.is_empty().cmp(&a.is_empty()).then_with(|| openecraft_core::model::natural_cmp(a, b)));
    groups
}

/// A row of the table of the model options.
#[derive(Clone, Copy)]
enum OptionRow<'a> {
    /// The head of a group: its name, how many options are listed in it and whether they are shown.
    Group(&'a str, usize, bool),
    /// The option at its place in the project.
    Option(usize),
    /// A section of that option with its objects.
    Section(usize, &'a str, &'a BTreeSet<u64>),
}

/// What the rows of the model options are drawn from.
struct OptionsShown<'a> {
    prj: &'a Project,
    page_id: u64,
    selection: Vec<u64>,
    /// The commands of the plugin are there.
    on: bool,
}

impl OptionsShown<'_> {
    /// Why a control is greyed out when the plugin is off; otherwise its own reason shows (or none).
    fn why(&self, r: egui::Response) -> egui::Response {
        if self.on { r } else { r.refused(plugin_off()) }
    }
}

/// Draws the model options; the descriptions and conditions as typed go to `typed`, applied after drawing.
fn options_tab(session: &Session, plugins: &Plugins, st: &mut ProjectsUi, selected: &mut BTreeSet<u64>, ui: &mut egui::Ui, typed: &mut Vec<OptionFields>) -> Option<Step> {
    let mut step = None;
    let prj: &Project = &session.prj;
    let page_id = prj.pages.get(session.page).map(|p| p.id).unwrap_or(0);
    let shown = OptionsShown { prj, page_id, selection: selected.iter().copied().collect(), on: commands_on(plugins) };
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.weak(tr("Content of an inactive option is not evaluated, reported or exported. On its page it is drawn faint or hidden (View › Switched-off options)."));
        if let Some(o) = prj.model_options.option_of(page_id) {
            ui.label(tr_fmt!("The current page belongs to option {}.", o.name));
        }
        let row = options_table(&shown, st, selected, ui, typed);
        let asked = option_leaving(&shown, st, ui);
        openecraft_ui::ui_kit::hairline(ui);
        step = options_below(&shown, st, ui).or(asked).or(row);
    });
    // Hidden objects can no longer be selected.
    selected.retain(|id| options::in_pages(prj, *id));
    step
}

/// The filter of the options by name or group and by state.
fn option_filter(st: &mut ProjectsUi, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.option_filter).hint_text(tr("Filter…")).desired_width(160.0)).on_hover_text(tr("Name or group"));
        for (state, label) in [(None, tr("All")), (Some(true), tr("Switched on")), (Some(false), tr("Switched off"))] {
            ui.selectable_value(&mut st.option_state, state, label);
        }
    });
}

/// A cell whose field keeps the keyboard when its row moves: `name` is the option, and its section.
fn option_cell(row: &mut TableRow, column: &str, name: &[&str], draw: impl FnOnce(&mut egui::Ui)) {
    row.col(|ui| {
        ui.scope_builder(egui::UiBuilder::new().scope_id(egui::Id::unique(("model_option", column, name))), draw);
    });
}

/// The options by group, one row each, with their sections below them.
fn options_table(shown: &OptionsShown, st: &mut ProjectsUi, selected: &mut BTreeSet<u64>, ui: &mut egui::Ui, typed: &mut Vec<OptionFields>) -> Option<Step> {
    let mut step = None;
    let options = &shown.prj.model_options.options;
    // One option needs no filter, and one typed before does not hide it.
    let several = options.len() > 1;
    if several {
        option_filter(st, ui);
    }
    let mut groups = if several { option_rows(shown.prj, &st.option_filter, st.option_state) } else { option_rows(shown.prj, "", None) };
    if several && groups.is_empty() {
        ui.weak(tr("No option fits the filter."));
    }
    let columns = [
        Column::new("active", tr("Active")).fixed(52.0),
        Column::new("name", tr("Name")),
        Column::new("group", tr("Group")),
        Column::new("description", tr("Description")),
        Column::new("condition", tr("Condition")),
        Column::new("content", tr("Content")),
        Column::new("actions", "").fixed(320.0),
    ];
    let mut table = Table::new(ui, "model_options", &columns).max_height(260.0);
    let contents: Vec<String> = options.iter().map(|o| tr_fmt!("{} objects, {} pages", o.members.len(), options::page_count(shown.prj, o))).collect();
    let cell = |i: usize, column: usize| match column {
        1 => options[i].name.as_str(),
        2 => options[i].group.as_str(),
        3 => options[i].description.as_str(),
        4 => options[i].condition.as_str(),
        5 => contents[i].as_str(),
        _ => "",
    };
    if table.fit_all_requested() {
        table.fit_all_content(ui, |column| (0..options.len().min(500)).map(|i| cell(i, column)).collect::<Vec<&str>>());
    } else if let Some(column) = table.auto_size_column() {
        table.fit_content(ui, column, (0..options.len()).map(|i| cell(i, column)));
    }
    // Sorted within their groups.
    if let Some(sort) = table.sort() {
        for (_, held) in &mut groups {
            held.sort_by(|&a, &b| sort.compare(cell(a, sort.column), cell(b, sort.column)));
        }
    }
    let mut order: Vec<usize> = groups.iter().flat_map(|(_, held)| held.iter().copied()).collect();
    table.hold_order(ui, &mut order);
    let mut place = vec![0; options.len()];
    for (at, i) in order.iter().enumerate() {
        place[*i] = at;
    }
    for (_, held) in &mut groups {
        held.sort_by_key(|i| place[*i]);
    }
    // A search looks into the folded groups too.
    let searching = several && !st.option_filter.trim().is_empty();
    let mut rows: Vec<OptionRow> = Vec::new();
    for (group, held) in &groups {
        let open = group.is_empty() || searching || !st.closed_groups.contains(group);
        if !group.is_empty() {
            rows.push(OptionRow::Group(group, held.len(), open));
        }
        if open {
            for &i in held {
                rows.push(OptionRow::Option(i));
                rows.extend(options[i].sections.iter().map(|(name, ids)| OptionRow::Section(i, name, ids)));
            }
        }
    }
    let here: BTreeSet<u64> = shown.prj.pages.iter().find(|pg| pg.id == shown.page_id).map(options::item_ids).unwrap_or_default().into_iter().collect();
    let (mut typing, mut naming) = (false, false);
    table.show(ui, rows.len(), |_, _| {}, |row_ui, mut row| {
        let i = match rows[row.index()] {
            OptionRow::Option(i) => i,
            OptionRow::Group(group, n, open) => return group_row(st, (group, n, open), searching, &mut row),
            OptionRow::Section(i, section, ids) => {
                let option = options[i].name.as_str();
                let menu = row_menu::begin(row_ui, ("option_section", option, section));
                naming |= section_name(shown, st, (option, section), &mut row);
                let on_page: BTreeSet<u64> = ids.intersection(&here).copied().collect();
                if let Some(clicked) = section_actions(shown, (option, section), ids.len(), on_page, selected, &mut row) {
                    step = Some(clicked);
                }
                return menu.end_at(row_ui, &[row.response().rect]);
            }
        };
        let o = &options[i];
        let menu = row_menu::begin(row_ui, ("option", &o.name));
        let mut fields = OptionFields { row: i, name: o.name.clone(), description: o.description.clone(), condition: o.condition.clone() };
        if let Some(clicked) = option_switch(shown, o, &mut row) {
            step = Some(clicked);
        }
        typing |= option_group(shown, st, o, &mut row);
        option_fields(shown, &mut fields, &mut row);
        row.col(|ui| {
            ui.add(egui::Label::new(&contents[i]).truncate()).on_hover_text(&contents[i]);
        });
        if let Some(clicked) = option_actions(shown, st, o, &mut row) {
            step = Some(clicked);
        }
        typed.push(fields);
        menu.end_at(row_ui, &[row.response().rect]);
    });
    if step.is_none() && !typing {
        step = typed_group(shown, st, ui);
    }
    if step.is_none() && !naming {
        step = typed_section(shown, st, ui);
    }
    step
}

/// The head of a group: a click folds or unfolds it, but not while a search looks into all.
fn group_row(st: &mut ProjectsUi, (group, n, open): (&str, usize, bool), searching: bool, row: &mut TableRow) {
    row.col(|_| {});
    option_cell(row, "head", &[group], |ui| {
        let text = format!("{group} ({n})");
        let icon = if open { Icon::ChevronDown } else { Icon::ChevronRight };
        let r = ui.add_enabled_ui(!searching, |ui| icons::text_button(ui, icon, &text)).inner.on_hover_text(&text);
        if r.clicked() && !st.closed_groups.remove(group) {
            st.closed_groups.insert(group.to_string());
        }
    });
    for _ in 0..5 {
        row.col(|_| {});
    }
}

/// The cells of the name of the section `section` of `option`, whose text is kept in `st` until the field is left
/// ([`typed_section`]). Whether it is being typed.
fn section_name(shown: &OptionsShown, st: &mut ProjectsUi, (option, section): (&str, &str), row: &mut TableRow) -> bool {
    let mut naming = false;
    row.col(|_| {});
    option_cell(row, "section", &[option, section], |ui| {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let own = |typed: &Option<(String, String, String)>| typed.as_ref().filter(|t| t.0 == option && t.1 == section).map(|t| t.2.clone());
            let mut name = own(&st.section_name).unwrap_or_else(|| section.to_string());
            let w = ui.available_width().max(40.0);
            let r = shown.why(ui.add_enabled(shown.on, egui::TextEdit::singleline(&mut name).desired_width(w)).on_hover_text(tr("Section of the option")));
            if r.changed() {
                st.section_name = Some((option.to_string(), section.to_string(), name));
            }
            naming = r.has_focus() && own(&st.section_name).is_some();
        });
    });
    naming
}

/// The step of a name typed for a section, once its field is left or its row is scrolled out of the table; Escape and an
/// empty name keep the old one.
fn typed_section(shown: &OptionsShown, st: &mut ProjectsUi, ui: &egui::Ui) -> Option<Step> {
    let (option, section, name) = st.section_name.take()?;
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let there = shown.prj.model_options.get(&option).is_some_and(|o| o.sections.contains_key(&section));
    let other = !name.trim().is_empty() && name.trim() != section;
    (shown.on && there && other && !escaped).then_some(Step::Section(option, section, Some(name)))
}

/// The other cells of the section `section` of `option` with `n` objects: how many they are, and its buttons.
/// `on_page` are its objects on the open page, which go to `selected`.
fn section_actions(shown: &OptionsShown, (option, section): (&str, &str), n: usize, on_page: BTreeSet<u64>, selected: &mut BTreeSet<u64>, row: &mut TableRow) -> Option<Step> {
    let mut step = None;
    for _ in 0..3 {
        row.col(|_| {});
    }
    row.col(|ui| {
        ui.add(egui::Label::new(tr_fmt!("{} objects", n)).truncate());
    });
    row.col(|ui| {
        ui.horizontal(|ui| {
            if ui.add_enabled(!on_page.is_empty(), egui::Button::new(tr("Select"))).on_hover_text(tr("Selects the objects of the section on the open page")).offered(tr("Select")).clicked() {
                *selected = on_page;
            }
            if ui.add_enabled(shown.on, egui::Button::new(tr("Dissolve"))).on_hover_text(tr("Removes the section; its objects stay in the option")).offered(tr("Dissolve")).refused(plugin_off()).clicked() {
                step = Some(Step::Section(option.to_string(), section.to_string(), None));
            }
        });
    });
    step
}

/// The step that makes `ids` content of `option`, in the section named below the table.
fn assign(st: &ProjectsUi, option: &str, ids: Vec<u64>) -> Step {
    match st.option_section.trim() {
        "" => Step::Assign(option.into(), ids),
        section => Step::AssignSection(option.into(), section.into(), ids),
    }
}

/// The cells of whether the option `o` is active and of its name.
fn option_switch(shown: &OptionsShown, o: &options::ModelOption, row: &mut TableRow) -> Option<Step> {
    let mut step = None;
    option_cell(row, "active", &[&o.name], |ui| {
        let mut active = o.active;
        let can = shown.on && o.condition.trim().is_empty();
        // The one choice of a group shows as such; a click on the chosen one switches it off.
        let r = if o.group.is_empty() {
            ui.add_enabled(can, egui::Checkbox::new(&mut active, ""))
        } else {
            ui.add_enabled(can, egui::RadioButton::new(active, "")).on_hover_text(tr("Switches the other options of its group off"))
        };
        if r.on_disabled_hover_text(if shown.on { tr("Follows its condition: use Apply conditions") } else { plugin_off() }).clicked() {
            step = Some(Step::SetActive(o.name.clone(), !o.active));
        }
    });
    row.col(|ui| {
        ui.add(egui::Label::new(&o.name).truncate()).on_hover_text(&o.name);
    });
    step
}

/// The cell of the group of the option `o`, whose text is kept in `st` until the field is left ([`typed_group`]). Whether
/// it is being typed.
fn option_group(shown: &OptionsShown, st: &mut ProjectsUi, o: &options::ModelOption, row: &mut TableRow) -> bool {
    let mut typing = false;
    option_cell(row, "group", &[&o.name], |ui| {
        let own = |typed: &Option<(String, String)>| typed.as_ref().filter(|(name, _)| *name == o.name).map(|(_, group)| group.clone());
        let mut group = own(&st.option_group).unwrap_or_else(|| o.group.clone());
        let w = ui.available_width().max(40.0);
        let r = shown.why(ui.add_enabled(shown.on, openecraft_ui::ui_kit::text_field(ui, &mut group, w)).on_hover_text(tr("Only one option of a group is active")));
        if r.changed() {
            st.option_group = Some((o.name.clone(), group));
        }
        typing = r.has_focus() && own(&st.option_group).is_some();
    });
    typing
}

/// The step of a group typed, once its field is left or its row is scrolled out of the table; Escape keeps the old one.
fn typed_group(shown: &OptionsShown, st: &mut ProjectsUi, ui: &egui::Ui) -> Option<Step> {
    let (name, group) = st.option_group.take()?;
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let other = shown.prj.model_options.get(&name).is_some_and(|o| o.group != group.trim());
    (shown.on && other && !escaped).then_some(Step::Group(name, group))
}

/// The cells of the description and the condition of an option.
fn option_fields(shown: &OptionsShown, fields: &mut OptionFields, row: &mut TableRow) {
    let config = &shown.prj.configuration;
    option_cell(row, "description", &[&fields.name], |ui| {
        let w = ui.available_width().max(40.0);
        shown.why(ui.add_enabled(shown.on, openecraft_ui::ui_kit::text_field(ui, &mut fields.description, w)));
    });
    option_cell(row, "condition", &[&fields.name], |ui| {
        ui.horizontal(|ui| {
            let invalid = !fields.condition.trim().is_empty() && config.holds(&fields.condition).is_err();
            let w = (ui.available_width() - if invalid { 22.0 } else { 0.0 }).max(40.0);
            let r = shown.why(ui.add_enabled(shown.on, egui::TextEdit::singleline(&mut fields.condition).hint_text(tr("HEATER=yes")).desired_width(w)));
            if !fields.condition.trim().is_empty() {
                if let Err(e) = config.holds(&fields.condition) {
                    r.on_hover_text(&e);
                    ui.colored_label(crate::style::error(), "⚠").on_hover_text(e);
                }
            }
        });
    });
}

/// The cell of the buttons of the option `o`.
fn option_actions(shown: &OptionsShown, st: &mut ProjectsUi, o: &options::ModelOption, row: &mut TableRow) -> Option<Step> {
    let mut step = None;
    let on = shown.on;
    row.col(|ui| {
        ui.horizontal(|ui| {
            if shown.why(ui.add_enabled(on && !shown.selection.is_empty(), egui::Button::new(tr("Assign selection"))).offered(tr("Assign selection"))).clicked() {
                step = Some(assign(st, &o.name, shown.selection.clone()));
            }
            if ui.add_enabled(on, egui::Button::new(tr("Assign page"))).on_hover_text(tr("Makes the current page content of the option")).offered(tr("Assign page")).refused(plugin_off()).clicked() {
                step = Some(assign(st, &o.name, vec![shown.page_id]));
            }
            if ui.add_enabled_ui(on, |ui| icons::button(ui, Icon::Delete, tr("Removes the option; its content stays in the project"))).inner.refused(plugin_off()).clicked() {
                // A switched-off option may take its content with it: the pane asks.
                if o.active || o.members.is_empty() {
                    step = Some(Step::Remove(o.name.clone()));
                } else {
                    st.option_leaving = Some(o.name.clone());
                }
            }
        });
    });
    step
}

/// Asks what becomes of the content of the switched-off option that is to be removed.
fn option_leaving(shown: &OptionsShown, st: &mut ProjectsUi, ui: &mut egui::Ui) -> Option<Step> {
    let mut step = None;
    let o = st.option_leaving.take().and_then(|name| shown.prj.model_options.get(&name)).filter(|o| !o.active)?;
    openecraft_ui::ui_kit::hairline(ui);
    ui.label(tr_fmt!("Remove the switched-off option {}? It has {} objects, {} of them pages.", o.name, o.members.len(), options::page_count(shown.prj, o)));
    ui.horizontal_wrapped(|ui| {
        let delete = ui.add_enabled(shown.on, egui::Button::new(tr("Delete its content too"))).on_hover_text(tr("Deletes the pages and objects of the option from the project")).on_disabled_hover_text(plugin_off());
        let keep = ui.add_enabled(shown.on, egui::Button::new(tr("Keep its content"))).on_hover_text(tr("Puts the pages and objects of the option back into the project")).on_disabled_hover_text(plugin_off());
        if delete.clicked() {
            step = Some(Step::RemoveContent(o.name.clone()));
        } else if keep.clicked() {
            step = Some(Step::Remove(o.name.clone()));
        } else if !ui.button(tr("Cancel")).clicked() {
            st.option_leaving = Some(o.name.clone());
        }
    });
    step
}

/// The controls below the options: a new one, taking content out and the conditions.
fn options_below(shown: &OptionsShown, st: &mut ProjectsUi, ui: &mut egui::Ui) -> Option<Step> {
    let mut step = None;
    let on = shown.on;
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.new_option).hint_text(tr("New option")).desired_width(160.0));
        if shown.why(ui.add_enabled_ui(on && !st.new_option.trim().is_empty(), |ui| icons::text_button(ui, Icon::Plus, tr("Add"))).inner).clicked() {
            step = Some(Step::Define(st.new_option.clone()));
            // The new option is listed, whatever the filter was.
            st.option_filter.clear();
            st.option_state = None;
        }
        ui.add(egui::TextEdit::singleline(&mut st.option_section).hint_text(tr("Section")).desired_width(120.0)).on_hover_text(tr("Assigned objects and pages go into this section of the option; empty: those in a section stay there"));
        if shown.why(ui.add_enabled(on && !shown.selection.is_empty(), egui::Button::new(tr("Take selection out of its option")))).clicked() {
            step = Some(Step::Unassign(shown.selection.clone()));
        }
        if ui.add_enabled(on, egui::Button::new(tr("Take page out of its option"))).on_disabled_hover_text(plugin_off()).clicked() {
            step = Some(Step::Unassign(vec![shown.page_id]));
        }
        if ui.add_enabled(on, egui::Button::new(tr("Apply conditions"))).on_hover_text(tr("Switches the options with a condition by the configurator options")).on_disabled_hover_text(plugin_off()).clicked() {
            step = Some(Step::ApplyConditions);
        }
    });
    step
}

fn archive_tab(st: &mut ProjectsUi, ui: &mut egui::Ui) -> Option<Action> {
    let mut action = None;
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.label(tr_fmt!("File format version {}. Files of older versions are converted when they are opened.", NEWEST_FORMAT));
        openecraft_ui::ui_kit::hairline(ui);
        ui.weak(tr("An archive (.oecz) is a ZIP file with the project, a manifest and the embedded documents and images as files of their own."));
        ui.weak(tr("A split project (.oecp) is a folder with one small file per page, device, part and embedded file, for version control such as git: File › Save as split project."));
        egui::Grid::new("archive_opts").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label(tr("Comment"));
            ui.text_edit_singleline(&mut st.comment);
            ui.end_row();
            ui.label(tr("Contents"));
            egui::ComboBox::from_id_salt("archive_scope").selected_text(st.archive_scope.title()).show_ui(ui, |ui| {
                for scope in Scope::ALL {
                    ui.selectable_value(&mut st.archive_scope, scope, scope.title()).on_hover_text(scope.tip());
                }
            });
            ui.end_row();
        });
        ui.checkbox(&mut st.pdf, tr("Add a PDF of all pages"));
        ui.checkbox(&mut st.compact, tr("Leave out checkpoints, release projects and wiring marks"));
        ui.checkbox(&mut st.no_history, tr("Leave out the history of the project folder (who changed what and when)"));
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Download, tr("Archive project…")).clicked() {
                action = Some(Action::Archive);
            }
            if icons::text_button(ui, Icon::FolderOpen, tr("Open archive…")).clicked() {
                action = Some(Action::OpenArchive);
            }
            if fs::has_file_system() && icons::text_button(ui, Icon::Undo, tr("Restore archive…")).on_hover_text(tr("Shows what the archive holds and what it replaces before it is written into a folder")).clicked() {
                action = Some(Action::RestoreFrom);
            }
        });
    });
    if let Some(r) = &mut st.restoring {
        ui.add_space(6.0);
        let mut close = false;
        openecraft_ui::ui_kit::card(ui, |ui| action = restore_card(r, ui, &mut close).or(action.take()));
        if close {
            st.restoring = None;
        }
    }
    if !st.messages.is_empty() {
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Messages"));
            for m in &st.messages {
                ui.label(m);
            }
        });
    }
    action
}

/// The archive to restore: what it is, the folder, and what happens to each file there.
fn restore_card(r: &mut Restoring, ui: &mut egui::Ui, close: &mut bool) -> Option<Action> {
    let mut action = None;
    openecraft_ui::ui_kit::card_header(ui, &tr_fmt!("Restore {}", io::short_name(&r.file)));
    let m = openecraft_core::archive::manifest(&r.bytes).unwrap_or_default();
    egui::Grid::new("restore_manifest").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        let scope = if m.scope.is_empty() { Scope::Full } else { Scope::parse(&m.scope).unwrap_or_default() };
        for (label, value) in [(tr("Project"), m.name.clone()), (tr("Revision"), m.revision.clone()), (tr("Date"), m.archived.clone()), (tr("Comment"), m.comment.clone()), (tr("Pages"), m.pages.to_string()), (tr("Contents"), scope.title().to_string())] {
            if !value.is_empty() {
                ui.label(label);
                ui.label(value);
                ui.end_row();
            }
        }
        ui.label(tr("Folder"));
        ui.horizontal(|ui| {
            if ui.button(tr("Choose…")).clicked() {
                action = Some(Action::RestoreInto);
            }
            ui.label(&r.folder);
        });
        ui.end_row();
    });
    let mut asks = false;
    match &r.plan {
        None => {
            ui.weak(tr("Choose the folder of the restored project to see what is replaced there."));
        }
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        Some(Ok(plan)) => {
            if let Some(why) = &plan.refused {
                ui.colored_label(ui.visuals().error_fg_color, why);
            } else {
                asks = plan.there.is_some();
                ui.label(tr_fmt!("{} files replaced, {} removed, {} new, {} unchanged", plan.count(Change::Replaced), plan.count(Change::Removed), plan.count(Change::New), plan.count(Change::Same)));
            }
            plan.notes.iter().for_each(|n| {
                ui.weak(n);
            });
            let row = ui.text_style_height(&egui::TextStyle::Body);
            egui::ScrollArea::both().id_salt("restore_files").max_height(220.0).auto_shrink([false, true]).show_rows(ui, row, plan.items.len(), |ui, rows| {
                for i in &plan.items[rows] {
                    ui.horizontal(|ui| {
                        let change = RichText::new(i.change.title());
                        ui.add_sized([90.0, row], egui::Label::new(if matches!(i.change, Change::Replaced | Change::Removed) { change.strong() } else { change.weak() }));
                        ui.label(&i.name);
                        ui.weak(tr_fmt!("{} bytes", i.bytes));
                    });
                }
            });
        }
    }
    if asks {
        ui.checkbox(&mut r.replace, tr("Replace the project in this folder; it is kept beside it"));
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(r.ready(), egui::Button::new(tr("Restore"))).clicked() {
            action = Some(Action::Restore);
        }
        *close = ui.button(tr("Cancel")).clicked();
    });
    action
}

fn verification_tab(prj: &Project, plugins: &Plugins, st: &mut ProjectsUi, ui: &mut egui::Ui) -> (Option<Action>, Option<Step>) {
    let (mut action, mut step) = (None, None);
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.weak(tr("Checks the project data (ids, references, device data, options, subprojects) together with the engineering checks."));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Verify project")).clicked() {
                st.result = Some(verify::verify_with(prj, &openecraft_analysis::checked_analysis(prj)));
                st.repaired.clear();
            }
            let repairable = st.result.as_ref().map_or(0, |v| v.repairable());
            let on = commands_on(plugins);
            let r = ui.add_enabled(on && repairable > 0, egui::Button::new(tr_fmt!("Repair {} findings", repairable)));
            if (if on { r } else { r.on_disabled_hover_text(plugin_off()) }).clicked() {
                step = Some(Step::Repair);
            }
        });
        for r in &st.repaired {
            ui.label(format!("✔ {r}"));
        }
        let Some(v) = &st.result else { return };
        openecraft_ui::ui_kit::hairline(ui);
        ui.label(tr_fmt!(
            "{} errors, {} warnings, {} notes in the project data; engineering check: {} errors, {} warnings",
            v.count(Severity::Error),
            v.count(Severity::Warning),
            v.count(Severity::Info),
            v.check_errors,
            v.check_warnings
        ));
        for f in &v.findings {
            let menu = row_menu::begin(ui, (&f.message, f.target));
            ui.horizontal_wrapped(|ui| {
                ui.label(severity_icon(ui, f.severity));
                let r = ui.add(egui::Label::new(&f.message).sense(egui::Sense::click()));
                if f.repairable {
                    ui.weak(tr("(repairable)"));
                }
                if let Some((page, id)) = f.target {
                    if r.on_hover_text(tr("Click to show")).offered(tr("Click to show")).clicked() {
                        action = Some(Action::Goto(page, id));
                    }
                }
            });
            menu.end(ui);
        }
        if v.findings.is_empty() {
            ui.label(tr("✔ The project data is consistent."));
        }
    });
    (action, step)
}

#[cfg(test)]
mod tests;
