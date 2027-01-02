//! The Cables pane (roadmap 2.41 PR 5, `docs/roadmap/plans/2-41-views.md`): the cables of the
//! view chosen ([`PaneViews`]), from [`Session::view`], each with its cores and their wires as the
//! connections of the analysis read them ([`openecraft_core::render::cable_wires`]). The view is asked again
//! only when the project changed ([`CablesPane::update`]), so an idle frame evaluates no row.
//! Each core shows its row (plan 2.29, PR 6): the connection it carries and its spare mark, and
//! each cable its shield rows; changes go through the commands of the plugin `routing`.

use super::pane_views::{self, PaneViews};
use openecraft_ui::row_menu::{self, Offered};
use super::remote_ui::kept;
use super::*;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::properties::Object;
use openecraft_core::model::connection::ConnectionKey;
use openecraft_core::model::line::{Shield, ShieldExtent};
use openecraft_core::netlist::{self, Connection};
use openecraft_core::cable_voltage::{self, CableVoltage, Status};
use openecraft_core::line::{self, AgainstPart};
use openecraft_core::ops;
use serde_json::{json, Value};
use openecraft_view::ViewParams;
use std::sync::Arc;

/// A core (cable, designation) and the connections it can carry, each with its label.
type CoreChoices = (String, String, Vec<(ConnectionKey, String)>);

/// What the drawing gives the cores of the cables.
#[derive(Default)]
struct Drawn {
    /// The cores it names ([`named_cores`]).
    named: std::collections::HashSet<(String, String)>,
    /// Its hoses with their ends, which the cores of hose and pipe lines carry ([`hose_labels`]).
    hoses: Vec<(ConnectionKey, String)>,
    /// The rated voltage of the cables beside what they carry.
    volts: std::collections::HashMap<String, CableVoltage>,
    /// The cores of the cables with a part beside those of the part ([`line::against_part`]).
    parts: std::collections::HashMap<String, Option<AgainstPart>>,
}

/// The Cables pane: the cables of the view.
#[derive(Default)]
pub struct CablesPane {
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`CablesPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The text of the filter box: the first input of the view.
    pub filter: String,
    /// The generation of the project, the language and the filter the view was last asked for, also when
    /// it could not be had: the error holds until one of them changes.
    asked: Option<(u64, openecraft_i18n::Lang, String)>,
    /// The tags of the cables shown, below the heading of their group.
    kept: Option<Vec<(String, Vec<String>)>>,
    /// The wires of each cable, and the project and the analysis they are of.
    wires: openecraft_view::CableWires,
    wires_of: Option<(u64, u64)>,
    /// What the drawing gives the cores, of the same project.
    drawn: Drawn,
    /// The choices of the core (cable, designation) whose menu is open, of the same project.
    choices: Option<CoreChoices>,
    error: Option<String>,
}

/// What a click in the pane asks for.
#[derive(Default)]
pub struct CablesOut {
    /// A new cable in the structure of the page shown.
    pub new_cable: bool,
    /// The Cables tool.
    pub show_cables: bool,
    /// A wire or a cable definition: the page and its id.
    pub jump: Option<(usize, u64)>,
    /// The cable whose definition is drawn next.
    pub draw: Option<String>,
    /// The id of the cable to rename.
    pub rename: Option<u64>,
    /// A core moved: the cable, the index of the core and whether up.
    pub moved: Option<(String, usize, bool)>,
    /// A command on a core or shield row and its arguments: one undo step.
    pub command: Option<(&'static str, Value)>,
}

/// What the pane may offer: whether the commands are there, and the cable the next definition
/// line takes.
pub struct CablesCan<'a> {
    pub add: bool,
    pub rename: bool,
    /// The commands on core and shield rows (plugin `routing`).
    pub cores: bool,
    pub target: &'a str,
    /// What working sections keep off the project.
    pub sections: &'a [Arc<ReadOnly>],
}

impl CablesPane {
    /// Whether the cables are those of the project of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked.as_ref().is_some_and(|(generation, lang, filter)| (*generation, *lang) == (session.prj.generation(), openecraft_i18n::lang()) && *filter == self.filter)
    }

    /// The tags of the cables shown, in their order.
    pub fn tags(&self) -> impl Iterator<Item = &String> {
        self.kept.iter().flatten().flat_map(|g| &g.1)
    }

    /// Brings the cables up to date, if the pane was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::Cable);
        if self.def == def && self.is_current(session) {
            return;
        }
        self.def = def;
        self.asked = Some((session.prj.generation(), openecraft_i18n::lang(), self.filter.clone()));
        let params = ViewParams { inputs: pane_views::inputs(&self.def, &self.filter), ..Default::default() };
        match session.view(plugins, &self.def.name, &params) {
            Ok((tree, rows)) => {
                let tag = |i: usize| if let Object::Cable(t) = &rows.rows[i].object { Some(t.clone()) } else { None };
                self.kept = Some(pane_views::groups(&self.def, &tree, &[]).into_iter().map(|(heading, at)| (heading, at.into_iter().filter_map(tag).collect())).collect());
                self.error = rows.error.clone();
            }
            Err(e) => {
                self.kept = None;
                self.error = Some(e);
            }
        }
    }

    /// The toolbar and the cables, each open with its cores.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, can: &CablesCan) -> CablesOut {
        let mut out = CablesOut::default();
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled_ui(can.add, |ui| icons::text_button(ui, Icon::Plus, tr("New cable"))).inner.on_hover_text(tr("In the structure of the current page")).on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                    out.new_cable = true;
                }
                if ui.button(tr("Cables…")).clicked() {
                    out.show_cables = true;
                }
            });
            let w = ui.available_width().max(80.0);
            ui.add_enabled(pane_views::takes_filter(&self.def), egui::TextEdit::singleline(&mut self.filter).hint_text(tr("Filter cables…")).desired_width(w));
        });
        self.shown = true;
        if !self.is_current(session) {
            // The cables follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        if let Some(e) = &self.error {
            ui.label(e.as_str());
        }
        let prj = &session.prj;
        // The cable definition lines (cable, page, id), gathered once a cable is open.
        let defs: std::cell::OnceCell<Vec<(&str, usize, u64)>> = std::cell::OnceCell::new();
        // The cables by tag, the first of a tag as `Project::cable` finds it.
        let by_tag: std::collections::HashMap<&str, _> = prj.cables.iter().rev().map(|c| (c.tag.as_str(), c)).collect();
        // The wires of each cable, as the core rows give them.
        let state = Some((prj.generation(), session.analysis.id));
        if self.wires_of != state {
            (self.wires, self.wires_of) = (openecraft_core::render::cable_wires(prj, &session.analysis.connections), state);
            self.drawn.named = named_cores(prj);
            self.drawn.volts = cable_voltage::cables(prj, &session.analysis.connections).into_iter().map(|v| (v.tag.clone(), v)).collect();
            self.drawn.parts = prj.cables.iter().filter(|c| !c.part.is_empty() && c.media.is_cable()).map(|c| (c.tag.clone(), line::against_part(prj, c))).collect();
            // A netlist older than the project can name what is gone: the hoses stay until it is current.
            if session.analysis_current() {
                self.drawn.hoses = hose_labels(prj, &session.analysis.open);
            }
            self.choices = None;
        }
        let (wires, drawn, choices) = (&self.wires, &self.drawn, &mut self.choices);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (n, (heading, tags)) in self.kept.iter().flatten().enumerate() {
                pane_views::headed(ui, n, heading, |ui| {
                    for c in tags.iter().filter_map(|t| by_tag.get(t.as_str()).copied()) {
                        let used: Vec<(String, usize, u64)> = wires.get(&c.tag).into_iter().flatten().map(|(pi, id, core)| (core.clone(), *pi, *id)).collect();
                        let total = c.core_list().len();
                        // Kept by working sections: the data of the cable, its definitions and its name, each by its own right.
                        let row = kept(can.sections, |l| l.cable(&c.tag));
                        let (line, name) = (kept(can.sections, |l| l.lines(&c.tag)), kept(can.sections, |l| l.cable_name(&c.tag)));
                        let why = row.or(line).or(name);
                        let cores = can.cores && row.is_none();
                        let mark = if why.is_some() { "  🔒" } else { "" };
                        let head = format!("{}   {}/{}  {}{mark}", c.tag, used.len(), total, c.cable_type);
                        let target = can.target == c.tag;
                        let header = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(head).monospace().strong()), ("cable", &c.tag), |ui| {
                            let draw = ui.add_enabled(line.is_none(), egui::Button::selectable(target, tr("Draw cable definition"))).on_disabled_hover_text(line.unwrap_or_default());
                            if draw.on_hover_text(tr("Draw a line across the wires that are cores of this cable")).clicked() {
                                out.draw = Some(c.tag.clone());
                            }
                            let pages = &prj.pages;
                            let mut link = |ui: &mut egui::Ui, (core, pi, wid): &(String, usize, u64)| {
                                if ui.link(tr_fmt!("{}  ›  page {}", core, prj.page_full_name(&pages[*pi]))).clicked() {
                                    out.jump = Some((*pi, *wid));
                                }
                            };
                            // The cores in their order, which the next wires take; each with its wires.
                            let list = c.core_list();
                            let rows = core_wires(&list, &used);
                            let against = drawn.parts.get(&c.tag);
                            for (i, core) in list.iter().enumerate() {
                                let menu = row_menu::begin(ui, ("core", &c.tag, row_menu::content(core)));
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled_ui(row.is_none() && ops::core_step(&list, i, true).is_some(), |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                                        out.moved = Some((c.tag.clone(), i, true));
                                    }
                                    if ui.add_enabled_ui(row.is_none() && ops::core_step(&list, i, false).is_some(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                                        out.moved = Some((c.tag.clone(), i, false));
                                    }
                                    if !used.iter().any(|u| &u.0 == core) {
                                        ui.weak(tr_fmt!("{}  (free)", core));
                                    } else if rows[i].is_empty() {
                                        // A designation the cable has again: its wires are listed at the first one.
                                        ui.weak(core.as_str());
                                    }
                                    rows[i].iter().for_each(|w| link(ui, w));
                                    if against.and_then(Option::as_ref).is_some_and(|a| a.in_part.get(i) == Some(&false)) {
                                        ui.colored_label(crate::style::warning(), tr("not in the part")).on_hover_text(tr_fmt!("Part {} has no core of this designation", c.part));
                                    }
                                    // A repeated designation shares the row of its first core.
                                    if !list[..i].contains(core) {
                                        ui.add_enabled_ui(cores, |ui| core_row(ui, session, drawn, c, core, choices, &mut out.command));
                                    }
                                });
                                menu.end(ui);
                            }
                            if let Some((v, text)) = drawn.volts.get(&c.tag).and_then(|v| Some((v, voltage_text(v)?))) {
                                ui.colored_label(if v.status() == Status::Fail { crate::style::error() } else { crate::style::neutral() }, text);
                            }
                            if let Some((text, open)) = against.and_then(|a| part_text(a.as_ref())) {
                                ui.colored_label(if open { crate::style::neutral() } else { crate::style::warning() }, text);
                            }
                            ui.add_enabled_ui(cores, |ui| shield_rows(ui, c, &mut out.command));
                            // Wires with a core the cable does not have come after them.
                            let mut other: Vec<_> = used.iter().filter(|u| !list.contains(&u.0)).collect();
                            other.sort_by(|a, b| natural_cmp(&a.0, &b.0));
                            other.into_iter().for_each(|w| link(ui, w));
                            let defs = defs.get_or_init(|| pages.iter().enumerate().flat_map(|(pi, pg)| pg.cable_defs.iter().map(move |d| (d.cable.as_str(), pi, d.id))).collect());
                            for (_, pi, id) in defs.iter().filter(|d| d.0 == c.tag) {
                                let menu = row_menu::begin(ui, ("definition", id));
                                let page = prj.page_full_name(&pages[*pi]);
                                if ui.link(tr_fmt!("Cable definition on page {}", page)).offered(tr("Show")).clicked() {
                                    out.jump = Some((*pi, *id));
                                }
                                menu.end(ui);
                            }
                        });
                        let header = if let Some(why) = why { header.header_response.on_hover_text(why) } else { header.header_response };
                        header.context_menu(|ui| {
                            if ui.add_enabled(can.rename && name.is_none(), egui::Button::new(tr("Rename cable…"))).on_disabled_hover_text(name.unwrap_or_default()).clicked() {
                                out.rename = Some(c.id);
                                ui.close();
                            }
                            ui.add_enabled_ui(cores, |ui| choice_boxes(ui, c, row, &mut out.command));
                            if c.generated && ui.add_enabled(cores, egui::Button::new(tr("Keep as manual cable"))).on_hover_text(tr("Later runs of Generate cables leave it alone")).on_disabled_hover_text(row.unwrap_or_default()).clicked() {
                                out.command = Some(("keep_generated_cables", json!({ "cables": c.tag })));
                                ui.close();
                            }
                            for (all, text, hint) in [
                                (false, tr("Reassign cores"), tr("Protective conductors on protective cores, shields on shields, colour and cross-section as the wires ask; cores that fit stay")),
                                (true, tr("Reassign all cores"), tr("The same rules, all cores anew in the order of the drawing")),
                            ] {
                                if !c.media.is_fluid() && ui.add_enabled(can.cores, egui::Button::new(text)).on_hover_text(hint).clicked() {
                                    out.command = Some(("reassign_cores", json!({ "cable": c.tag, "all": all })));
                                    ui.close();
                                }
                            }
                            let mut known = c.length_known(prj);
                            if ui.add_enabled(can.cores, egui::Checkbox::new(&mut known, tr("Length known"))).on_hover_text(tr("The length entered stays: planning the routes does not write over it")).clicked() {
                                out.command = Some(("set_cable", json!({ "cable": c.tag, "fixed_length": known })));
                                ui.close();
                            }
                            if ui.add_enabled(line.is_none(), egui::Button::new(tr("Draw cable definition"))).on_disabled_hover_text(line.unwrap_or_default()).clicked() {
                                out.draw = Some(c.tag.clone());
                            }
                            ui.add_enabled_ui(cores, |ui| pairs_menu(ui, c, &mut out.command));
                        });
                    }
                });
            }
            if prj.cables.is_empty() {
                ui.weak(tr("No cables yet. Draw a cable definition across wires or add a cable."));
            } else if self.error.is_none() && self.kept.as_ref().is_some_and(|k| k.iter().all(|g| g.1.is_empty())) {
                ui.weak(tr("No cable matches the filter"));
            }
        });
        out
    }
}

/// The spare mark of the core `core` of `c` and the connection it carries, to change. The connection of a core
/// the drawing names ([`Drawn::named`]) is only shown: its row follows the wires ([`openecraft_core::line`]).
fn core_row(
    ui: &mut egui::Ui,
    session: &Session,
    drawn: &Drawn,
    c: &Cable,
    core: &str,
    choices: &mut Option<CoreChoices>,
    command: &mut Option<(&'static str, Value)>,
) {
    let (prj, connections): (&Project, &[Connection]) = (&session.prj, &session.analysis.connections);
    let row = c.core_row(core);
    let mut spare = row.is_some_and(|r| r.spare);
    if ui.checkbox(&mut spare, tr("Spare")).on_hover_text(tr("Reserved, not used")).changed() {
        *command = Some(("set_core_spare", json!({ "cable": c.tag, "core": core, "spare": spare })));
    }
    let pair = c.pair_of(core);
    if !pair.is_empty() {
        ui.weak(tr_fmt!("Pair {}", pair)).on_hover_text(tr("Twisted with the other cores of this pair"));
    }
    if drawn.named.contains(&(c.tag.clone(), core.to_string())) {
        if let Some(text) = connections.iter().find(|k| k.cable == c.tag && k.core == core).and_then(|k| ends(prj, k)) {
            ui.weak(text).on_hover_text(tr("The wires of the drawing name this core: change it there"));
        }
        return;
    }
    let carried = row.and_then(|r| r.connection);
    let label = |k: ConnectionKey| connection_label(prj, connections, k).or_else(|| drawn.hoses.iter().find(|h| h.0 == k).map(|h| h.1.clone()));
    let shown = carried.map_or_else(|| tr("No connection").to_string(), |k| label(k).unwrap_or_else(|| k.to_string()));
    egui::ComboBox::from_id_salt(("core_connection", &c.tag, core)).selected_text(shown).show_ui(ui, |ui| {
        if ui.selectable_label(carried.is_none(), tr("No connection")).clicked() {
            *command = Some(assign(&c.tag, core, None));
        }
        if !matches!(&*choices, Some((tag, name, _)) if tag == &c.tag && name == core) {
            let offered = if c.media.is_fluid() { hose_choices(prj, &drawn.hoses, &c.tag, core) } else { core_choices(prj, connections, &c.tag, core) };
            *choices = Some((c.tag.clone(), core.to_string(), offered));
        }
        for (key, label) in choices.iter().flat_map(|c| &c.2) {
            if ui.selectable_label(carried == Some(*key), label.as_str()).clicked() {
                *command = Some(assign(&c.tag, core, Some(*key)));
            }
        }
    });
}

/// What is chosen by hand for `c`, for its context menu; `why` says why it is locked.
fn choice_boxes(ui: &mut egui::Ui, c: &Cable, why: Option<&str>, command: &mut Option<(&'static str, Value)>) {
    for (on, key, text, hint) in [
        (c.manual_part, "manual_part", tr("Choose the part by hand only"), tr("Select cable parts leaves this cable alone")),
        (c.exchange_ends, "exchange_ends", tr("Exchange source and target"), tr("The other way round than the rules for cables say; the reports of the cable follow")),
    ] {
        let mut set = on;
        if ui.checkbox(&mut set, text).on_hover_text(hint).on_disabled_hover_text(why.unwrap_or_default()).clicked() {
            *command = Some(("set_cable", json!({ "cable": c.tag, key: set })));
            ui.close();
        }
    }
}

/// What the pane says about the rated voltage of a cable; nothing of a cable without a connection.
pub fn voltage_text(v: &CableVoltage) -> Option<String> {
    if v.carried.connections == 0 {
        return None;
    }
    Some(match (v.status(), v.rated, v.carried.stated) {
        (Status::Pass, _, Some(stated)) => tr_fmt!("Rated voltage {}: enough for {} V", v.text, stated),
        (Status::Fail, _, Some(stated)) => tr_fmt!("Rated voltage {}: too low for {} V", v.text, stated),
        (_, None, _) => tr("Rated voltage not verified: neither the cable nor its part states one").to_string(),
        _ => tr_fmt!("Rated voltage {}: not verified, the voltage of some connections or between two phases is not known", v.text),
    })
}

/// Which cores of `c` are twisted with each other, for its context menu.
fn pairs_menu(ui: &mut egui::Ui, c: &Cable, command: &mut Option<(&'static str, Value)>) {
    ui.menu_button(tr("Core pairs"), |ui| {
        for (args, text) in [
            (json!({ "cable": c.tag, "size": 2 }), tr("In pairs, in the order of the cores")),
            (json!({ "cable": c.tag, "size": 4 }), tr("In star quads, in the order of the cores")),
            (json!({ "cable": c.tag, "pairs": "" }), tr("No pairs")),
        ] {
            if ui.button(text).clicked() {
                *command = Some(("set_core_pairs", args));
                ui.close();
            }
        }
    });
}

/// What the pane says below the cores about the part of the cable, and whether it only says that nothing could be
/// compared. Nothing when the cable has every core of the part.
pub fn part_text(against: Option<&AgainstPart>) -> Option<(String, bool)> {
    match against {
        None => Some((tr("Cores against the part: not verified, the part is unknown or states none").to_string(), true)),
        Some(a) if a.missing.is_empty() => None,
        Some(a) => Some((tr_fmt!("Cores of the part the cable does not have: {}", a.missing.join(" ")), false)),
    }
}

/// The shield rows of `c`, each to remove, and the shields to add.
fn shield_rows(ui: &mut egui::Ui, c: &Cable, command: &mut Option<(&'static str, Value)>) {
    for s in &c.shields {
        let menu = row_menu::begin(ui, ("shield", s.id));
        ui.horizontal_wrapped(|ui| {
            if icons::button(ui, Icon::Delete, tr("Remove shield")).clicked() {
                *command = Some(("remove_shield", json!({ "cable": c.tag, "shield": s.id })));
            }
            ui.label(shield_text(c, s));
        });
        menu.end(ui);
    }
    ui.menu_button(tr("Add shield"), |ui| {
        for (extent, text) in [(ShieldExtent::All, tr("Over all cores")), (ShieldExtent::External, tr("External"))] {
            if ui.button(text).clicked() {
                *command = Some(("add_shield", json!({ "cable": c.tag, "extent": extent.key() })));
            }
        }
    });
}

/// What `reassign_cores` answered, as the editor tells it.
pub fn reassigned(prj: &Project, connections: &[Connection], answer: &Value) -> String {
    let moved = answer["moved"].as_array().map_or(0, Vec::len);
    let mut text = if moved == 0 { tr("No connection moved.").to_string() } else { tr_fmt!("Connections moved to another core: {}.", moved) };
    let open: Vec<String> = answer["not_fitting"].as_array().into_iter().flatten().filter_map(|n| {
        let key: ConnectionKey = n["connection"].as_str()?.parse().ok()?;
        let ends = connection_label(prj, connections, key).unwrap_or_else(|| key.to_string());
        Some(match n["reason"].as_str()? {
            "kind" => tr_fmt!("{}: the cable has no core for its kind of conductor", ends),
            "pair" => tr_fmt!("{}: no core belongs to its pair", ends),
            "color" => tr_fmt!("{}: no core has its colour", ends),
            "cross_section" => tr_fmt!("{}: no core states a sufficient cross-section", ends),
            _ => tr_fmt!("{}: the cores that fit are in use", ends),
        })
    }).collect();
    for line in open {
        text.push('\n');
        text.push_str(&line);
    }
    text
}

/// The command that assigns the core `core` of the cable `tag` to `key`, or frees it.
pub fn assign(tag: &str, core: &str, key: Option<ConnectionKey>) -> (&'static str, Value) {
    let mut args = json!({ "cable": tag, "core": core });
    if let Some(key) = key {
        args["connection"] = key.to_string().into();
    }
    ("assign_core", args)
}

/// What a shield of `c` covers, as the pane shows it.
pub fn shield_text(c: &Cable, s: &Shield) -> String {
    let name = if s.name.is_empty() { tr("Shield").to_string() } else { s.name.clone() };
    match s.extent {
        ShieldExtent::All => tr_fmt!("{}: over all cores", name),
        ShieldExtent::External => tr_fmt!("{}: external", name),
        ShieldExtent::None => tr_fmt!("{}: none", name),
        ShieldExtent::Group => {
            let cores: Vec<&str> = s.cores.iter().filter_map(|id| c.core_rows.iter().find(|r| r.id == *id)).map(|r| r.name.as_str()).collect();
            tr_fmt!("{}: over the cores {}", name, cores.join(" "))
        }
    }
}

/// The ends of the connection `key` (`-K1:13 - -X1:2`); `None` when no connection has it.
pub fn connection_label(prj: &Project, connections: &[Connection], key: ConnectionKey) -> Option<String> {
    connections.iter().find(|c| c.key == key).and_then(|c| ends(prj, c))
}

fn ends(prj: &Project, c: &Connection) -> Option<String> {
    // A netlist older than the project can name a symbol that is gone.
    let there = |p: netlist::PinRef| prj.pages.get(p.page).is_some_and(|pg| p.sym < pg.symbols.len());
    (there(c.a) && there(c.b)).then(|| format!("{} - {}", netlist::pin_designation(prj, c.a), netlist::pin_designation(prj, c.b)))
}

/// The cores (cable, designation) that a wire or a pre-planned connection of the drawing names. Since
/// plan 2.29 PR 3b-2 a wire names one only where it keeps its field (`line::settle`: parallel cores of one
/// key, a core given twice); the step of an edit writes its row from it, so the row is only shown.
pub fn named_cores(prj: &Project) -> std::collections::HashSet<(String, String)> {
    let mut out = std::collections::HashSet::new();
    for pg in &prj.pages {
        let wires = pg.wires.iter().map(|w| (&w.cable, &w.core));
        let planned = pg.conn_defs.iter().filter(|d| d.planned().is_some()).map(|d| (&d.cable, &d.core));
        for (cable, core) in wires.chain(planned) {
            if !cable.is_empty() && !core.is_empty() {
                out.insert((cable.clone(), core.clone()));
            }
        }
    }
    out
}

/// The connections the cores other than `core` of the cable `tag` carry.
fn taken(prj: &Project, tag: &str, core: &str) -> std::collections::HashSet<ConnectionKey> {
    let mut out = std::collections::HashSet::new();
    for c in &prj.cables {
        out.extend(c.core_rows.iter().filter(|r| !(c.tag == tag && r.name == core)).filter_map(|r| r.connection));
    }
    out
}

/// The hoses of the drawing with their ends; none where no line carries hoses. `open`: the netlist of `prj`
/// with the terminal sides apart.
pub fn hose_labels(prj: &Project, open: &netlist::Netlist) -> Vec<(ConnectionKey, String)> {
    if !prj.cables.iter().any(|c| c.media.is_fluid()) {
        return Vec::new();
    }
    openecraft_core::fluid::hoses(prj, open).into_iter().map(|h| (h.key, format!("{} - {}", h.from, h.to))).collect()
}

/// Of `hoses` ([`hose_labels`]) those the core `core` of the hose or pipe line `tag` can carry: none another core
/// carries, each key once.
pub fn hose_choices(prj: &Project, hoses: &[(ConnectionKey, String)], tag: &str, core: &str) -> Vec<(ConnectionKey, String)> {
    let taken = taken(prj, tag, core);
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<(ConnectionKey, String)> = hoses.iter().filter(|h| !taken.contains(&h.0) && seen.insert(h.0)).cloned().collect();
    out.sort_by(|a, b| natural_cmp(&a.1, &b.1));
    out
}

/// The connections the core `core` of the cable `tag` can carry, with their ends: those on the cable
/// first, then those on no cable; no jumper, none another core carries, each key once.
pub fn core_choices(prj: &Project, connections: &[Connection], tag: &str, core: &str) -> Vec<(ConnectionKey, String)> {
    let taken = taken(prj, tag, core);
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<(bool, ConnectionKey, String)> = connections
        .iter()
        .filter(|c| c.joint.is_empty() && (c.cable == tag || c.cable.is_empty()) && !taken.contains(&c.key) && seen.insert(c.key))
        .filter_map(|c| Some((c.cable != tag, c.key, ends(prj, c)?)))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| natural_cmp(&a.2, &b.2)));
    out.into_iter().map(|(_, key, label)| (key, label)).collect()
}

/// The wires (core, page, wire id) the pane lists at each core of `list`: a designation the cable
/// has more than once lists its wires at its first core only.
pub fn core_wires<'a>(list: &[String], used: &'a [(String, usize, u64)]) -> Vec<Vec<&'a (String, usize, u64)>> {
    list.iter()
        .enumerate()
        .map(|(i, core)| if list[..i].contains(core) { Vec::new() } else { used.iter().filter(|u| u.0 == *core).collect() })
        .collect()
}

#[cfg(test)]
mod tests;
