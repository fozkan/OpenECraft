//! Fluid and process: hose properties of fluid wires, the hose defaults, the fluid
//! netlist, fluid device groups, the links to the electrical devices and the PCT
//! loops of the pre-planning with their engineering status.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use openecraft_i18n::{tr, tr_fmt};
use super::typed_text::{parse_tags, typed_text};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::electrofluid::{self, GroupKind};
use openecraft_core::engine::{self, FieldValue, Op, Origin, TypedOp};
use openecraft_core::fluid::{self, LineType, Medium};
use openecraft_core::model::device_ref::DeviceText;
use openecraft_core::model::{Project, ReportId, ReportKind, Wire};
use openecraft_core::netlist::Net;
use openecraft_core::process::{self, PctLoop, Status};
use openecraft_core::symbols::Category;
use egui::{Color32, RichText};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Hoses,
    Groups,
    ElectroFluid,
    Loops,
}

#[derive(Default)]
pub struct ProcessUi {
    pub open: bool,
    pub tab: Tab,
    /// Result of the last synchronization.
    pub message: String,
}

pub fn medium_combo(ui: &mut egui::Ui, id: &str, value: &mut Option<Medium>, default: Medium) {
    let shown = value.map(|m| m.title().to_string()).unwrap_or_else(|| tr_fmt!("{} (default)", default.title()));
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(value, None, tr_fmt!("{} (default)", default.title()));
        for m in Medium::ALL {
            ui.selectable_value(value, Some(m), m.title());
        }
    });
}

pub fn status_color(s: Status) -> Color32 {
    match s {
        Status::Planned => crate::style::neutral(),
        Status::InProgress => crate::style::warning(),
        Status::Engineered => crate::style::ok(),
    }
}

/// The text of a hose field as the wires hold it.
pub fn trimmed(text: &str) -> String {
    text.trim().to_string()
}

/// A list of device tags typed as one text: the tags that stay keep their device.
pub fn tags_edit(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, tags: &mut Vec<DeviceText>, hint: &str, width: f32) {
    if let (_, Some(text)) = typed_text(ui, salt, &tags.join(" "), |t| parse_tags(t).join(" "), hint, width) {
        openecraft_core::model::device_ref::set_texts(tags, parse_tags(&text));
    }
}

/// The values of the hose form that apply to every wire of the hose.
#[derive(Clone, Debug, PartialEq)]
pub struct HoseProps {
    pub medium: Option<Medium>,
    pub size: String,
    pub color: String,
    pub length: f32,
    pub hose: Option<fluid::HoseConfig>,
}

/// Sets the hose form's properties `props` (texts trimmed) on a wire.
pub fn set_hose(w: &mut Wire, p: &HoseProps) {
    (w.medium, w.cross_section, w.color, w.length) = (p.medium, p.size.trim().to_string(), p.color.trim().to_string(), p.length);
    w.hose = p.hose.clone();
}

/// Sets the hose form's values on the hose `net`: the properties `props` on each of its wires where
/// given, and the hose number `number` (trimmed) where given, fixed unless empty (`wirenum::set`).
pub fn edit_hose(prj: &mut Project, net: &Net, props: Option<&HoseProps>, number: Option<&str>) {
    for (pi, wid) in &net.wires {
        if let (Some(p), Some(w)) = (props, prj.pages.get_mut(*pi).and_then(|pg| pg.wires.iter_mut().find(|w| w.id == *wid))) {
            set_hose(w, p);
        }
    }
    if let Some(n) = number.map(str::trim) {
        openecraft_core::wirenum::set(prj, net, n, !n.is_empty());
    }
}

/// What the user did in the pane, done after drawing as one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    AddGroup,
    /// Deletes the group (index).
    RemoveGroup(usize),
    Synchronize,
    AddLoop,
    /// Adds the loop of the P&ID to the pre-planning.
    DefineLoop(String),
    RemoveLoop(String),
}

/// The fluid settings `after` instead of the project's, as an edit that stays open while the user
/// types or drags: one undo step at the commit after the gesture.
pub fn open_fluid(session: &mut Session, after: fluid::FluidSettings) {
    if after != session.prj.fluid {
        // Made from the project's own field: the op fits.
        _ = session.apply_ops(vec![Op::Typed(TypedOp::set_field(FieldValue::fluid(session.prj.fluid.clone()), FieldValue::fluid(after)))]);
    }
}

/// The PCT loops `after` instead of the project's, as an open edit like [`open_fluid`].
pub fn open_loops(session: &mut Session, after: Vec<PctLoop>) {
    if after != session.prj.pct_loops {
        _ = session.apply_ops(vec![Op::Typed(TypedOp::set_field(FieldValue::pct_loops(session.prj.pct_loops.clone()), FieldValue::pct_loops(after)))]);
    }
}

/// Sets the field to `after` as one undo step named `command`; an edit still open is committed first.
pub fn step(session: &mut Session, command: &str, before: FieldValue, after: FieldValue) {
    if before == after {
        return;
    }
    // Made from the project's own field, which the commit's fixups do not change: the op fits.
    _ = session.edit_typed(Origin::Editor, command, |_| Ok(vec![TypedOp::set_field(before, after)]));
}

/// Does what the user asked for in the pane.
pub fn process_action(session: &mut Session, plugins: &Plugins, st: &mut ProcessUi, action: Action) {
    let prj = &session.prj;
    let (fluid_now, loops_now) = (prj.fluid.clone(), prj.pct_loops.clone());
    let (mut fluid, mut loops) = (fluid_now.clone(), loops_now.clone());
    match action {
        Action::AddGroup => {
            // The group and the mark of its tag are one step; made from the project itself: the ops fit.
            _ = session.edit_typed(Origin::Editor, "set_fluid_group", |prj| {
                let mut next = Project::clone(prj);
                electrofluid::add_group(&mut next);
                Ok(engine::diff(prj, &next))
            });
        }
        Action::RemoveGroup(i) => {
            if i < fluid.groups.len() {
                fluid.groups.remove(i);
                step(session, "delete_fluid_group", FieldValue::fluid(fluid_now), FieldValue::fluid(fluid));
            }
        }
        Action::Synchronize => {
            // Links and function texts of the pages: the command of the plugin.
            let ran = match plugins.command("sync_electro_fluid") {
                Some(command) => session.run_command(plugins, command, Origin::Editor, &serde_json::Map::new()),
                None => Err(tr("The plugin of process engineering is switched off").to_string()),
            };
            st.message = match ran {
                Ok(v) => tr_fmt!("{} links created, {} function texts copied", v["linked"].as_array().map_or(0, Vec::len), v["texts_copied"].as_u64().unwrap_or(0)),
                Err(e) => e,
            };
        }
        Action::AddLoop => {
            let idx = openecraft_core::index::Index::build(prj);
            let shown = process::loops(prj, &idx);
            let next = (1..).map(|n| (100 + n).to_string()).find(|n| !shown.iter().any(|l| &l.name == n)).unwrap_or_default();
            loops.push(PctLoop { name: next, ..Default::default() });
            step(session, "set_pct_loop", FieldValue::pct_loops(loops_now), FieldValue::pct_loops(loops));
        }
        Action::DefineLoop(name) => {
            loops.push(PctLoop { name, ..Default::default() });
            step(session, "set_pct_loop", FieldValue::pct_loops(loops_now), FieldValue::pct_loops(loops));
        }
        Action::RemoveLoop(name) => {
            loops.retain(|l| l.name != name);
            step(session, "delete_pct_loop", FieldValue::pct_loops(loops_now), FieldValue::pct_loops(loops));
        }
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct ProcessOut {
    /// Show this report.
    pub report: Option<ReportId>,
    /// Select the page (index) and the element.
    pub jump: Option<(usize, u64)>,
}

/// Draws the pane.
pub fn process_pane(session: &mut Session, plugins: &Plugins, st: &mut ProcessUi, ui: &mut egui::Ui) -> ProcessOut {
    let (mut jump, mut report, mut action) = (None, None, None);
    ui.scope(|ui| {
        openecraft_ui::ui_kit::segmented_tabs(
            ui,
            "process_tabs",
            &[
                (Tab::Hoses, tr("Hoses and pipes")),
                (Tab::Groups, tr("Device groups")),
                (Tab::ElectroFluid, tr("Electro-fluid")),
                (Tab::Loops, tr("PCT loops (pre-planning)")),
            ],
            &mut st.tab,
        );
        ui.add_space(6.0);
        match st.tab {
            Tab::Hoses => hoses_tab(session, ui, &mut jump, &mut report),
            Tab::Groups => groups_tab(session, ui, &mut report, &mut action),
            Tab::ElectroFluid => electro_fluid_tab(session, st, ui, &mut jump, &mut report, &mut action),
            Tab::Loops => loops_tab(session, ui, &mut jump, &mut report, &mut action),
        }
    });
    if let Some(a) = action {
        process_action(session, plugins, st, a);
    }
    ProcessOut { report, jump }
}

pub fn hoses_tab(session: &mut Session, ui: &mut egui::Ui, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>) {
    let mut fluid = session.prj.fluid.clone();
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.weak(tr("Wires between the ports of fluid power and P&ID symbols are hoses / pipes: their own nets, numbered with the wire numbering, listed in the hose list."));
        let f = &mut fluid;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Default medium"));
            let mut m = Some(f.medium);
            egui::ComboBox::from_id_salt("fmedium").selected_text(f.medium.title()).show_ui(ui, |ui| {
                for x in Medium::ALL {
                    ui.selectable_value(&mut m, Some(x), x.title());
                }
            });
            f.medium = m.unwrap_or_default();
            ui.label(tr("Nominal size"));
            ui.add(egui::TextEdit::singleline(&mut f.size).desired_width(70.0));
            ui.label(tr("Colour"));
            ui.add(egui::TextEdit::singleline(&mut f.color).desired_width(50.0));
            ui.label(tr("Number prefix"));
            ui.add(egui::TextEdit::singleline(&mut f.prefix).desired_width(40.0));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Operating pressure"));
            ui.add(egui::DragValue::new(&mut f.pressure).speed(0.5).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" bar")).on_hover_text(tr("Hoses rated below it are errors; 0 = not checked"));
            ui.label(tr("Cutting allowance per end"));
            ui.add(egui::DragValue::new(&mut f.allowance).speed(1.0).range(-500.0..=500.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Added to both ends of the length for the cut length (insertion depth)"));
        });
        ui.horizontal_wrapped(|ui| {
            for (k, label) in [
                (ReportKind::HoseList, tr("📊 Hose list")),
                (ReportKind::HoseConfiguration, tr("📊 Hose configuration")),
                (ReportKind::TubingList, tr("📊 Tubing / piping list")),
                (ReportKind::FluidNetlist, tr("📊 Fluid netlist")),
            ] {
                if ui.button(label).clicked() {
                    *report = Some(k.into());
                }
            }
        });
    });
    open_fluid(session, fluid);
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Fluid netlist"));
        let nets = fluid::fluid_nets(&session.prj, &session.analysis.open);
        let cols = [
            Column::new("net", tr("Net")),
            Column::new("number", tr("Hose no.")),
            Column::new("line", tr("Line")),
            Column::new("medium", tr("Medium")),
            Column::new("size", tr("Nominal size")),
            Column::new("ports", tr("Ports")),
        ];
        let mut table = Table::new(ui, "fluidnets", &cols);
        let ports_text: Vec<String> = nets.iter().map(|n| n.ports.iter().map(|p| format!("{} ({})", p.designation, p.kind.title())).collect::<Vec<_>>().join(", ")).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => nets.iter().take(500).map(|n| n.net.as_str()).collect(),
                    1 => nets.iter().take(500).map(|n| n.number.as_str()).collect(),
                    2 => nets.iter().take(500).map(|n| n.line.title()).collect(),
                    3 => nets.iter().take(500).map(|n| n.medium.title()).collect(),
                    4 => nets.iter().take(500).map(|n| n.size.as_str()).collect(),
                    _ => ports_text.iter().take(500).map(String::as_str).collect(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, nets.iter().map(|n| n.net.as_str())),
                1 => table.fit_content(ui, col, nets.iter().map(|n| n.number.as_str())),
                2 => table.fit_content(ui, col, nets.iter().map(|n| n.line.title())),
                3 => table.fit_content(ui, col, nets.iter().map(|n| n.medium.title())),
                4 => table.fit_content(ui, col, nets.iter().map(|n| n.size.as_str())),
                _ => table.fit_content(ui, col, ports_text.iter().map(String::as_str)),
            }
        }
        let mut order: Vec<usize> = (0..nets.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => nets[i].net.as_str(),
                    1 => nets[i].number.as_str(),
                    2 => nets[i].line.title(),
                    3 => nets[i].medium.title(),
                    4 => nets[i].size.as_str(),
                    _ => ports_text[i].as_str(),
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                let n = &nets[i];
                [n.net.as_str(), n.number.as_str(), n.line.title(), n.medium.title(), n.size.as_str(), ports_text[i].as_str()]
                    .iter()
                    .enumerate()
                    .fold(base_height, |h, (col, txt)| {
                        let Some(&w) = widths.get(col) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
            }).collect()
        }, |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let n = &nets[i];
            let menu = row_menu::begin(row_ui, ("net", &n.net, &n.number));
            let cell_label = |ui: &mut egui::Ui, txt: &str| {
                let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
                ui.add(label).on_hover_text(txt);
            };
            row.col(|ui| cell_label(ui, &n.net));
            row.col(|ui| cell_label(ui, &n.number));
            row.col(|ui| cell_label(ui, n.line.title()));
            row.col(|ui| cell_label(ui, n.medium.title()));
            row.col(|ui| cell_label(ui, &n.size));
            row.col(|ui| {
                if wrap {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                }
                if ui.link(&ports_text[i]).on_hover_text(&ports_text[i]).offered(tr("Show")).clicked() {
                    *jump = n.ports.first().map(|p| (p.pin.page, session.prj.pages[p.pin.page].symbols[p.pin.sym].id));
                }
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    });
}

pub fn groups_tab(session: &mut Session, ui: &mut egui::Ui, report: &mut Option<ReportId>, action: &mut Option<Action>) {
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("Group")).clicked() {
                *action = Some(Action::AddGroup);
            }
            if icons::text_button(ui, Icon::Report, tr("Fluid device groups")).clicked() {
                *report = Some(ReportKind::FluidDeviceGroups.into());
            }
            ui.weak(tr("Valve terminals, service units and manifolds: their fluid devices in slot order, separated by blanks."));
        });
    });
    let mut fluid = session.prj.fluid.clone();
    let cols = [
        Column::new("group", tr("Group")),
        Column::new("kind", tr("Kind")),
        Column::new("description", tr("Description")),
        Column::new("slots", tr("Places")),
        Column::new("devices", tr("Devices")),
        Column::new("part", tr("Part")),
        Column::new("actions", "").fixed(32.0),
    ];
    let mut table = Table::new(ui, "fluidgroups", &cols);
    let tags_txt: Vec<String> = fluid.groups.iter().map(|g| g.tag.to_string()).collect();
    let slots_txt: Vec<String> = fluid.groups.iter().map(|g| g.slots.to_string()).collect();
    let members_txt: Vec<String> = fluid.groups.iter().map(|g| g.members.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(" ")).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => tags_txt.iter().take(500).map(String::as_str).collect(),
                1 => fluid.groups.iter().take(500).map(|g| g.kind.title()).collect(),
                2 => fluid.groups.iter().take(500).map(|g| g.description.as_str()).collect(),
                3 => slots_txt.iter().take(500).map(String::as_str).collect(),
                4 => members_txt.iter().take(500).map(String::as_str).collect(),
                5 => fluid.groups.iter().take(500).map(|g| g.part.as_str()).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, tags_txt.iter().map(String::as_str)),
            1 => table.fit_content(ui, col, fluid.groups.iter().map(|g| g.kind.title())),
            2 => table.fit_content(ui, col, fluid.groups.iter().map(|g| g.description.as_str())),
            3 => table.fit_content(ui, col, slots_txt.iter().map(String::as_str)),
            4 => table.fit_content(ui, col, members_txt.iter().map(String::as_str)),
            5 => table.fit_content(ui, col, fluid.groups.iter().map(|g| g.part.as_str())),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..fluid.groups.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => tags_txt[i].as_str(),
                1 => fluid.groups[i].kind.title(),
                2 => fluid.groups[i].description.as_str(),
                3 => slots_txt[i].as_str(),
                4 => members_txt[i].as_str(),
                5 => fluid.groups[i].part.as_str(),
                _ => "",
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let g = &mut fluid.groups[i];
        let menu = row_menu::begin(row_ui, ("group", row_menu::content(g)));
        row.col(|ui| {
            ui.push_id(i, |ui| {
                let mut tag = g.tag.to_string();
                let w = ui.available_width().max(40.0);
                if ui.add(egui::TextEdit::singleline(&mut tag).desired_width(w)).changed() {
                    g.tag.set(tag);
                }
            });
        });
        row.col(|ui| {
            let w = ui.available_width().max(40.0);
            egui::ComboBox::from_id_salt(("gkind", i)).width(w).selected_text(g.kind.title()).show_ui(ui, |ui| {
                for k in GroupKind::ALL {
                    ui.selectable_value(&mut g.kind, k, k.title());
                }
            });
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                let w = ui.available_width().max(40.0);
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut g.description, w));
            });
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                ui.add(egui::DragValue::new(&mut g.slots).range(0..=128).clamp_existing_to_range(false)).on_hover_text(tr("0 = not limited"));
            });
        });
        row.col(|ui| {
            let w = ui.available_width().max(40.0);
            tags_edit(ui, ("gmembers", i), &mut g.members, "-QM1 -QM2", w);
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                let w = ui.available_width().max(40.0);
                ui.add(egui::TextEdit::singleline(&mut g.part).desired_width(w));
            });
        });
        row.col(|ui| {
            if icons::button(ui, Icon::Delete, tr("Delete group")).clicked() {
                *action = Some(Action::RemoveGroup(i));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    open_fluid(session, fluid);
}

pub fn electro_fluid_tab(session: &mut Session, st: &mut ProcessUi, ui: &mut egui::Ui, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>, action: &mut Option<Action>) {
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Rotate, tr("Synchronize")).on_hover_text(tr("Links solenoid valves with the coil of the same number (-QM3 › -MB3) and copies function texts")).clicked() {
                *action = Some(Action::Synchronize);
            }
            if icons::text_button(ui, Icon::Report, tr("Electro-fluid cross reference")).clicked() {
                *report = Some(ReportKind::ElectroFluid.into());
            }
            if !st.message.is_empty() {
                ui.weak(&st.message);
            }
        });
        ui.weak(tr("Electrical devices that actuate or monitor a fluid device (solenoid coils, position and pressure switches); both schematics show cross references to each other."));
    });
    let idx = openecraft_core::index::Index::build(&session.prj);
    let rows: Vec<(String, String, usize, (usize, u64))> = idx
        .sorted_tags()
        .into_iter()
        .filter_map(|t| {
            let (def, _, loc) = electrofluid::main_of(&session.prj, &idx, t).filter(|(d, _, _)| d.category == Category::Fluid)?;
            Some((t.clone(), tr(def.name).to_string(), electrofluid::solenoids(&def), (loc.page, loc.sym_id)))
        })
        .collect();
    let mut fluid = session.prj.fluid.clone();
    let cols = [
        Column::new("device", tr("Fluid device")),
        Column::new("function", tr("Function")),
        Column::new("electrical", tr("Electrical devices")),
        Column::new("status", tr("Status")),
    ];
    let mut table = Table::new(ui, "electrofluid", &cols);
    let el_texts: Vec<String> = rows.iter().map(|(tag, ..)| {
        fluid.links.get(tag.as_str()).map(|v| v.iter().map(|e| e.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    }).collect();
    let status_texts: Vec<&str> = rows.iter().map(|(tag, _, solenoids, _)| {
        let els = fluid.links.get(tag.as_str());
        let empty = els.is_none_or(Vec::is_empty);
        let missing = els.is_some_and(|v| v.iter().any(|e| !idx.devices.contains_key(e.as_str())));
        if *solenoids > 0 && empty {
            tr("Solenoid not linked")
        } else if missing {
            tr("Not in the schematic")
        } else if !empty {
            tr("Linked")
        } else {
            ""
        }
    }).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => rows.iter().take(500).map(|r| r.0.as_str()).collect(),
                1 => rows.iter().take(500).map(|r| r.1.as_str()).collect(),
                2 => el_texts.iter().take(500).map(String::as_str).collect(),
                _ => status_texts.iter().take(500).copied().collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, rows.iter().map(|r| r.0.as_str())),
            1 => table.fit_content(ui, col, rows.iter().map(|r| r.1.as_str())),
            2 => table.fit_content(ui, col, el_texts.iter().map(String::as_str)),
            _ => table.fit_content(ui, col, status_texts.iter().copied()),
        }
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => rows[i].0.as_str(),
                1 => rows[i].1.as_str(),
                2 => el_texts[i].as_str(),
                _ => status_texts[i],
            };
            sort.compare(cell(a), cell(b))
        });
    }
    let wrap = table.wrap();
    table.hold_order(ui, &mut order);
    table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        order.iter().map(|&i| {
            [rows[i].0.as_str(), rows[i].1.as_str(), "", status_texts[i]].iter().enumerate().fold(base_height, |h, (col, txt)| {
                let Some(&w) = widths.get(col) else { return h };
                h.max(wrapped_cell_height(ui, txt, &font, w))
            })
        }).collect()
    }, |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let (ref tag, ref function, solenoids, target) = rows[i];
        let menu = row_menu::begin(row_ui, ("electrofluid", tag));
        row.col(|ui| {
            if wrap {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            }
            if ui.link(tag).offered(tr("Show")).clicked() {
                *jump = Some(target);
            }
        });
        row.col(|ui| {
            let label = if wrap { egui::Label::new(function).wrap() } else { egui::Label::new(function).truncate() };
            ui.add(label).on_hover_text(function);
        });
        let mut els = fluid.links.get(tag.as_str()).cloned().unwrap_or_default();
        let before = els.clone();
        row.col(|ui| {
            let w = ui.available_width().max(40.0);
            tags_edit(ui, ("links", tag), &mut els, "-MB1", w);
        });
        if els != before {
            if els.is_empty() {
                fluid.links.remove(tag.as_str());
            } else {
                fluid.links.insert(tag.as_str().into(), els.clone());
            }
        }
        row.col(|ui| {
            let missing: Vec<&str> = els.iter().map(|e| e.as_str()).filter(|e| !idx.devices.contains_key(*e)).collect();
            if solenoids > 0 && els.is_empty() {
                ui.colored_label(crate::style::warning(), tr("Solenoid not linked"));
            } else if !missing.is_empty() {
                ui.colored_label(crate::style::warning(), tr("Not in the schematic"));
            } else if !els.is_empty() {
                ui.colored_label(crate::style::ok(), tr("Linked"));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    open_fluid(session, fluid);
}

#[allow(clippy::too_many_lines)]
pub fn loops_tab(session: &mut Session, ui: &mut egui::Ui, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>, action: &mut Option<Action>) {
    let idx = openecraft_core::index::Index::build(&session.prj);
    let loops = process::loops(&session.prj, &idx);
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("Loop")).clicked() {
                *action = Some(Action::AddLoop);
            }
            if icons::text_button(ui, Icon::Report, tr("PCT loop overview")).clicked() {
                *report = Some(ReportKind::PctLoops.into());
            }
            ui.weak(tr("Instruments in the P&ID carry function letters and loop number in their label (TIC 101); their device tag links them with the schematic."));
        });
    });
    let mut defined = session.prj.pct_loops.clone();
    let cols = [
        Column::new("loop", tr("PCT loop")),
        Column::new("description", tr("Description")),
        Column::new("range", tr("Range")),
        Column::new("further", tr("Further devices")),
        Column::new("functions", tr("Functions")),
        Column::new("devices", tr("Devices")),
        Column::new("status", tr("Status")),
        Column::new("actions", "").fixed(32.0),
    ];
    let mut table = Table::new(ui, "pctloops", &cols);
    let descs: Vec<String> = loops.iter().map(|l| defined.iter().find(|d| d.name == l.name).map(|d| d.description.clone()).unwrap_or_default()).collect();
    let ranges: Vec<String> = loops.iter().map(|l| defined.iter().find(|d| d.name == l.name).map(|d| d.range.clone()).unwrap_or_default()).collect();
    let furthers: Vec<String> = loops.iter().map(|l| defined.iter().find(|d| d.name == l.name).map(|d| d.devices.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default()).collect();
    let funcs_txt: Vec<String> = loops.iter().map(|l| if l.target.is_some() { l.functions.join(", ") } else { tr("not in the P&ID").to_string() }).collect();
    let devs_txt: Vec<String> = loops.iter().map(|l| l.devices.iter().map(|d| if l.missing.contains(d) { format!("{d}?") } else { d.clone() }).collect::<Vec<_>>().join(", ")).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => loops.iter().take(500).map(|l| l.name.as_str()).collect(),
                1 => descs.iter().take(500).map(String::as_str).collect(),
                2 => ranges.iter().take(500).map(String::as_str).collect(),
                3 => furthers.iter().take(500).map(String::as_str).collect(),
                4 => funcs_txt.iter().take(500).map(String::as_str).collect(),
                5 => devs_txt.iter().take(500).map(String::as_str).collect(),
                6 => loops.iter().take(500).map(|l| l.status.title()).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, loops.iter().map(|l| l.name.as_str())),
            1 => table.fit_content(ui, col, descs.iter().map(String::as_str)),
            2 => table.fit_content(ui, col, ranges.iter().map(String::as_str)),
            3 => table.fit_content(ui, col, furthers.iter().map(String::as_str)),
            4 => table.fit_content(ui, col, funcs_txt.iter().map(String::as_str)),
            5 => table.fit_content(ui, col, devs_txt.iter().map(String::as_str)),
            6 => table.fit_content(ui, col, loops.iter().map(|l| l.status.title())),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..loops.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => loops[i].name.as_str(),
                1 => descs[i].as_str(),
                2 => ranges[i].as_str(),
                3 => furthers[i].as_str(),
                4 => funcs_txt[i].as_str(),
                5 => devs_txt[i].as_str(),
                6 => loops[i].status.title(),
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
            [(4, funcs_txt[i].as_str()), (5, devs_txt[i].as_str()), (6, loops[i].status.title())].into_iter().fold(base_height, |h, (col, txt)| {
                let Some(&w) = widths.get(col) else { return h };
                h.max(wrapped_cell_height(ui, txt, &font, w))
            })
        }).collect()
    }, |_, _| {}, |row_ui, mut row| {
        let idx_l = order[row.index()];
        let l = &loops[idx_l];
        let menu = row_menu::begin(row_ui, ("loop", &l.name));
        let def_pos = defined.iter().position(|d| d.name == l.name);
        match def_pos {
            Some(i) => {
                let d = &mut defined[i];
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut d.description, w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut d.range).desired_width(w));
                    });
                });
                row.col(|ui| {
                    let w = ui.available_width().max(40.0);
                    tags_edit(ui, ("ldevices", i), &mut d.devices, "-KF101", w);
                });
            }
            None => {
                row.col(|ui| {
                    ui.add(egui::Label::new(&l.name).truncate()).on_hover_text(&l.name);
                });
                row.col(|ui| {
                    if ui.button(tr("Add to the pre-planning")).offered(tr("Add to the pre-planning")).clicked() {
                        *action = Some(Action::DefineLoop(l.name.clone()));
                    }
                });
                row.col(|_| {});
                row.col(|_| {});
            }
        }
        row.col(|ui| {
            if wrap {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            }
            if l.target.is_some() && ui.link(&funcs_txt[idx_l]).on_hover_text(&funcs_txt[idx_l]).offered(tr("Show")).clicked() {
                *jump = l.target;
            } else if l.target.is_none() {
                ui.weak(tr("not in the P&ID"));
            }
        });
        row.col(|ui| {
            let label = if wrap { egui::Label::new(&devs_txt[idx_l]).wrap() } else { egui::Label::new(&devs_txt[idx_l]).truncate() };
            ui.add(label).on_hover_text(tr("? = not in the schematic yet"));
        });
        row.col(|ui| {
            let text = RichText::new(l.status.title()).color(status_color(l.status));
            let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
            ui.add(label).on_hover_text(l.status.title());
        });
        row.col(|ui| {
            if l.defined && icons::button(ui, Icon::Delete, tr("Delete loop")).clicked() {
                *action = Some(Action::RemoveLoop(l.name.clone()));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    open_loops(session, defined);
}

/// Properties of a wire of a fluid net (hose / pipe); they apply to the whole hose.
pub fn hose_properties(session: &mut Session, ui: &mut egui::Ui, id: u64) {
    let Some(net) = session.analysis.open.net_of_wire(id).cloned() else { return };
    let (medium, size, color, length) = openecraft_core::fluid::props_of(&session.prj, &net);
    ui.label(RichText::new(tr_fmt!("Hose / pipe {}", net.name)).strong());
    let hoses: Vec<fluid::Hose> = session.analysis.routing.hoses(&session.prj, &session.analysis.open).into_iter().filter(|h| h.net == net.name).collect();
    if !hoses.is_empty() {
        let lines: Vec<String> = hoses.iter().map(|h| format!("{} – {}", h.from, h.to)).collect();
        ui.label(RichText::new(lines.join("\n")).monospace());
    }
    if let Some(line) = fluid::fluid_nets(&session.prj, &session.analysis.open).into_iter().find(|n| n.net == net.name).map(|n| n.line) {
        ui.weak(line.title());
    }
    ui.separator();
    let number_now = openecraft_core::wirenum::number_of(&session.prj, &net);
    let mut number = None;
    let first = openecraft_core::wirenum::wires_of(&session.prj, &net).first().map(|w| (w.medium, w.cross_section.clone(), w.color.clone(), w.length));
    let (mut m, mut s, mut c, mut l) = first.clone().unwrap_or((None, String::new(), String::new(), 0.0));
    let config_now = fluid::config_of(&session.prj, &net);
    let mut cfg = config_now.clone();
    let defaults = session.prj.fluid.clone();
    egui::Grid::new("hoseprops").num_columns(2).show(ui, |ui| {
        ui.label(tr("Hose number"));
        number = typed_text(ui, "hnumber", &number_now, trimmed, tr("not numbered"), 90.0).1;
        ui.end_row();
        ui.label(tr("Type"));
        egui::ComboBox::from_id_salt("hline").selected_text(cfg.line.title()).show_ui(ui, |ui| {
            for t in LineType::ALL {
                ui.selectable_value(&mut cfg.line, t, t.title());
            }
        });
        ui.end_row();
        ui.label(tr("Medium"));
        medium_combo(ui, "hmedium", &mut m, defaults.medium);
        ui.end_row();
        ui.label(tr("Nominal size"));
        let (r, typed) = typed_text(ui, "hsize", &s, trimmed, &defaults.size, 90.0);
        r.on_hover_text(tr("Outer diameter (e.g. 8 mm) or DN"));
        s = typed.map_or(s.clone(), |t| trimmed(&t));
        ui.end_row();
        ui.label(tr("Colour"));
        c = typed_text(ui, "hcolor", &c, trimmed, &defaults.color, 90.0).1.map_or(c.clone(), |t| trimmed(&t));
        ui.end_row();
        ui.label(tr("Length"));
        ui.add(egui::DragValue::new(&mut l).speed(0.05).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" m"));
        ui.end_row();
        ui.label(tr("Part"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut cfg.part, 110.0)).on_hover_text(tr("Hose / tube / pipe, sold by the metre"));
        ui.end_row();
        ui.label(tr("Fitting at the start"));
        ui.add(egui::TextEdit::singleline(&mut cfg.fitting_a).hint_text("QS-1/8-8").desired_width(110.0));
        ui.end_row();
        ui.label(tr("Fitting at the end"));
        ui.add(egui::TextEdit::singleline(&mut cfg.fitting_b).hint_text("QS-1/8-8").desired_width(110.0));
        ui.end_row();
        ui.label(tr("Max. pressure"));
        ui.add(egui::DragValue::new(&mut cfg.pressure).speed(0.5).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" bar"));
        ui.end_row();
        ui.label(tr("Min. bend radius"));
        ui.add(egui::DragValue::new(&mut cfg.bend_radius).speed(1.0).range(0.0..=5000.0).clamp_existing_to_range(false).suffix(" mm"));
        ui.end_row();
    });
    ui.weak(tr_fmt!("Resulting: {} · {} · {} · {} m", medium.title(), size, color, format!("{length:.2}")));
    for h in &hoses {
        if let Some(r) = &h.routed {
            ui.weak(tr_fmt!("Routed in {}: {} m, {} bends", r.enclosure, format!("{:.2}", r.length), r.bends));
        }
    }
    let props = (first != Some((m, s.clone(), c.clone(), l)) || cfg != config_now).then(|| HoseProps { medium: m, size: s, color: c, length: l, hose: (!cfg.is_default()).then_some(cfg) });
    let number = number.filter(|n| n.trim() != number_now);
    if props.is_none() && number.is_none() {
        return;
    }
    // The hose and its number as one change, open while the user types or drags.
    _ = super::open_copy(session, |prj| {
        edit_hose(prj, &net, props.as_ref(), number.as_deref());
        Ok(())
    });
}
