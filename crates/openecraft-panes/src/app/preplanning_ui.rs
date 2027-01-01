//! Pre-planning window: the segment tree with the planned power, the selected
//! segment with its structure and planned devices (state against the schematic),
//! templates, page generation from page macros and the CSV / Excel exchange.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table};
use super::typed_text::typed_text;
use crate::session::Session;
use egui::{Color32, RichText};
use openecraft_api::Plugins;
use openecraft_core::engine::{self, FieldValue, Op, Origin, TypedOp};
use openecraft_core::index::Index;
use openecraft_core::macros::{self, MacroKind, MacroLibrary};
use openecraft_core::model::Project;
use openecraft_core::preplanning::{self as pp, Preplanning, SegmentTemplate, State};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

#[derive(Default)]
pub struct PreplanningUi {
    pub open: bool,
    pub selected: Option<u64>,
    pub template: String,
    /// The macro "Insert macro" adds the planned devices of.
    pub macro_name: String,
    pub message: String,
}

pub fn state_color(s: State) -> Color32 {
    match s {
        State::Planned => crate::style::neutral(),
        State::Engineered => crate::style::ok(),
        State::PartDiffers => crate::style::warning(),
        State::Gone => crate::style::error(),
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct PreplanningOut {
    /// Ask for a CSV / Excel file to import.
    pub import: bool,
    /// File name, filter and content to save.
    pub export: Option<(String, (&'static str, &'static str), Vec<u8>)>,
}

/// What the user did in the pane, done after drawing as one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Adds a segment below the segment (id; `None`: at the top level).
    AddSegment(Option<u64>),
    /// Adds a segment below the segment (id) from the template (name), with its values and devices.
    AddFromTemplate(u64, String),
    /// Removes the segment with everything below it.
    RemoveSegment(u64),
    /// Adds a planned device to the segment.
    AddDevice(u64),
    /// Removes the planned device (segment, row).
    RemoveDevice(u64, usize),
    /// Adds the devices of the template (name) to the segment.
    ApplyTemplate(u64, String),
    /// Saves the devices of the segment as the template (name).
    SaveTemplate(u64, String),
    /// Generates the pages of the segment and below (`None`: of all segments).
    Generate(Option<u64>),
    /// Adds the planned devices of the pre-planning representation of the macro (name) to the segment (roadmap 4.2).
    InsertMacro(u64, String),
}

/// Draws the pane; `macros` are the page macros generated pages come from.
pub fn preplanning_pane(session: &mut Session, plugins: &Plugins, st: &mut PreplanningUi, macros: &MacroLibrary, ui: &mut egui::Ui) -> PreplanningOut {
    let mut out = PreplanningOut::default();
    let mut export = None;
    let mut actions = Vec::new();
    let mut pre = session.prj.preplanning.clone();
    let mut edited = Edited::default();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if icons::text_button(ui, Icon::Plus, tr("Segment")).on_hover_text(tr("At the top level")).clicked() {
                    actions.push(Action::AddSegment(None));
                }
                let menu = row_menu::actions(ui, "preplanning");
                let sel = st.selected.filter(|id| pp::segment(&session.prj, *id).is_some());
                if ui.add_enabled_ui(sel.is_some(), |ui| icons::text_button(ui, Icon::Plus, tr("Sub-segment"))).inner.clicked() {
                    actions.extend(sel.map(|p| Action::AddSegment(Some(p))));
                }
                if ui.add_enabled_ui(sel.is_some(), |ui| icons::text_button(ui, Icon::Delete, tr("Remove segment"))).inner.on_hover_text(tr("With everything below it")).clicked() {
                    actions.extend(sel.map(Action::RemoveSegment));
                }
                menu.end_actions(ui.ctx());
                ui.separator();
                out.import = ui.button(tr("Import CSV / Excel…")).clicked();
                if ui.button(tr("Export CSV…")).clicked() {
                    export = Some(false);
                }
                if ui.button(tr("Export Excel…")).clicked() {
                    export = Some(true);
                }
                if ui.button(tr("Generate pages")).on_hover_text(tr("A schematic page per planned device with a macro that is not in the schematic yet (selected segment, otherwise all)")).clicked() {
                    actions.push(Action::Generate(sel));
                }
            });
            if !st.message.is_empty() {
                ui.weak(&st.message);
            }
        });
        egui::Panel::left("preplanning_tree").resizable(true).default_size(220.0).min_size(140.0).frame(egui::Frame::NONE.inner_margin(egui::Margin { right: 6, ..Default::default() })).show(ui, |ui| {
            openecraft_ui::ui_kit::card(ui, |ui| preplanning_tree(session, st, ui));
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 6, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("pp_detail").auto_shrink([false, false]).show(ui, |ui| {
                preplanning_segment(session, st, macros, &mut pre, &mut edited, &mut actions, ui);
            });
        });
    });
    match export {
        Some(true) => {
            let bytes = openecraft_core::xlsx::write(&[("Preplanning".into(), pp::sheet(&session.prj))]);
            out.export = Some(("preplanning.xlsx".into(), ("Excel", "xlsx"), bytes));
        }
        Some(false) => out.export = Some(("preplanning.csv".into(), ("CSV", "csv"), pp::csv(&session.prj).into_bytes())),
        None => {}
    }
    edited.apply(session, st, pre);
    for a in actions {
        preplanning_action(session, plugins, st, macros, a);
    }
    out
}

/// What the fields of the pane did in a frame: told by the widgets, not by comparing the
/// pre-planning (a power that is no number never equals itself).
#[derive(Default)]
pub struct Edited {
    /// A field changed its value.
    pub changed: bool,
    /// A field was left (another one took the focus, or a choice was made): the edit is done.
    pub done: bool,
}

impl Edited {
    /// Notes a text field of [`typed_text`]; gives its typed text when it changed.
    fn text(&mut self, (r, typed): (egui::Response, Option<String>)) -> Option<String> {
        self.changed |= typed.is_some();
        self.done |= r.lost_focus();
        typed
    }

    /// Notes another widget; `done`: its change is done at once.
    fn widget(&mut self, r: &egui::Response, done: bool) {
        self.changed |= r.changed();
        self.done |= r.lost_focus() || (done && r.changed());
    }

    /// Opens the edit `after` when a field changed and commits it when a field was left, so that
    /// tabbing from one field to the next makes one undo step per field.
    pub fn apply(self, session: &mut Session, st: &mut PreplanningUi, after: Preplanning) {
        if self.changed {
            open_edit(session, st, after);
        }
        if self.done && session.has_open_ops() {
            session.commit(true);
        }
    }
}

/// The pre-planning `after` instead of the project's, as an edit that stays open while the user
/// types or drags: one undo step at the commit after the gesture.
pub fn open_edit(session: &mut Session, st: &mut PreplanningUi, after: Preplanning) {
    if after != session.prj.preplanning {
        let op = TypedOp::set_field(FieldValue::preplanning(session.prj.preplanning.clone()), FieldValue::preplanning(after));
        if let Err(e) = session.apply_ops(vec![Op::Typed(op)]) {
            st.message = e.to_string();
        }
    }
}

/// Refuses a segment whose id another segment has too (an old file): what names it by id would reach the first.
fn exact(prj: &Project, id: u64) -> Result<(), String> {
    let n = prj.preplanning.segments.iter().filter(|s| s.id == id).count();
    if n == 0 {
        return Err(tr("Unknown segment").into());
    }
    if id == 0 || n > 1 {
        // By its name: the path of a segment whose id is repeated (or 0, the top level) follows the wrong parents.
        return Err(tr_fmt!("Segment {} shares its id with another segment and cannot be changed here", pp::segment(prj, id).map_or("", |s| s.name.as_str())));
    }
    Ok(())
}

/// The path the commands of the plugin name the segment by; refused when another segment has the same one.
fn path_of(prj: &Project, id: u64) -> Result<String, String> {
    exact(prj, id)?;
    let path = pp::path(prj, id);
    // The plugin trims the path it is given: a name with outer blanks may name another segment, or none.
    if openecraft_api::builtin::preplanning::find(prj, &path) != Ok(id) || prj.preplanning.segments.iter().filter(|s| pp::path(prj, s.id) == path).count() > 1 {
        return Err(tr_fmt!("There are several segments {}: rename one of them", path));
    }
    Ok(path)
}

/// Runs the command `name` of the pre-planning plugin as one undo step.
fn command(session: &mut Session, plugins: &Plugins, name: &str, args: Value) -> Result<Value, String> {
    if plugins.command(name).is_none() {
        return Err(tr("The pre-planning plugin is switched off").into());
    }
    super::plugins_ui::run_named(session, plugins, name, args)
}

/// Changes a copy of the project by `f` and applies the difference as one undo step named `command`
/// (for what no command of the plugin does: it needs the page macros or a file).
fn edit<R>(session: &mut Session, command: &str, f: impl FnOnce(&mut Project) -> Result<R, String>) -> Result<R, String> {
    let mut answer = None;
    session.edit_typed(Origin::Editor, command, |prj| {
        let mut next = Project::clone(prj);
        answer = Some(f(&mut next)?);
        Ok(engine::diff(prj, &next))
    })?;
    Ok(answer.expect("a step that succeeded has run its build"))
}

/// Does what the user asked for in the pane and shows its message or why it was refused.
pub fn preplanning_action(session: &mut Session, plugins: &Plugins, st: &mut PreplanningUi, macros: &MacroLibrary, action: Action) {
    let done = match action {
        Action::AddSegment(parent) => add_segment(session, plugins, parent, None).map(|id| {
            st.selected = Some(id);
            String::new()
        }),
        Action::AddFromTemplate(parent, template) => add_segment(session, plugins, Some(parent), Some(&template)).map(|id| {
            st.selected = Some(id);
            String::new()
        }),
        Action::RemoveSegment(id) => path_of(&session.prj, id).and_then(|path| command(session, plugins, "remove_segment", json!({ "segment": path }))).map(|_| {
            st.selected = None;
            String::new()
        }),
        // Without a tag the command gives the next free one and marks it as given automatically.
        Action::AddDevice(id) => path_of(&session.prj, id).and_then(|path| command(session, plugins, "plan_device", json!({ "segment": path }))).map(|_| String::new()),
        Action::RemoveDevice(id, row) => path_of(&session.prj, id).and_then(|path| {
            let devices = pp::segment(&session.prj, id).map(|s| s.devices.clone()).unwrap_or_default();
            let tag = devices.get(row).map(|d| d.tag.clone()).ok_or_else(|| tr_fmt!("No planned device {}", row + 1))?;
            if devices.iter().filter(|d| d.tag == tag).count() > 1 {
                return Err(tr_fmt!("There are several planned devices {} in the segment: change the tag of one of them", tag));
            }
            command(session, plugins, "remove_planned_device", json!({ "segment": path, "tag": tag })).map(|_| String::new())
        }),
        Action::ApplyTemplate(id, name) => path_of(&session.prj, id)
            .and_then(|path| command(session, plugins, "apply_segment_template", json!({ "segment": path, "template": name })))
            .map(|v| tr_fmt!("{} devices added", v["added"].as_u64().unwrap_or(0))),
        Action::SaveTemplate(id, name) => path_of(&session.prj, id).and_then(|path| command(session, plugins, "save_segment_template", json!({ "segment": path, "name": name }))).map(|_| String::new()),
        Action::Generate(root) => generate(session, macros, root),
        Action::InsertMacro(id, name) => path_of(&session.prj, id)
            .and_then(|path| insert_macro(session, plugins, macros, &path, &name))
            .map(|v| tr_fmt!("{} devices added", v["planned"].as_array().map_or(0, Vec::len))),
    };
    st.message = done.unwrap_or_else(|e| e);
}

/// Runs `insert_macro` of the drawing plugin with the macro `name` into the segment `path` as one undo step.
fn insert_macro(session: &mut Session, plugins: &Plugins, lib: &MacroLibrary, path: &str, name: &str) -> Result<Value, String> {
    if plugins.command("insert_macro").is_none() {
        return Err(tr("The plugin of this command is switched off").into());
    }
    let m = macros::find(&session.prj, lib, name).ok_or_else(|| tr("Unknown macro").to_string())?;
    let text = serde_json::to_string(m).map_err(|e| e.to_string())?;
    super::plugins_ui::run_named(session, plugins, "insert_macro", json!({ "segment": path, "macro": text }))
}

/// Adds a segment below `parent` (`None`: at the top level) with the first free name, from a `template` if one is
/// named; gives its id.
fn add_segment(session: &mut Session, plugins: &Plugins, parent: Option<u64>, template: Option<&str>) -> Result<u64, String> {
    let prj = &session.prj;
    let mut args = json!({});
    if let Some(p) = parent {
        args["parent"] = path_of(prj, p)?.into();
    }
    if let Some(t) = template {
        args["template"] = t.into();
    }
    let parent = parent.unwrap_or(0);
    let taken = |n: &str| prj.preplanning.segments.iter().any(|s| s.parent == parent && s.name == n);
    let name = (1..).map(|n| tr_fmt!("Segment {}", n)).find(|n| !taken(n)).unwrap_or_default();
    args["name"] = name.clone().into();
    command(session, plugins, "add_segment", args)?;
    // The command refuses a name the parent has already: the new segment is the one of that name.
    session.prj.preplanning.segments.iter().find(|s| s.parent == parent && s.name == name).map(|s| s.id).ok_or_else(|| tr("Unknown segment").into())
}

/// The templates: applied to the segment `id`, made from it, and the values new segments take from the chosen one.
fn template_card(id: u64, templates: &mut [SegmentTemplate], st: &mut PreplanningUi, edited: &mut Edited, actions: &mut Vec<Action>, ui: &mut egui::Ui) {
    let names: Vec<String> = templates.iter().map(|t| t.name.clone()).collect();
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Template"));
            egui::ComboBox::from_id_salt("pp_template").selected_text(st.template.as_str()).show_ui(ui, |ui| {
                for t in &names {
                    ui.selectable_value(&mut st.template, t.clone(), t);
                }
            });
            if ui.add_enabled(names.contains(&st.template), egui::Button::new(tr("Apply"))).clicked() {
                actions.push(Action::ApplyTemplate(id, st.template.clone()));
            }
            let add = ui.add_enabled(names.contains(&st.template), egui::Button::new(tr("New sub-segment from template")));
            if add.on_hover_text(tr("Adds a segment below this one with the preset values and the devices of the template")).clicked() {
                actions.push(Action::AddFromTemplate(id, st.template.clone()));
            }
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.template, 120.0).hint_text(tr("name")));
            if ui.add_enabled(!st.template.trim().is_empty(), egui::Button::new(tr("Save as template"))).clicked() {
                actions.push(Action::SaveTemplate(id, st.template.clone()));
            }
        });
        if let Some(t) = templates.iter_mut().find(|t| t.name == st.template) {
            template_presets(t, edited, ui);
        }
    });
}

/// The values new segments made from the template start with.
fn template_presets(t: &mut SegmentTemplate, edited: &mut Edited, ui: &mut egui::Ui) {
    ui.weak(tr("Values of new segments made from this template"));
    egui::Grid::new("pp_presets").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        for (key, title) in [("description", tr("Description")), ("function", tr("Function (=)")), ("location", tr("Location (+)"))] {
            let norm = if key == "description" { trimmed } else { unsigned };
            ui.label(title);
            let now = t.presets.get(key).cloned().unwrap_or_default();
            if let Some(text) = edited.text(typed_text(ui, ("pp_preset", &t.name, key), &now, norm, "", 200.0)) {
                preset(t, key, norm(&text));
            }
            ui.end_row();
        }
        ui.label(tr("Level of detail"));
        let mut level: u32 = t.presets.get("level").and_then(|l| l.parse().ok()).unwrap_or_default();
        let r = ui.add(egui::DragValue::new(&mut level).range(0..=99).clamp_existing_to_range(false));
        edited.widget(&r, false);
        edited.done |= r.drag_stopped();
        if r.changed() {
            preset(t, "level", if level == 0 { String::new() } else { level.to_string() });
        }
        ui.end_row();
    });
}

/// Sets the preset `key` of a template; an empty value is none.
fn preset(t: &mut SegmentTemplate, key: &str, value: String) {
    if value.is_empty() {
        t.presets.remove(key);
    } else {
        t.presets.insert(key.into(), value);
    }
}

/// Generates the pages of the segment `root` (`None`: of all segments) as one undo step; gives the message.
fn generate(session: &mut Session, macros: &MacroLibrary, root: Option<u64>) -> Result<String, String> {
    if let Some(id) = root {
        exact(&session.prj, id)?;
    }
    let (pages, missing) = edit(session, "generate_preplanning_pages", |prj| {
        let mut roots: Vec<u64> = match root {
            Some(id) => vec![id],
            None => prj.preplanning.segments.iter().filter(|s| s.parent == 0).map(|s| s.id).collect(),
        };
        roots.sort_unstable();
        roots.dedup();
        let (mut pages, mut missing) = (Vec::new(), Vec::new());
        for r in roots {
            let (p, m) = pp::generate(prj, r, macros);
            pages.extend(p);
            missing.extend(m.into_iter().filter(|m| !missing.contains(m)).collect::<Vec<_>>());
        }
        Ok((pages, missing))
    })?;
    Ok(if missing.is_empty() {
        tr_fmt!("{} pages generated", pages.len())
    } else {
        tr_fmt!("{} pages generated; macros not found: {}", pages.len(), missing.join(", "))
    })
}

pub fn preplanning_tree(session: &Session, st: &mut PreplanningUi, ui: &mut egui::Ui) {
    openecraft_ui::ui_kit::card_header(ui, tr("Segments"));
    egui::ScrollArea::vertical().id_salt("pp_tree").auto_shrink([false, false]).show(ui, |ui| {
        let rows: Vec<(usize, u64, String, f32, usize)> =
            pp::tree(&session.prj).into_iter().map(|(d, s)| (d, s.id, s.name.clone(), pp::power(&session.prj, s.id), s.devices.len())).collect();
        if rows.is_empty() {
            ui.weak(tr("No segments yet: add one, or import a CSV / Excel file."));
        }
        for (depth, id, name, power, n) in rows {
            ui.horizontal(|ui| {
                ui.add_space(16.0 * depth as f32);
                let text = if power > 0.0 { format!("{name}   ({n} · {power:.1} kW)") } else { format!("{name}   ({n})") };
                if ui.selectable_label(st.selected == Some(id), text).opens("preplanning", id, st.selected == Some(id)).clicked() {
                    st.selected = Some(id);
                }
            });
        }
    });
}

/// A text as the project holds it: trimmed.
fn trimmed(t: &str) -> String {
    t.trim().to_string()
}

/// A function or location as the project holds it: trimmed, without its sign.
fn unsigned(t: &str) -> String {
    t.trim().trim_start_matches(['=', '+']).to_string()
}

/// Draws the selected segment into `pre`, the pre-planning as edited; buttons add to `actions`.
#[allow(clippy::too_many_lines)]
pub fn preplanning_segment(session: &Session, st: &mut PreplanningUi, lib: &MacroLibrary, pre: &mut Preplanning, edited: &mut Edited, actions: &mut Vec<Action>, ui: &mut egui::Ui) {
    let Some(id) = st.selected.filter(|id| pp::segment(&session.prj, *id).is_some()) else {
        ui.weak(tr("Select a segment."));
        return;
    };
    let prj = &session.prj;
    let idx = Index::build(prj);
    let available = macros::available(prj, lib);
    let page_macros: Vec<String> = available.iter().filter(|m| m.kind == MacroKind::Page).map(|m| m.name.clone()).collect();
    let tags: Vec<(String, State)> = pp::segment(prj, id)
        .map(|s| {
            s.devices
                .iter()
                .map(|d| {
                    let t = pp::full_tag(prj, id, d);
                    let st = pp::state(prj, &idx, &t, d);
                    (t, st)
                })
                .collect()
        })
        .unwrap_or_default();
    let (inh_f, inh_l) = pp::structure(prj, id);
    let editable = exact(prj, id);
    // Outside of what is greyed out, so the reason stays legible.
    if let Err(e) = &editable {
        ui.colored_label(crate::style::warning(), e);
    }
    let Some(s) = pre.segments.iter_mut().find(|s| s.id == id) else { return };
    ui.add_enabled_ui(editable.is_ok(), |ui| {
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, &pp::path(prj, id));
            egui::Grid::new("pp_seg").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label(tr("Name"));
                if let Some(t) = edited.text(typed_text(ui, ("pp_name", id), &s.name, trimmed, "", 200.0)) {
                    let t = trimmed(&t);
                    if !t.is_empty() && !t.contains(pp::PATH_SEP) {
                        s.name = t;
                    }
                }
                ui.end_row();
                ui.label(tr("Description"));
                if let Some(t) = edited.text(typed_text(ui, ("pp_description", id), &s.description, trimmed, "", 200.0)) {
                    s.description = trimmed(&t);
                }
                ui.end_row();
                ui.label(tr("Function (=)"));
                if let Some(t) = edited.text(typed_text(ui, ("pp_function", id), &s.function, unsigned, &inh_f, 200.0)) {
                    s.function = unsigned(&t);
                }
                ui.end_row();
                ui.label(tr("Location (+)"));
                if let Some(t) = edited.text(typed_text(ui, ("pp_location", id), &s.location, unsigned, &inh_l, 200.0)) {
                    s.location = unsigned(&t);
                }
                ui.end_row();
                ui.label(tr("Level of detail"));
                ui.label(s.level.to_string());
                ui.end_row();
            });
        });
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            let cols = [
                Column::new("object", tr("Planning object")),
                Column::new("level", tr("Level of detail")),
                Column::new("tag", tr("Tag")),
                Column::new("kind", tr("Kind")),
                Column::new("description", tr("Description")),
                Column::new("power", tr("kW")),
                Column::new("voltage", tr("Voltage")),
                Column::new("part", tr("Part")),
                Column::new("macro", tr("Macro")),
                Column::new("state", tr("State")),
                Column::new("actions", "").fixed(32.0),
            ];
            let mut table = Table::new(ui, ("pp_dev", id), &cols).max_height(280.0);
            let levels: Vec<String> = s.devices.iter().map(|d| d.level.to_string()).collect();
            let powers: Vec<String> = s.devices.iter().map(|d| if d.power.is_finite() { format!("{:.2}", d.power) } else { "0".to_string() }).collect();
            let states: Vec<&str> = (0..s.devices.len()).map(|i| tags.get(i).map_or("", |(_, st)| st.title())).collect();
            if table.fit_all_requested() {
                table.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => s.devices.iter().take(500).map(|d| pp::kind_title(d.object)).collect(),
                        1 => levels.iter().take(500).map(String::as_str).collect(),
                        2 => s.devices.iter().take(500).map(|d| d.tag.as_str()).collect(),
                        3 => s.devices.iter().take(500).map(|d| d.kind.as_str()).collect(),
                        4 => s.devices.iter().take(500).map(|d| d.description.as_str()).collect(),
                        5 => powers.iter().take(500).map(String::as_str).collect(),
                        6 => s.devices.iter().take(500).map(|d| d.voltage.as_str()).collect(),
                        7 => s.devices.iter().take(500).map(|d| d.part.as_str()).collect(),
                        8 => s.devices.iter().take(500).map(|d| d.macro_name.as_str()).collect(),
                        9 => states.iter().take(500).copied().collect(),
                        _ => Vec::new(),
                    }
                });
            } else if let Some(col) = table.auto_size_column() {
                match col {
                    0 => table.fit_content(ui, col, s.devices.iter().map(|d| pp::kind_title(d.object))),
                    1 => table.fit_content(ui, col, levels.iter().map(String::as_str)),
                    2 => table.fit_content(ui, col, s.devices.iter().map(|d| d.tag.as_str())),
                    3 => table.fit_content(ui, col, s.devices.iter().map(|d| d.kind.as_str())),
                    4 => table.fit_content(ui, col, s.devices.iter().map(|d| d.description.as_str())),
                    5 => table.fit_content(ui, col, powers.iter().map(String::as_str)),
                    6 => table.fit_content(ui, col, s.devices.iter().map(|d| d.voltage.as_str())),
                    7 => table.fit_content(ui, col, s.devices.iter().map(|d| d.part.as_str())),
                    8 => table.fit_content(ui, col, s.devices.iter().map(|d| d.macro_name.as_str())),
                    9 => table.fit_content(ui, col, states.iter().copied()),
                    _ => {}
                }
            }
            let mut order: Vec<usize> = (0..s.devices.len()).collect();
            if let Some(sort) = table.sort() {
                order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => pp::kind_title(s.devices[i].object),
                        1 => levels[i].as_str(),
                        2 => s.devices[i].tag.as_str(),
                        3 => s.devices[i].kind.as_str(),
                        4 => s.devices[i].description.as_str(),
                        5 => powers[i].as_str(),
                        6 => s.devices[i].voltage.as_str(),
                        7 => s.devices[i].part.as_str(),
                        8 => s.devices[i].macro_name.as_str(),
                        9 => states[i],
                        _ => "",
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            table.hold_order(ui, &mut order);
            table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
                let i = order[row.index()];
                let d = &mut s.devices[i];
                let menu = row_menu::begin(row_ui, (id, row_menu::content(d)));
                row.col(|ui| {
                    let txt = pp::kind_title(d.object);
                    ui.add(egui::Label::new(txt).truncate()).on_hover_text(txt);
                });
                row.col(|ui| {
                    ui.label(&levels[i]);
                });
                for (key, field) in [("tag", &mut d.tag), ("kind", &mut d.kind), ("description", &mut d.description)] {
                    row.col(|ui| {
                        let w = ui.available_width().max(40.0);
                        if let Some(t) = edited.text(typed_text(ui, ("pp_device", id, i, key), field, trimmed, "", w)) {
                            *field = trimmed(&t);
                        }
                    });
                }
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        // A power that is no number shows as 0 and is kept until the user sets one.
                        let mut power = if d.power.is_finite() { d.power } else { 0.0 };
                        let r = ui.add(egui::DragValue::new(&mut power).speed(0.1).range(0.0..=100000.0).clamp_existing_to_range(false));
                        if r.changed() {
                            d.power = power;
                        }
                        edited.widget(&r, false);
                    });
                });
                for (key, field) in [("voltage", &mut d.voltage), ("part", &mut d.part)] {
                    row.col(|ui| {
                        let w = ui.available_width().max(40.0);
                        if let Some(t) = edited.text(typed_text(ui, ("pp_device", id, i, key), field, trimmed, "", w)) {
                            *field = trimmed(&t);
                        }
                    });
                }
                row.col(|ui| {
                    let w = ui.available_width().max(40.0);
                    egui::ComboBox::from_id_salt(("pp_macro", id, i)).width(w).selected_text(d.macro_name.as_str()).show_ui(ui, |ui| {
                        edited.widget(&ui.selectable_value(&mut d.macro_name, String::new(), "–"), true);
                        for m in &page_macros {
                            edited.widget(&ui.selectable_value(&mut d.macro_name, m.clone(), m), true);
                        }
                    });
                });
                row.col(|ui| {
                    if let Some((t, st)) = tags.get(i) {
                        ui.add(egui::Label::new(RichText::new(st.title()).color(state_color(*st))).truncate()).on_hover_text(t);
                    }
                });
                row.col(|ui| {
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        actions.push(Action::RemoveDevice(id, i));
                    }
                });
                menu.end_at(row_ui, &[row.response().rect]);
            });
            if icons::text_button(ui, Icon::Plus, tr("Device")).clicked() {
                actions.push(Action::AddDevice(id));
            }
        });
        ui.add_space(6.0);
        template_card(id, &mut pre.templates, st, edited, actions, ui);
        // The macros with a pre-planning representation (roadmap 4.2).
        let planned: Vec<&str> = available.iter().filter(|m| m.representation_keys().contains(&macros::PREPLANNING)).map(|m| m.name.as_str()).collect();
        if !planned.is_empty() {
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Macro"));
                    egui::ComboBox::from_id_salt("pp_insert_macro").selected_text(st.macro_name.as_str()).show_ui(ui, |ui| {
                        for n in &planned {
                            ui.selectable_value(&mut st.macro_name, n.to_string(), *n);
                        }
                    });
                    if ui.add_enabled(planned.contains(&st.macro_name.as_str()), egui::Button::new(tr("Insert macro"))).on_hover_text(tr("Adds the planned devices of the macro to the segment; a tag the segment has is left out")).clicked() {
                        actions.push(Action::InsertMacro(id, st.macro_name.clone()));
                    }
                });
            });
        }
    });
}

/// Imports the rows of a CSV / Excel file as one undo step; gives the segments created, devices added and updated.
pub fn import(session: &mut Session, rows: &[Vec<String>]) -> Result<(usize, usize, usize), String> {
    edit(session, "import_preplanning", |prj| pp::import_rows(prj, rows))
}
