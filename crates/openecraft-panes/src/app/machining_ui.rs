//! Machining pane: the sheets and copper bars of an enclosure with the machine that makes each, its operations, its
//! time and its program, what is not made as drawn and why, the machining strategy, the machines with their tools, and
//! the wires for the wire machines that are new, changed or to be taken out.
//! Every change runs a command of the plugin of the panel production, one undo step each.

use super::plugins_ui::run_named;
use crate::jobs::Job;
use crate::session::Session;
use egui::collapsing_header::CollapsingState;
use egui::{DragValue, RichText};
use openecraft_api::params::Args;
use openecraft_api::Plugins;
use openecraft_core::harness;
use openecraft_core::manufacturing::handoff::{self, Program};
use openecraft_core::manufacturing::machines::{self, Dialect, Exception, Machine, MachineKind, Tool, ToolExt, ToolKind};
use openecraft_core::manufacturing::strategy::{self, HolesFrom, NextTool, Surface};
use openecraft_core::manufacturing::{enclosure_index, file_stem, machine_file, nc_files, program_names, template, Method, Strategy};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, Enclosure, Face};
use openecraft_core::production::SheetExt;
use openecraft_harness_formats::wire_record::{self, Removal};
use openecraft_i18n::{lang, tr, tr_fmt, with_lang, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_ui::table::{Column, Table};
use openecraft_ui::ui_kit;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// What the sheets were planned from: the state of the project (`Prj::generation`), the id of the enclosure and the
/// language.
pub type MadeOf = (u64, u64, Lang);

/// The sheets of an enclosure; an error when they could not be planned at all.
type Sheets = Result<Vec<SheetRow>, String>;

#[derive(Default)]
pub struct MachiningUi {
    pub open: bool,
    /// The enclosure shown, by id; none: the one of the panel layout.
    pub enclosure: Option<u64>,
    /// The machine shown, by id.
    pub machine: String,
    /// The machine as it is being edited, not in the project yet.
    pub draft: Option<Draft>,
    /// The file of a machine that differs from the one of the same id in the project: what to do is asked.
    pub file: Option<MachineFile>,
    /// A number of the strategy being typed or dragged, by the argument of its command.
    pub typing: Option<(&'static str, f32)>,
    /// The end of the names of the second programs while it is typed.
    pub suffix: Option<String>,
    /// Opens the section of the machines in the next frame.
    pub show_machines: bool,
    /// The sheets as they were planned last, and what from.
    pub sheets: Option<(MadeOf, Sheets)>,
    /// The sheets being planned beside the window.
    pub job: Option<(MadeOf, Job<Vec<SheetRow>>)>,
    /// The wires as they were counted last, and what of: the state of the project and its analysis.
    pub wires: Option<((u64, u64), Result<WireCounts, String>)>,
    /// The row of [`WIRE_LISTS`] saved.
    pub wire_list: usize,
    /// The page shown and what is selected on it, as the editor has them.
    pub selection: (usize, BTreeSet<u64>),
    /// The items selected in the panel layout, by id.
    pub items: BTreeSet<u64>,
    /// The sheets ticked in the table, by their keys, and the id of their enclosure.
    pub picked: (u64, BTreeSet<String>),
}

/// The lists for wire machines the pane saves (their exporters).
pub const WIRE_LISTS: [&str; 4] = ["harness_processing", "wire_komax", "wire_schleuniger", "wire_rittal"];

/// How the wires stand to what the wire machines got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WireCounts {
    pub new: usize,
    pub changed: usize,
    pub exported: usize,
    pub without_length: usize,
    /// Exported wires to be taken out: deleted or changed.
    pub removals: usize,
}

impl MachiningUi {
    /// Forgets what was chosen and typed: another project came into the window.
    pub fn forget_project(&mut self) {
        *self = MachiningUi { open: self.open, ..Default::default() };
    }
}

/// A machine being edited.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub machine: Machine,
    /// The machine as the project had it when the edit began; none: a new one.
    pub from: Option<Machine>,
}

/// The file of a machine, read but not taken over.
#[derive(Clone, Debug, PartialEq)]
pub struct MachineFile {
    pub text: String,
    pub id: String,
    /// The name of the machine the project has under this id.
    pub there: String,
}

/// What a row of the table makes, which says where its machine is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A face, by its key: the leaves of a door share the machine of theirs.
    Face(&'static str),
    /// A mounting plane: made on the machine of the sheet metal faces.
    Plane,
    /// The copper bars.
    Bars,
}

/// A sheet of the enclosure, or its copper bars, as their machine makes them.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRow {
    pub title: String,
    /// Key of the sheet (`door_left`), `bars` for the copper bars.
    pub key: String,
    pub place: Place,
    /// Id of its machine.
    pub machine: String,
    /// Its program, and behind it the one that cuts the holding tabs; an error when the machine can have none.
    pub programs: Result<Vec<Program>, String>,
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct MachiningOut {
    /// A program to save: its file name and content.
    pub save: Option<(String, String)>,
    /// An export to run and save: the name of the exporter, the name of the file and the arguments.
    pub export: Option<(&'static str, String, Value)>,
    /// A list of new wires to save: the name of the file, its extension and content. Once it is saved, its wires are
    /// recorded as exported ([`record_wires`]).
    pub wires: Option<(String, String, Vec<u8>)>,
    /// The file of a machine is to be chosen and given to [`load_machine`].
    pub load_machine: bool,
    /// What was done, to tell the user.
    pub notes: Vec<String>,
    /// What a command refused.
    pub errors: Vec<String>,
}

/// The commands of the clicks of a frame, run once it is drawn.
type Steps = Vec<(&'static str, Value)>;

const MM: &str = " mm";
const COMMANDS: [&str; 6] = ["machining_strategy", "set_cnc_machine", "import_cnc_machine", "manufacturing_handoff", "mark_wires_exported", "forget_exported_wires"];

/// Why nothing can be changed here: the plugin is switched off or the user may not edit.
fn refusal(plugins: &Plugins) -> Option<String> {
    COMMANDS.iter().find_map(|name| match plugins.command(name) {
        Some(c) => plugins.allowed(c).err(),
        None => Some(tr("The plugin Panel manufacturing is switched off").to_string()),
    })
}

/// The sheets of an enclosure with a hole or a cutout and its copper bars, with the programs of the hand-off.
pub fn sheet_rows(prj: &Project, enc: usize) -> Vec<SheetRow> {
    let e = &prj.layout.enclosures[enc];
    let mf = &prj.layout.manufacturing;
    let sheets = nc_files::drilled_sheets(prj, enc).into_iter().map(|sheet| SheetRow {
        title: sheet.title(e),
        key: sheet.key(e),
        place: if Face::from_key(sheet.face.key()).is_some() { Place::Face(sheet.face.key()) } else { Place::Plane },
        machine: mf.machine_of(sheet.face).to_string(),
        programs: handoff::sheet_programs(prj, enc, sheet),
    });
    let bars = handoff::bar_program(prj, enc).map(|p| p.into_iter().collect::<Vec<_>>());
    let bars = Some(bars).filter(|b| !matches!(b, Ok(list) if list.is_empty())).map(|programs| SheetRow { title: tr("Copper bars").into(), key: "bars".into(), place: Place::Bars, machine: mf.bar_machine.clone(), programs });
    sheets.chain(bars).collect()
}

/// Has the sheets planned beside the window when they are not of `made_of`: a large enclosure takes its time. They
/// are planned once at a time, and not while the mouse is down; what changed meanwhile is planned afterwards. Answers
/// whether the sheets are of the project as it is now.
fn refresh(ctx: &egui::Context, st: &mut MachiningUi, prj: &Project, enc: usize, made_of: MadeOf) -> bool {
    if let Some((of, done)) = st.job.as_ref().and_then(|(of, job)| Some((*of, job.take()?))) {
        st.job = None;
        st.sheets = Some((of, done));
    }
    if st.sheets.as_ref().is_some_and(|(of, _)| *of == made_of) {
        return true;
    }
    if st.job.is_none() && !ctx.input(|i| i.pointer.any_down()) {
        let prj = prj.clone();
        let work = move || with_lang(made_of.2, || sheet_rows(&prj, enc));
        st.job = Some((made_of, Job::start(tr("Machining").to_string(), ctx, work)));
    }
    false
}

/// The arguments of `set_cnc_machine` that store `m`: those that differ from `from`, so that what was changed elsewhere
/// since the edit began stays; all of them without it.
pub fn machine_args(m: &Machine, from: Option<&Machine>) -> Value {
    let all = |m: &Machine| {
        json!({
            "name": m.name, "kind": m.kind.key(), "dialect": m.dialect.key(), "template": m.template, "program_name": m.program_name,
            "tools": machines::tools_text(&m.tools), "exceptions": machines::exceptions_text(&m.exceptions),
            "area_x": m.area.0, "area_y": m.area.1, "max_thickness": m.max_thickness, "rapid": m.rapid, "feed": m.feed,
            "hit_time": m.hit_time, "tool_change": m.tool_change, "time_factor": m.time_factor,
        })
    };
    let (mut args, before) = (all(m), from.map(all).unwrap_or_default());
    if let Some(args) = args.as_object_mut() {
        args.retain(|key, v| before.get(key.as_str()) != Some(&*v));
        args.insert("id".into(), m.id.clone().into());
    }
    args
}

/// Takes the machine of a file into the project. One that differs from the machine of the same id is asked about
/// first. Gives what to tell the user.
pub fn load_machine(session: &mut Session, plugins: &Plugins, st: &mut MachiningUi, text: &str) -> Result<Option<String>, String> {
    let machine = machine_file::read(text)?.machine;
    st.file = None;
    match machines::find(&session.prj, &machine.id) {
        Some(there) if there == machine => {
            st.machine = machine.id;
            st.show_machines = true;
            Ok(Some(tr_fmt!("{} is in the project already as the file has it", machine.name)))
        }
        Some(there) => {
            st.file = Some(MachineFile { text: text.into(), id: machine.id, there: there.name });
            Ok(None)
        }
        None => {
            let v = run_named(session, plugins, "import_cnc_machine", json!({ "text": text }))?;
            Ok(Some(imported(st, &v)))
        }
    }
}

/// Shows the machine `import_cnc_machine` took over; what to tell the user.
fn imported(st: &mut MachiningUi, v: &Value) -> String {
    st.file = None;
    st.machine = v["id"].as_str().unwrap_or_default().into();
    st.show_machines = true;
    let unknown: Vec<&str> = v["unknown"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if unknown.is_empty() {
        return tr_fmt!("Machine {} is in the project now", v["name"].as_str().unwrap_or_default());
    }
    tr_fmt!("The file has settings this version does not know, they are left out: {}", unknown.join(", "))
}

/// An id no machine has yet, made from `id`.
fn free_id(all: &[Machine], id: &str) -> String {
    (2..).map(|n| format!("{id}_{n}")).find(|new| all.iter().all(|m| m.id != *new)).unwrap_or_default()
}

/// Records the new wires just saved as given to the machine, as one step. Gives what to tell the user.
pub fn record_wires(session: &mut Session, plugins: &Plugins) -> Result<String, String> {
    let v = run_named(session, plugins, "mark_wires_exported", json!({ "source": "all", "date": openecraft_ui::io::today() }))?;
    Ok(tr_fmt!("{} wires recorded as exported", v["marked"].as_u64().unwrap_or(0)))
}

/// The list `name` of the wires that are new or changed, as [`MachiningOut::wires`].
fn new_wires(session: &Session, plugins: &Plugins, name: &str) -> Result<(String, String, Vec<u8>), String> {
    let e = plugins.exporter(name).ok_or_else(|| tr_fmt!("Unknown export: {}", name))?;
    let args = json!({ "source": "all", "scope": "new" });
    let file = (e.run)(&session.prj, &session.analysis, &Args(&args.as_object().cloned().unwrap_or_default()))?;
    Ok((format!("{name}.{}", e.extension), e.extension.clone(), file.content.into_bytes()))
}

/// The connections (their places in the analysis) whose drawn wires are selected on the page shown, as they are assigned to a
/// harness; of parallel ones only those whose own way is selected, where the page shows one.
fn selected_wires(session: &Session, (page, ids): &(usize, BTreeSet<u64>)) -> Vec<usize> {
    if ids.is_empty() || *page >= session.prj.pages.len() {
        return Vec::new();
    }
    let an = &session.analysis;
    let mut found = harness::connections_at(&session.prj, an, *page, ids);
    found.retain(|&i| {
        let c = &an.connections[i];
        // Not the jumpers of a terminal strip and the cores of a cable, which no list holds.
        c.joint.is_empty() && (c.cable.is_empty() || !c.harness.is_empty()) && (!c.route_traced || c.wires.iter().any(|(p, id)| p == page && ids.contains(id)))
    });
    found
}

/// The wires for the wire machines: what is new or changed, and what is to be taken out.
fn wires_card(ui: &mut egui::Ui, session: &Session, plugins: &Plugins, may: bool, st: &mut MachiningUi, out: &mut MachiningOut, steps: &mut Steps) {
    ui_kit::card_header(ui, tr("Wires for wire machines"));
    // Not before every wire is routed: one without its length yet would be missing in the list.
    let current = session.analysis_current() && !session.analysis.routes_pending;
    let made_of = (session.prj.generation(), session.analysis.id);
    if current && st.wires.as_ref().is_none_or(|(of, _)| *of != made_of) {
        let counts = wire_record::status(&session.prj, &session.analysis).map(|s| WireCounts {
            new: s.new,
            changed: s.changed,
            exported: s.exported,
            without_length: s.without_length,
            removals: s.removals.iter().filter(|r| r.1 != Removal::NotRouted).count(),
        });
        st.wires = Some((made_of, counts));
    }
    if !current {
        ui.weak(tr("Calculating …"));
    }
    let n = match &st.wires {
        Some((_, Ok(n))) => *n,
        Some((_, Err(e))) => {
            ui.colored_label(crate::style::error(), e.as_str());
            return;
        }
        None => return,
    };
    ui.label(tr_fmt!("{} new, {} changed, {} exported and unchanged", n.new, n.changed, n.exported));
    if n.without_length > 0 {
        ui.weak(tr_fmt!("{} wires have no length yet: they are not in the list of new wires", n.without_length));
    }
    ui.add_enabled_ui(current && may, |ui| {
        ui.horizontal_wrapped(|ui| {
            let title = |name: &str| plugins.exporter(name).map_or_else(|| name.to_string(), |e| openecraft_api::params::text(&e.title).to_string());
            egui::ComboBox::from_id_salt("machining_wire_list").selected_text(title(WIRE_LISTS[st.wire_list])).show_ui(ui, |ui| {
                for (i, name) in WIRE_LISTS.iter().enumerate() {
                    ui.selectable_value(&mut st.wire_list, i, title(name));
                }
            });
            let save = ui.add_enabled(n.new + n.changed > 0, egui::Button::new(tr("Save new wires…")));
            if save.on_hover_text(tr("Only the wires that are new or changed since the last list, of all harnesses and enclosures; once saved they are recorded as exported")).clicked() {
                match new_wires(session, plugins, WIRE_LISTS[st.wire_list]) {
                    Ok(list) => out.wires = Some(list),
                    Err(e) => out.errors.push(e),
                }
            }
            let selected = if current { selected_wires(session, &st.selection) } else { Vec::new() };
            let save = ui.add_enabled(!selected.is_empty(), egui::Button::new(tr("Save selected wires…")));
            let hint = tr("The list of the wires selected on the page shown, exported or not; they are not recorded as exported");
            if save.on_hover_text(hint).on_disabled_hover_text(hint).clicked() {
                let name = WIRE_LISTS[st.wire_list];
                let extension = plugins.exporter(name).map_or("csv", |e| e.extension.as_str());
                let wires = wire_record::names(&session.prj, &session.analysis, &selected);
                out.export = Some((name, format!("{name}.{extension}"), json!({ "source": "all", "wires": wires })));
            }
        });
        if n.removals > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::style::warning(), tr_fmt!("{} exported wires were deleted or changed", n.removals));
                if ui.button(tr("Save removal list…")).clicked() {
                    out.export = Some(("wire_removals", "wire_removals.csv".into(), json!({})));
                }
                if ui.button(tr("Taken out")).on_hover_text(tr("The workshop has taken these wires out: they leave the removal list")).clicked() {
                    steps.push(("forget_exported_wires", json!({})));
                }
            });
        }
    });
}

/// The name of a machine, its id where it has none.
fn name_of<'a>(all: &'a [Machine], id: &'a str) -> &'a str {
    all.iter().find(|m| m.id == id).map_or(id, |m| if m.name.trim().is_empty() { m.id.as_str() } else { m.name.as_str() })
}

fn value(ui: &mut egui::Ui, v: &mut f32, unit: &str) -> egui::Response {
    ui.add(DragValue::new(v).speed(0.1).range(0.0..=100_000.0).clamp_existing_to_range(false).max_decimals(2).suffix(unit))
}

fn mm(ui: &mut egui::Ui, v: &mut f32) -> egui::Response {
    value(ui, v, MM)
}

/// The rows in the order of a table whose cells show `cells`; fits its columns when that was asked for.
fn arrange<const N: usize>(ui: &egui::Ui, table: &mut Table<'_>, cells: &[[String; N]]) -> Vec<usize> {
    let column = |col: usize| cells.iter().filter_map(move |c| c.get(col)).map(String::as_str);
    if table.fit_all_requested() {
        table.fit_all_content(ui, column);
    } else if let Some(col) = table.auto_size_column() {
        table.fit_content(ui, col, column(col));
    }
    let mut order: Vec<usize> = (0..cells.len()).collect();
    if let Some(sort) = table.sort() {
        let cell = |i: usize| cells[i].get(sort.column).map_or("", String::as_str);
        order.sort_by(|&a, &b| sort.compare(cell(a), cell(b)));
    }
    table.hold_order(ui, &mut order);
    order
}

/// Draws the pane; `current` is the enclosure of the panel layout.
pub fn machining_pane(session: &mut Session, plugins: &Plugins, st: &mut MachiningUi, current: usize, ui: &mut egui::Ui) -> MachiningOut {
    let mut out = MachiningOut::default();
    let mut steps = Steps::new();
    let prj: &Project = &session.prj;
    let cabinets: Vec<usize> = (0..prj.layout.enclosures.len()).filter(|&i| !prj.layout.enclosures[i].is_room()).collect();
    let chosen = cabinets.iter().copied().find(|&i| Some(prj.layout.enclosures[i].id) == st.enclosure);
    let Some(enc) = chosen.or_else(|| cabinets.iter().copied().find(|&i| i == current)).or(cabinets.first().copied()) else {
        ui.weak(tr("No enclosure in the panel layout yet."));
        return out;
    };
    let id = prj.layout.enclosures[enc].id;
    let now = refresh(ui.ctx(), st, prj, enc, (session.prj.generation(), id, lang()));
    let sheets = st.sheets.take();
    let shown = sheets.as_ref().filter(|(of, _)| of.1 == id).map(|(_, sheets)| sheets);
    let all = machines::all(prj);
    let refused = refusal(plugins);
    let may = refused.is_none();
    if st.picked.0 != id {
        st.picked = (id, BTreeSet::new());
    }
    let rows = shown.and_then(|sheets| sheets.as_ref().ok()).into_iter().flatten();
    let faces: Vec<&str> = rows.map(|r| r.key.as_str()).filter(|key| st.picked.1.contains(*key)).collect();
    toolbar(ui, prj, plugins, (&cabinets, enc, &faces.join(",")), may, st, &mut out, &mut steps);
    if let Some(why) = refused {
        ui.weak(why);
    }
    egui::ScrollArea::vertical().id_salt("machining_pane").auto_shrink([false, false]).show(ui, |ui| {
        if st.file.is_some() {
            ui_kit::card(ui, |ui| file_question(ui, &all, st, may, &mut steps));
            ui.add_space(6.0);
        }
        ui_kit::card(ui, |ui| {
            ui_kit::card_header(ui, tr("Machined faces"));
            if !now {
                ui.weak(tr("Calculating …"));
            }
            match shown {
                Some(Ok(rows)) => {
                    sheets_table(ui, prj, (rows, &mut st.picked.1), &all, (now, may), &mut out, &mut steps);
                    remarks(ui, prj, &prj.layout.enclosures[enc], rows);
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::style::error(), e.as_str());
                }
                None => {}
            }
        });
        ui.add_space(6.0);
        ui_kit::card(ui, |ui| {
            let s = &prj.layout.manufacturing.strategy;
            ui_kit::fold_group(ui, "machining_strategy", tr("Machining strategy"), strategy_summary(s), *s != Strategy::default(), false, |ui| {
                ui.add_enabled_ui(may, |ui| strategy_section(ui, prj, &all, st, &mut steps));
            });
        });
        ui.add_space(6.0);
        ui_kit::card(ui, |ui| machines_card(ui, prj, &all, may, st, &mut out, &mut steps));
        ui.add_space(6.0);
        ui_kit::card(ui, |ui| wires_card(ui, session, plugins, may, st, &mut out, &mut steps));
    });
    // Nothing planned meanwhile is lost: a job is taken only at the start of a frame.
    st.sheets = sheets;
    for (command, args) in steps {
        match run_named(session, plugins, command, args) {
            Ok(v) => done(st, command, &v, &mut out),
            Err(e) => out.errors.push(e),
        }
    }
    out
}

/// What a command that ran changes in the pane.
fn done(st: &mut MachiningUi, command: &str, v: &Value, out: &mut MachiningOut) {
    match command {
        "manufacturing_handoff" => out.notes.push(tr_fmt!("Handed off as job {}", v["job"].as_str().unwrap_or_default())),
        "import_cnc_machine" => out.notes.push(imported(st, v)),
        "set_cnc_machine" => {
            // Stored: shown as the project has it.
            if let Some(d) = st.draft.take() {
                st.machine = d.machine.id;
            }
        }
        _ => {}
    }
}

/// The enclosure, and what is done with its programs. `cabinets`: the enclosures to choose from and the one shown; `faces`:
/// the sheets ticked in the table, separated by commas.
#[allow(clippy::too_many_arguments)]
fn toolbar(ui: &mut egui::Ui, prj: &Project, plugins: &Plugins, (cabinets, enc, faces): (&[usize], usize, &str), may: bool, st: &mut MachiningUi, out: &mut MachiningOut, steps: &mut Steps) {
    let name = &prj.layout.enclosures[enc].name;
    // The commands take an enclosure by its name.
    let named = enclosure_index(prj, name) == Some(enc);
    ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Enclosure"));
            egui::ComboBox::from_id_salt("machining_enclosure").selected_text(name.as_str()).show_ui(ui, |ui| {
                for &i in cabinets {
                    let e = &prj.layout.enclosures[i];
                    if ui.selectable_label(i == enc, e.name.as_str()).clicked() {
                        st.enclosure = Some(e.id);
                    }
                }
            });
            let save = ui.add_enabled_ui(named && plugins.exporter("cnc_programs").is_some(), |ui| icons::text_button(ui, Icon::Download, tr("Save programs…"))).inner;
            if save.clicked() {
                out.export = Some(("cnc_programs", format!("{}_programs.zip", file_stem(name)), json!({ "enclosure": name })));
            }
            if !faces.is_empty() && ui.add_enabled(named && plugins.exporter("cnc_programs").is_some(), egui::Button::new(tr("Save ticked faces…"))).clicked() {
                out.export = Some(("cnc_programs", format!("{}_faces.zip", file_stem(name)), json!({ "enclosure": name, "faces": faces })));
            }
            let save = ui.add_enabled(!st.items.is_empty() && plugins.exporter("cnc_programs").is_some(), egui::Button::new(tr("Save selected items…")));
            let hint = tr("Programs with only the holes and cutouts of the items selected in the panel layout, in one ZIP file");
            if save.on_hover_text(hint).on_disabled_hover_text(hint).clicked() {
                let items: Vec<String> = st.items.iter().map(u64::to_string).collect();
                out.export = Some(("cnc_programs", "selected_items.zip".into(), json!({ "items": items.join(",") })));
            }
            let hand_off = ui.add_enabled(named && may, egui::Button::new(tr("Hand off as a job")));
            if hand_off.on_hover_text(tr("Records the programs as they are now as a job of the production; the check names programs that change afterwards")).clicked() {
                steps.push(("manufacturing_handoff", json!({ "enclosure": name, "date": openecraft_ui::io::today() })));
            }
        });
        if !named {
            ui.colored_label(crate::style::warning(), tr("Another enclosure or room has the same name: rename one of them to save the programs or hand them off"));
        }
    });
}

/// A machine chosen from those `offered`, when another than `now` is clicked. `reset`: the text of a first entry that
/// stands for no choice of its own (an empty id), and whether that is so now.
fn machine_choice(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, all: &[Machine], now: &str, offered: impl Fn(&Machine) -> bool, reset: Option<(&str, bool)>) -> Option<String> {
    let mut picked = None;
    let width = ui.available_width().clamp(120.0, 260.0);
    egui::ComboBox::from_id_salt(salt).selected_text(name_of(all, now)).width(width).truncate().show_ui(ui, |ui| {
        if let Some((text, unset)) = reset {
            if ui.selectable_label(unset, text).clicked() && !unset {
                picked = Some(String::new());
            }
        }
        let unset = reset.is_some_and(|(_, unset)| unset);
        for m in all.iter().filter(|m| offered(m)) {
            let on = m.id == now && !unset;
            if ui.selectable_label(on, name_of(all, &m.id)).clicked() && !on {
                picked = Some(m.id.clone());
            }
        }
    });
    picked
}

/// The sheets with their machines and programs. `picked`: the keys of those ticked; `now`: they are of the project as it is now; `may`: it can be changed.
fn sheets_table(ui: &mut egui::Ui, prj: &Project, (rows, picked): (&[SheetRow], &mut BTreeSet<String>), all: &[Machine], (now, may): (bool, bool), out: &mut MachiningOut, steps: &mut Steps) {
    if rows.is_empty() {
        ui.weak(tr("Nothing to machine: no item of the enclosure needs a hole or a cutout."));
        return;
    }
    // A sheet without a program keeps its row, with the machine to change.
    let lines: Vec<(&SheetRow, Option<&Program>)> = rows
        .iter()
        .flat_map(|r| {
            let programs = r.programs.as_deref().unwrap_or_default();
            let none = programs.is_empty().then_some((r, None));
            programs.iter().map(move |p| (r, Some(p))).chain(none)
        })
        .collect();
    let cells: Vec<[String; 6]> = lines
        .iter()
        .map(|(r, p)| {
            let title = if p.is_some_and(|p| p.rework) { tr_fmt!("{}: holding tabs", r.title) } else { r.title.clone() };
            let made = p.map(|p| [p.operations.to_string(), strategy::duration(p.time), p.problems.len().to_string(), p.name.clone()]);
            let [operations, time, problems, name] = made.unwrap_or_else(|| ["–", "–", "1", "–"].map(String::from));
            [title, name_of(all, &r.machine).to_string(), operations, time, problems, name]
        })
        .collect();
    let cols = [
        Column::new("face", tr("Face")).min(90.0),
        Column::new("machine", tr("Machine")).min(150.0),
        Column::new("operations", tr("Operations")),
        Column::new("time", tr("Time")),
        Column::new("problems", tr("Problems")),
        Column::new("program", tr("Program")).min(120.0),
        Column::new("picked", "").fixed(28.0),
        Column::new("actions", "").fixed(32.0),
    ];
    let mut table = Table::new(ui, "machining_sheets", &cols).max_height(320.0).scrolled();
    let order = arrange(ui, &mut table, &cells);
    let own = &prj.layout.manufacturing.face_machines;
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let ((r, program), text) = (lines[i], &cells[i]);
        let menu = row_menu::begin(row_ui, ("machined face", &text[0], &text[5]));
        row.col(|ui| {
            ui.label(&text[0]);
        });
        row.col(|ui| {
            if program.is_some_and(|p| p.rework) {
                ui.label(&text[1]);
                return;
            }
            ui.add_enabled_ui(may, |ui| match r.place {
                Place::Face(face) => {
                    let reset = Some((tr("As all sheet metal faces"), !own.contains_key(face)));
                    if let Some(id) = machine_choice(ui, ("machining_face", i), all, &r.machine, |m| m.kind != MachineKind::Busbar, reset) {
                        steps.push(("machining_strategy", json!({ "face": face, "machine": id })));
                    }
                }
                Place::Plane => {
                    ui.label(&text[1]).on_hover_text(tr("A mounting plane is made on the machine of the sheet metal faces"));
                }
                Place::Bars => {
                    if let Some(id) = machine_choice(ui, ("machining_bars", i), all, &r.machine, |m| m.kind == MachineKind::Busbar, None) {
                        steps.push(("machining_strategy", json!({ "bar_machine": id })));
                    }
                }
            });
        });
        for text in &text[2..4] {
            row.col(|ui| {
                ui.label(text);
            });
        }
        row.col(|ui| {
            if program.is_some_and(|p| p.problems.is_empty()) {
                ui.label(&text[4]);
            } else {
                ui.colored_label(crate::style::warning(), &text[4]);
            }
        });
        row.col(|ui| {
            ui.label(&text[5]);
        });
        row.col(|ui| {
            // Once a sheet; the copper bars are none.
            if r.place == Place::Bars || program.is_some_and(|p| p.rework) {
                return;
            }
            let mut on = picked.contains(&r.key);
            if ui.checkbox(&mut on, "").on_hover_text(tr("Save ticked faces…")).changed() && !picked.remove(&r.key) {
                picked.insert(r.key.clone());
            }
        });
        row.col(|ui| {
            // Not one that is being planned anew.
            let Some(p) = program.filter(|_| now) else { return };
            if icons::button(ui, Icon::Download, tr("Save this program")).clicked() {
                out.save = Some((p.name.clone(), p.content.clone()));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
}

/// What is not made as drawn, with the reason, and what stays for the hand.
fn remarks(ui: &mut egui::Ui, prj: &Project, e: &Enclosure, rows: &[SheetRow]) {
    let mut any = false;
    let mut line = |ui: &mut egui::Ui, text: String| {
        any = true;
        ui.add(egui::Label::new(RichText::new(text).color(crate::style::warning())).wrap());
    };
    for r in rows {
        match &r.programs {
            Err(e) => line(ui, tr_fmt!("{}: no program: {}", r.title, e)),
            Ok(programs) => {
                let cut = programs.iter().any(|p| p.rework);
                for p in programs {
                    p.problems.iter().for_each(|text| line(ui, format!("{}: {text}", r.title)));
                    if !p.other_size.is_empty() {
                        line(ui, tr_fmt!("{}: made with a tool of another size: {}", r.title, p.other_size.join(", ")));
                    }
                    if !p.assumed.is_empty() {
                        line(ui, tr_fmt!("{}: no drilling data, holes or cutouts are assumed: {}", r.title, p.assumed.join(", ")));
                    }
                    if p.rework {
                        line(ui, format!("{}: {}", p.name, tr(strategy::REWORK_WARNING)));
                    } else if p.tabs > 0 && !cut {
                        line(ui, tr_fmt!("{}: {} holding tabs are left in the cutouts, to be removed by hand", r.title, p.tabs));
                    }
                }
            }
        }
    }
    // A sheet with nothing else to machine has no row.
    let off: Vec<String> = e.items.iter().filter(|it| it.not_machined == Some(true)).map(|it| panel::item_name(e, it.id)).collect();
    if !off.is_empty() {
        line(ui, tr_fmt!("Machining switched off: {}", off.join(", ")));
    }
    let by_hand: Vec<&str> = prj.layout.manufacturing.strategy.by_hand.iter().map(|s| s.title()).collect();
    if !by_hand.is_empty() {
        line(ui, tr_fmt!("Made by hand, as the machining strategy says: {}", by_hand.join(", ")));
    }
    if !any && !rows.is_empty() {
        ui.weak(tr("Every hole and cutout is made as drawn."));
    }
}

/// What the strategy says, for its closed section.
fn strategy_summary(s: &Strategy) -> &'static str {
    match (s.tab_width > 0.0, s.rework) {
        (false, _) => "",
        (true, false) => tr("Holding tabs"),
        (true, true) => tr("A second program that cuts the holding tabs"),
    }
}

/// A number of the strategy, stored as one step when it is let go or left, not one per pixel or digit.
fn number(ui: &mut egui::Ui, typing: &mut Option<(&'static str, f32)>, steps: &mut Steps, (key, unit): (&'static str, &str), stored: f32, hint: &str) {
    let mut v = typing.filter(|(k, _)| *k == key).map_or(stored, |(_, v)| v);
    let r = value(ui, &mut v, unit).on_hover_text(hint);
    if r.changed() {
        *typing = Some((key, v));
    }
    if r.drag_stopped() || (!r.dragged() && !r.has_focus()) {
        if let Some((_, v)) = typing.take_if(|(k, _)| *k == key).filter(|(_, v)| *v != stored) {
            steps.push(("machining_strategy", json!({ key: v })));
        }
    }
}

fn strategy_section(ui: &mut egui::Ui, prj: &Project, all: &[Machine], st: &mut MachiningUi, steps: &mut Steps) {
    let mf = &prj.layout.manufacturing;
    let s = &mf.strategy;
    egui::Grid::new("machining_strategy_machines").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Machine of the sheet metal faces"));
        if let Some(id) = machine_choice(ui, "machining_sheet_machine", all, &mf.sheet_machine, |m| m.kind != MachineKind::Busbar, None) {
            steps.push(("machining_strategy", json!({ "sheet_machine": id })));
        }
        ui.end_row();
        ui.label(tr("Machine of the copper bars"));
        if let Some(id) = machine_choice(ui, "machining_bar_machine", all, &mf.bar_machine, |m| m.kind == MachineKind::Busbar, None) {
            steps.push(("machining_strategy", json!({ "bar_machine": id })));
        }
        ui.end_row();
        ui.label(tr("Cutouts"));
        let title = |m: Method| if m == Method::Auto { tr("Punch of the size, else contour") } else { tr("Always the contour") };
        egui::ComboBox::from_id_salt("machining_cutouts").selected_text(title(s.cutouts)).show_ui(ui, |ui| {
            for m in [Method::Auto, Method::Contour] {
                if ui.selectable_label(m == s.cutouts, title(m)).clicked() && m != s.cutouts {
                    steps.push(("machining_strategy", json!({ "cutouts": m.key() })));
                }
            }
        });
        ui.end_row();
        ui.label(tr("Holes without a tool of their size")).on_hover_text(tr("Only plain holes: a thread keeps its tap drill, a cutout its size"));
        let title = |n: NextTool| match n {
            NextTool::None => tr("Mill, nibble or by hand"),
            NextTool::Smaller => tr("Next smaller tool"),
            NextTool::Bigger => tr("Next bigger tool"),
        };
        egui::ComboBox::from_id_salt("machining_next_tool").selected_text(title(s.next_tool)).show_ui(ui, |ui| {
            for n in [NextTool::None, NextTool::Smaller, NextTool::Bigger] {
                if ui.selectable_label(n == s.next_tool, title(n)).clicked() && n != s.next_tool {
                    steps.push(("machining_strategy", json!({ "next_tool": n.key() })));
                }
            }
        });
        ui.end_row();
        for (key, unit, label, v, on) in [
            ("next_limit", MM, tr("Largest difference of the next tool from the hole, mm"), s.next_limit, s.next_tool != NextTool::None),
            ("drill_max", MM, tr("Larger round holes are milled, mm"), s.drill_max, true),
            ("tolerance", MM, tr("Largest difference between hole and tool, mm"), s.tolerance, true),
            ("nibble_overlap", "", tr("Overlap of nibbling hits (0 … 0.9)"), s.nibble_overlap, true),
        ] {
            ui.label(label);
            ui.add_enabled_ui(on, |ui| number(ui, &mut st.typing, steps, (key, unit), v, label));
            ui.end_row();
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (key, label, mut on) in [("tap", tr("Cut threads on the machine"), s.tap), ("optimize", tr("Shortest path between the hits of a tool"), s.optimize)] {
            if ui.checkbox(&mut on, label).changed() {
                steps.push(("machining_strategy", json!({ key: on })));
            }
        }
    });
    ui_kit::hairline(ui);
    tabs_section(ui, s, st, steps);
    ui_kit::hairline(ui);
    surfaces_section(ui, s, steps);
    if *s != Strategy::default() && ui.button(tr("Default strategy")).clicked() {
        steps.push(("machining_strategy", json!({ "reset": true })));
    }
}

/// Which surfaces the machine makes, and from where the holes of the rails and cable ducts are counted.
fn surfaces_section(ui: &mut egui::Ui, s: &Strategy, steps: &mut Steps) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Made by machine"));
        for surface in Surface::ALL {
            let was = !s.by_hand.contains(&surface);
            let mut on = was;
            let hint = tr("Off: the holes and cutouts of these surfaces are left out of the drilling pattern and the programs, unless an item says otherwise");
            if ui.checkbox(&mut on, surface.title()).on_hover_text(hint).changed() {
                let by_hand: Vec<&str> = Surface::ALL.into_iter().filter(|x| if *x == surface { was } else { s.by_hand.contains(x) }).map(Surface::key).collect();
                steps.push(("machining_strategy", json!({ "by_hand": by_hand.join(",") })));
            }
        }
    });
    for (key, label, vertical, now) in [
        ("horizontal_from", tr("Holes of horizontal rails and ducts counted from"), false, s.holes_from_x),
        ("vertical_from", tr("Holes of vertical rails and ducts counted from"), true, s.holes_from_y),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            egui::ComboBox::from_id_salt(("machining_holes", key)).selected_text(now.title(vertical)).show_ui(ui, |ui| {
                for from in HolesFrom::ALL {
                    if ui.selectable_label(from == now, from.title(vertical)).clicked() && from != now {
                        steps.push(("machining_strategy", json!({ key: from.key(vertical) })));
                    }
                }
            });
        });
    }
}

/// The holding tabs and the program that cuts them.
fn tabs_section(ui: &mut egui::Ui, s: &Strategy, st: &mut MachiningUi, steps: &mut Steps) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Holding tabs"));
        number(ui, &mut st.typing, steps, ("tab_width", MM), s.tab_width, tr("Width of the holding tabs that keep the piece of a milled cutout in the sheet, mm; 0: none"));
        ui.label(tr("One, two and three per edge from"));
        ui.add_enabled_ui(s.tab_width > 0.0, |ui| {
            for (key, v, hint) in [
                ("one_tab_from", s.tabs_from[0], tr("Length from which an edge of a cutout gets one holding tab, mm")),
                ("two_tabs_from", s.tabs_from[1], tr("Length from which an edge of a cutout gets two holding tabs, mm")),
                ("three_tabs_from", s.tabs_from[2], tr("Length from which an edge of a cutout gets three holding tabs, mm")),
            ] {
                number(ui, &mut st.typing, steps, (key, MM), v, hint);
            }
        });
    });
    ui.add_enabled_ui(s.tab_width > 0.0, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut rework = s.rework;
            if ui.checkbox(&mut rework, tr("A second program that cuts the holding tabs")).on_hover_text(tr("A second program for each one that leaves holding tabs: it cuts only these tabs, once the pieces are broken out")).changed() {
                steps.push(("machining_strategy", json!({ "rework": rework })));
            }
            ui.label(tr("Its name ends with"));
            let mut text = st.suffix.clone().unwrap_or_else(|| s.rework_suffix.clone());
            let r = ui.add_enabled(s.rework, egui::TextEdit::singleline(&mut text).desired_width(80.0));
            if r.changed() {
                st.suffix = Some(text);
            }
            if !r.has_focus() {
                if let Some(text) = st.suffix.take().filter(|t| t.trim() != s.rework_suffix) {
                    steps.push(("machining_strategy", json!({ "rework_suffix": text })));
                }
            }
        });
    });
}

/// What to do with the machine of a file whose id another machine of the project has.
fn file_question(ui: &mut egui::Ui, all: &[Machine], st: &mut MachiningUi, may: bool, steps: &mut Steps) {
    let Some(file) = &st.file else { return };
    ui.add(egui::Label::new(tr_fmt!("The project has another machine {}. Replace it with the one of the file, or add that one beside it?", file.there)).wrap());
    let mut keep = true;
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(may, egui::Button::new(tr("Replace the machine"))).clicked() {
            steps.push(("import_cnc_machine", json!({ "text": file.text, "replace": true })));
        }
        if ui.add_enabled(may, egui::Button::new(tr("Add as a new machine"))).clicked() {
            steps.push(("import_cnc_machine", json!({ "text": file.text, "id": free_id(all, &file.id) })));
        }
        keep = !ui.button(tr("Cancel")).clicked();
    });
    if !keep {
        st.file = None;
    }
}

/// The machines with their tools, closed until they are asked for; with changes not stored yet it says so.
fn machines_card(ui: &mut egui::Ui, prj: &Project, all: &[Machine], may: bool, st: &mut MachiningUi, out: &mut MachiningOut, steps: &mut Steps) {
    const ID: &str = "machining_machines";
    if std::mem::take(&mut st.show_machines) {
        let id = ui.make_persistent_id(ID);
        let mut fold = CollapsingState::load_with_default_open(ui.ctx(), id, false);
        fold.set_open(true);
        fold.store(ui.ctx());
    }
    if !all.iter().any(|m| m.id == st.machine) {
        st.machine = prj.layout.manufacturing.sheet_machine.clone();
    }
    let summary = match &st.draft {
        Some(d) => tr_fmt!("{}: changes not applied yet", d.machine.name),
        None => name_of(all, &st.machine).to_string(),
    };
    ui_kit::fold_group(ui, ID, tr("Machines and tools"), &summary, st.draft.is_some(), false, |ui| {
        match st.draft.clone() {
            Some(draft) => draft_row(ui, all, draft, may, st, steps),
            None => machine_row(ui, prj, all, may, st, out, steps),
        }
        let stored = all.iter().find(|m| m.id == st.machine);
        let Some(mut m) = st.draft.as_ref().map(|d| d.machine.clone()).or_else(|| stored.cloned()) else { return };
        ui.add_enabled_ui(may, |ui| machine_form(ui, &mut m));
        match &mut st.draft {
            Some(d) => d.machine = m,
            None if stored.is_some_and(|s| *s != m) => st.draft = Some(Draft { machine: m, from: stored.cloned() }),
            None => {}
        }
    });
}

/// Choosing, copying, removing, saving and loading a machine.
fn machine_row(ui: &mut egui::Ui, prj: &Project, all: &[Machine], may: bool, st: &mut MachiningUi, out: &mut MachiningOut, steps: &mut Steps) {
    ui.horizontal_wrapped(|ui| {
        if let Some(id) = machine_choice(ui, "machining_edit", all, &st.machine, |_| true, None) {
            st.machine = id;
        }
        let Some(m) = all.iter().find(|m| m.id == st.machine) else { return };
        if icons::text_button(ui, Icon::Download, tr("Save machine…")).on_hover_text(tr("The machine with its tools, exceptions and program format as a file for other projects")).clicked() {
            out.export = Some(("cnc_machine", format!("{}.json", m.id), json!({ "machine": m.id })));
        }
        // The rest changes the project. Not in a part of its own: that would not wrap with the row.
        if !may {
            ui.disable();
        }
        if icons::text_button(ui, Icon::Upload, tr("Load machine…")).clicked() {
            out.load_machine = true;
        }
        if icons::text_button(ui, Icon::Plus, tr("Copy as a new machine")).clicked() {
            let machine = Machine { id: free_id(all, &m.id), name: tr_fmt!("{} (copy)", m.name), ..m.clone() };
            st.draft = Some(Draft { machine, from: None });
        }
        let own = prj.layout.manufacturing.machines.iter().any(|x| x.id == m.id);
        if own && icons::text_button(ui, Icon::Delete, tr("Remove from the project")).on_hover_text(tr("A built-in machine is as it was again")).clicked() {
            steps.push(("set_cnc_machine", json!({ "id": m.id, "remove": true })));
        }
    });
}

/// Storing or dropping the changes of a machine.
fn draft_row(ui: &mut egui::Ui, all: &[Machine], draft: Draft, may: bool, st: &mut MachiningUi, steps: &mut Steps) {
    let Draft { machine, from } = draft;
    let problem = machine_file::check(&machine).err();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&machine.name).strong());
        if ui.add_enabled(may && problem.is_none(), egui::Button::new(tr("Apply"))).clicked() {
            // One removed meanwhile is made again as it is shown.
            let there = from.as_ref().filter(|_| all.iter().any(|m| m.id == machine.id));
            steps.push(("set_cnc_machine", machine_args(&machine, there)));
        }
        if ui.button(tr("Discard changes")).clicked() {
            st.draft = None;
        }
    });
    if let Some(text) = problem {
        ui.add(egui::Label::new(RichText::new(text).color(crate::style::warning())).wrap());
    }
}

/// The settings of a machine.
fn machine_form(ui: &mut egui::Ui, m: &mut Machine) {
    let before = m.dialect;
    egui::Grid::new("machining_data").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(220.0));
        ui.end_row();
        ui.label(tr("Kind"));
        egui::ComboBox::from_id_salt("machining_kind").selected_text(m.kind.title()).show_ui(ui, |ui| {
            for k in MachineKind::ALL {
                ui.selectable_value(&mut m.kind, k, k.title());
            }
        });
        ui.end_row();
        ui.label(tr("Program format"));
        egui::ComboBox::from_id_salt("machining_dialect").selected_text(dialect_title(m.dialect)).show_ui(ui, |ui| {
            for d in Dialect::ALL {
                ui.selectable_value(&mut m.dialect, d, dialect_title(d));
            }
        });
        ui.end_row();
        ui.label(tr("Names of the programs"));
        ui.add(egui::TextEdit::singleline(&mut m.program_name).hint_text(program_names::DEFAULT).desired_width(220.0))
            .on_hover_text(tr("How the programs are named, without extension, with the placeholders {project}, {revision}, {enclosure}, {sheet}, {enclosure_number} and {number}; {number:4} has four digits; empty: {enclosure}_{sheet}"));
        ui.end_row();
        ui.label(tr("Working area"));
        ui.horizontal(|ui| {
            mm(ui, &mut m.area.0);
            ui.label("×");
            mm(ui, &mut m.area.1);
        });
        ui.end_row();
        ui.label(tr("Thickest sheet or bar, mm"));
        mm(ui, &mut m.max_thickness);
        ui.end_row();
    });
    if m.dialect == Dialect::Template {
        if m.dialect != before && m.template.trim().is_empty() {
            m.template = template::EXAMPLE.into();
        }
        template_section(ui, &mut m.template);
    }
    ui.add_space(4.0);
    tools_table(ui, m);
    if m.kind.hole_tool().is_some() || !m.exceptions.is_empty() {
        ui.add_space(4.0);
        exceptions_table(ui, m);
    }
    ui.collapsing(tr("Feeds and times"), |ui| {
        egui::Grid::new("machining_times").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            for (label, v) in [
                (tr("Rapid traverse, mm/min"), &mut m.rapid),
                (tr("Milling feed, mm/min"), &mut m.feed),
                (tr("Time per drilling, punching or bending operation, s"), &mut m.hit_time),
                (tr("Time per tool change, s"), &mut m.tool_change),
                (tr("Correction of the time estimate"), &mut m.time_factor),
            ] {
                ui.label(label);
                ui.add(DragValue::new(v).speed(0.1).range(0.0..=1_000_000.0).clamp_existing_to_range(false).max_decimals(3));
                ui.end_row();
            }
        });
    });
}

fn dialect_title(d: Dialect) -> &'static str {
    match d {
        Dialect::Iso => tr("ISO G-code"),
        Dialect::Heidenhain => "Heidenhain",
        Dialect::Punch => tr("Punching code"),
        Dialect::Csv => "CSV",
        Dialect::Template => tr("Own template"),
    }
}

fn template_section(ui: &mut egui::Ui, text: &mut String) {
    ui.collapsing(tr("Own template"), |ui| {
        ui.add(egui::Label::new(tr("Settings, then a section of lines for every step of a program. The names in braces are replaced; in capitals the text is too.")).wrap());
        egui::ScrollArea::vertical().id_salt("machining_template").max_height(260.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(text).code_editor().desired_width(f32::INFINITY).desired_rows(12));
        });
        ui.collapsing(tr("Sections and placeholders"), |ui| {
            for (name, own) in template::SECTIONS {
                let list: Vec<&str> = own.iter().chain([&template::SHEET]).flat_map(|k| k.iter().copied()).collect();
                ui.add(egui::Label::new(format!("[{name}]  {}", list.join(", "))).wrap());
            }
        });
    });
}

fn tools_table(ui: &mut egui::Ui, m: &mut Machine) {
    ui.label(RichText::new(tr("Tools")).strong());
    let cols = [
        Column::new("number", tr("Number")).min(64.0),
        Column::new("kind", tr("Kind")).min(140.0),
        Column::new("diameter", tr("Diameter")).min(80.0),
        Column::new("height", tr("Height")).min(80.0),
        Column::new("actions", "").fixed(32.0),
    ];
    let cells: Vec<[String; 4]> = m.tools.iter().map(|t| [t.number.to_string(), t.kind.title().into(), t.diameter.to_string(), t.height.to_string()]).collect();
    let mut table = Table::new(ui, "machining_tools", &cols).max_height(260.0).scrolled();
    let order = arrange(ui, &mut table, &cells);
    let mut remove = None;
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let t = &mut m.tools[i];
        let menu = row_menu::begin(row_ui, ("machine tool", i));
        row.col(|ui| {
            ui.push_id(i, |ui| ui.add(DragValue::new(&mut t.number).range(1..=9999).clamp_existing_to_range(false).prefix("T")));
        });
        row.col(|ui| {
            let before = t.kind;
            egui::ComboBox::from_id_salt(("machining_tool", i)).selected_text(t.kind.title()).show_ui(ui, |ui| {
                for k in [ToolKind::Drill, ToolKind::Tap, ToolKind::Mill, ToolKind::PunchRound, ToolKind::PunchRect] {
                    ui.selectable_value(&mut t.kind, k, k.title());
                }
            });
            // Only a rectangular punch has a height, and needs one.
            if t.kind != before {
                t.height = if t.kind == ToolKind::PunchRect { t.diameter } else { 0.0 };
            }
        });
        row.col(|ui| {
            ui.push_id(i, |ui| mm(ui, &mut t.diameter));
        });
        row.col(|ui| {
            if t.kind == ToolKind::PunchRect {
                ui.push_id(i, |ui| mm(ui, &mut t.height));
            } else {
                ui.label("–");
            }
        });
        row.col(|ui| {
            if icons::button(ui, Icon::Delete, tr("Remove the tool")).clicked() {
                remove = Some(i);
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    if let Some(i) = remove {
        m.tools.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("New tool")).clicked() {
        let number = m.tools.iter().map(|t| t.number).max().unwrap_or(0) + 1;
        m.tools.push(Tool { number, kind: m.kind.hole_tool().unwrap_or(ToolKind::PunchRound), diameter: 5.0, height: 0.0 });
    }
}

/// The diameters a machine makes with a tool of another size.
fn exceptions_table(ui: &mut egui::Ui, m: &mut Machine) {
    ui.label(RichText::new(tr("Exceptions")).strong()).on_hover_text(tr("Round holes and cutouts of this diameter are made with this drill or round punch, whatever its size"));
    let tools: Vec<(u32, f32, String)> = m.tools.iter().filter(|t| Some(t.kind) == m.kind.hole_tool()).map(|t| (t.number, t.diameter, format!("T{} {}", t.number, t.name()))).collect();
    let shown = |n: u32| tools.iter().find(|t| t.0 == n).map_or_else(|| format!("T{n}"), |t| t.2.clone());
    let mut remove = None;
    if !m.exceptions.is_empty() {
        let cols = [Column::new("diameter", tr("Diameter")).min(80.0), Column::new("tool", tr("Tool")).min(140.0), Column::new("actions", "").fixed(32.0)];
        let cells: Vec<[String; 2]> = m.exceptions.iter().map(|x| [x.diameter.to_string(), shown(x.tool)]).collect();
        let mut table = Table::new(ui, "machining_exceptions", &cols).max_height(160.0).scrolled();
        let order = arrange(ui, &mut table, &cells);
        table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let x = &mut m.exceptions[i];
            let menu = row_menu::begin(row_ui, ("machine exception", i));
            row.col(|ui| {
                ui.push_id(i, |ui| mm(ui, &mut x.diameter));
            });
            row.col(|ui| {
                egui::ComboBox::from_id_salt(("machining_exception", i)).selected_text(shown(x.tool)).show_ui(ui, |ui| {
                    for (number, _, name) in &tools {
                        ui.selectable_value(&mut x.tool, *number, name.as_str());
                    }
                });
            });
            row.col(|ui| {
                if icons::button(ui, Icon::Delete, tr("Remove the exception")).clicked() {
                    remove = Some(i);
                }
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    }
    if let Some(i) = remove {
        m.exceptions.remove(i);
    }
    let first = tools.first();
    if ui.add_enabled_ui(first.is_some(), |ui| icons::text_button(ui, Icon::Plus, tr("New exception"))).inner.clicked() {
        if let Some(&(tool, size, _)) = first {
            // A size that has none yet.
            let free = (1..).map(|k| size + k as f32 / 10.0).find(|d| m.exceptions.iter().all(|x| (x.diameter - d).abs() > 0.05));
            m.exceptions.push(Exception { diameter: free.unwrap_or(size), tool });
        }
    }
}

#[cfg(test)]
mod tests;
