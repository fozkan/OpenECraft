//! PLC hardware window: stations with racks and modules, bus systems with the port
//! connections and a topology view, device descriptions, automatic configuration and
//! the exchange with PLC programming systems (AutomationML, IEC 61131-3).

use crate::io::Purpose;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_aml::aml;
use openecraft_core::engine::{self, FieldValue, Op, Origin, TypedOp};
use openecraft_core::model::{ByDevice, PlcCard, Project};
use openecraft_core::plc;
use openecraft_core::plc_hw::{self, BusKind, BusSystem, Hardware, HardwareExt, PortRef, Scheme, Station, StationKind};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use egui::{pos2, vec2, Align2, Color32, RichText, Stroke};
use serde_json::json;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stations,
    Bus,
    Descriptions,
    /// The functions by drive (E-10-008).
    Drives,
}

#[derive(Default)]
pub struct PlcUi {
    pub open: bool,
    pub tab: Tab,
    pub station: String,
    pub rename: String,
    pub new_a: PortRef,
    pub new_b: PortRef,
    pub new_cable: String,
    /// The device and the designation of a new bus port.
    pub port_device: String,
    pub port_name: String,
    /// The automatic configuration creates no bus cables.
    pub no_cables: bool,
}

pub enum Action {
    Auto,
    ExportAml,
    ImportAml,
    ExportIec,
    ImportDescriptions,
    AddStation,
    RemoveStation(String),
    Rename(String, String),
    Scheme(usize, Scheme),
    AddCard(String),
    Card(String, Box<PlcCard>),
    /// A rack with the next free number for the station.
    AddRack(String),
    /// The station and the number of a rack to remove.
    RemoveRack(String, String),
    AddNetwork,
    RemoveNetwork(String),
    /// A bus port for a device that is no station: its tag and the designation.
    AddPort(String, String),
    /// The ID of a bus port to remove.
    RemovePort(u64),
    Connect,
    Disconnect(usize),
    CreateCables,
}

/// A choice of the racks of the station `st` for a card: its rack's ID in `rack` (0: none).
pub fn rack_combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, rack: &mut u64, st: &Station) {
    let shown = st.racks.iter().find(|r| r.id == *rack).map_or("–", |r| r.number.as_str());
    egui::ComboBox::from_id_salt(id).width(50.0).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(rack, 0, "–");
        for r in &st.racks {
            ui.selectable_value(rack, r.id, &r.number);
        }
    });
}

pub fn combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut String, options: &[String], width: f32) {
    egui::ComboBox::from_id_salt(id).width(width).selected_text(value.as_str()).show_ui(ui, |ui| {
        ui.selectable_value(value, String::new(), "–");
        for o in options {
            ui.selectable_value(value, o.clone(), o);
        }
    });
}

/// The op that sets the PLC hardware of the project, now `before`, to `after`.
pub fn plc_op(before: &Hardware, after: Hardware) -> TypedOp {
    TypedOp::set_field(FieldValue::plc(before.clone()), FieldValue::plc(after))
}

/// The settings `data` of the card `card` instead of the project's (`plc::set_card`: a new start byte, or a new slot
/// for Rockwell addresses, readdresses the card), as an edit that stays open while the user drags or types in a field
/// of the row: one undo step at the commit after the gesture. The command `set_plc_card` is not used for it: it
/// would make one step per frame of a drag.
pub fn open_card(session: &mut Session, card: &str, data: PlcCard) -> Result<(), String> {
    let prj: &Project = &session.prj;
    let old = prj.plc_cards.get(card).cloned().unwrap_or_default();
    // The scheme of the station the card is in afterwards, as `plc::set_card` asks it.
    let rockwell = prj.plc.station_by_id(data.station).is_some_and(|s| s.scheme == Scheme::Rockwell);
    let moved = (old.start_byte, old.output_byte) != (data.start_byte, data.output_byte) || (rockwell && old.slot != data.slot);
    if !moved {
        // Nothing is readdressed: only the card settings change, made from the project's own field.
        let mut cards = prj.plc_cards.clone();
        cards.insert(card.into(), data);
        if cards == prj.plc_cards {
            return Ok(());
        }
        let op = TypedOp::set_field(FieldValue::plc_cards(prj.plc_cards.clone()), FieldValue::plc_cards(cards));
        return session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string());
    }
    let mut next = prj.clone();
    openecraft_core::plc::set_card(&mut next, card, data);
    let ops = engine::diff(prj, &next);
    if ops.is_empty() {
        return Ok(());
    }
    session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
}

/// What the window does after the PLC hardware pane.
#[derive(Default)]
pub struct PlcOut {
    /// Messages of what was done, and why something was refused.
    pub told: Vec<Result<String, String>>,
    /// A file to export: its name, the kind of file and the text.
    pub export: Option<(String, (&'static str, &'static str), String)>,
    /// A file to choose and import.
    pub open: Option<Purpose>,
}

/// A box of the topology: a station, or a device with bus ports of its own.
struct BusBox {
    name: String,
    sub: String,
    controller: bool,
    /// The ports in order with the names shown.
    ports: Vec<(PortRef, String)>,
}

impl BusBox {
    fn station(prj: &openecraft_core::model::Project, st: &Station) -> BusBox {
        BusBox {
            name: st.name.clone(),
            sub: [st.tag.as_str(), st.address.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  "),
            controller: st.kind == StationKind::Controller,
            ports: plc_hw::ports(prj, st).into_iter().map(|p| (PortRef::new(st.id, &p.name), p.name)).collect(),
        }
    }

    /// The devices with ports on the bus systems `on` takes, a box each.
    fn devices(hw: &Hardware, on: &dyn Fn(u64) -> bool) -> Vec<BusBox> {
        let mut boxes: Vec<BusBox> = Vec::new();
        for p in hw.ports.iter().filter(|p| on(p.bus)) {
            let i = boxes.iter().position(|b| p.device == b.name.as_str()).unwrap_or_else(|| {
                boxes.push(BusBox { name: p.device.to_string(), sub: p.address.clone(), controller: false, ports: Vec::new() });
                boxes.len() - 1
            });
            boxes[i].ports.push((PortRef::of_device(p.id), p.name.clone()));
        }
        boxes
    }
}

/// The PLC hardware pane.
pub fn plc_hw_pane(session: &mut Session, plugins: &Plugins, state: &mut PlcUi, ui: &mut egui::Ui) -> PlcOut {
    let mut out = PlcOut::default();
    let mut actions = Vec::new();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if icons::text_button(ui, Icon::Settings, tr("Automatic configuration")).on_hover_text(tr("Stations for CPUs and bus couplers, bus systems, slots, start addresses, point addresses, IP addresses and a line topology")).clicked() {
                    actions.push(Action::Auto);
                }
                let mut cables = !state.no_cables;
                ui.checkbox(&mut cables, tr("with bus cables"));
                state.no_cables = !cables;
                ui.separator();
                if icons::text_button(ui, Icon::Download, tr("Export AutomationML…")).on_hover_text(tr("Hardware configuration and PLC tags for TIA Portal and other PLC tools")).clicked() {
                    actions.push(Action::ExportAml);
                }
                if icons::text_button(ui, Icon::Upload, tr("Import AutomationML…")).on_hover_text(tr("Stations, modules, addresses, subnets and tag comments from a PLC tool")).clicked() {
                    actions.push(Action::ImportAml);
                }
                if icons::text_button(ui, Icon::Download, tr("Export IEC 61131-3 variables…")).on_hover_text(tr("Global variable list with direct addresses for CODESYS, TwinCAT and others")).clicked() {
                    actions.push(Action::ExportIec);
                }
            });
        });
        openecraft_ui::ui_kit::segmented_tabs(
            ui,
            "plc_hw_tabs",
            &[
                (Tab::Stations, tr("Stations and racks")),
                (Tab::Bus, tr("Bus topology")),
                (Tab::Descriptions, tr("Device descriptions")),
                (Tab::Drives, tr("Drives")),
            ],
            &mut state.tab,
        );
        ui.add_space(6.0);
        let problems = plc_hw::problems(&session.prj);
        if !problems.is_empty() {
            let max_h = (22.0 * problems.len().min(4) as f32).max(28.0);
            egui::Panel::bottom("plc_problems_footer").frame(egui::Frame::NONE).show(ui, |ui| {
                ui.add_space(4.0);
                openecraft_ui::ui_kit::card(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("plcproblems").max_height(max_h).show(ui, |ui| {
                        let warn = ui.visuals().warn_fg_color;
                        for p in &problems {
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                                icons::paint(ui.painter(), rect, Icon::Warning, warn);
                                ui.colored_label(warn, p.message());
                            });
                        }
                    });
                });
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("plc_hw_body").auto_shrink([false, false]).show(ui, |ui| match state.tab {
                Tab::Stations => plc_stations(session, state, ui, &mut actions),
                Tab::Bus => plc_bus(session, state, ui, &mut actions),
                Tab::Descriptions => plc_descriptions(&session.prj, ui, &mut actions),
                Tab::Drives => plc_drives(&session.prj, ui),
            });
        });
    });
    for a in actions {
        plc_action(session, plugins, state, a, &mut out);
    }
    out
}

#[allow(clippy::too_many_lines)]
fn plc_stations(session: &mut Session, state: &mut PlcUi, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let names: Vec<String> = session.prj.plc.stations.iter().map(|s| s.name.clone()).collect();
    if !names.contains(&state.station) {
        state.station = names.first().cloned().unwrap_or_default();
        state.rename = state.station.clone();
    }
    let unassigned: Vec<String> = plc::cards(&session.prj).into_iter().filter(|c| plc_hw::station_of(&session.prj, c).is_none()).collect();
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Station"));
            for n in &names {
                if ui.selectable_label(*n == state.station, n).clicked() {
                    state.station = n.clone();
                    state.rename = n.clone();
                }
            }
            if icons::text_button(ui, Icon::Plus, tr("Station")).clicked() {
                actions.push(Action::AddStation);
            }
        });
        if !unassigned.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.weak(tr_fmt!("Cards without station: {}", unassigned.join(", ")));
            });
        }
        let Some(si) = session.prj.plc.stations.iter().position(|s| s.name == state.station) else {
            ui.weak(tr("No stations: add one or use the automatic configuration."));
            return;
        };
        let descs = plc_hw::descriptions(&session.prj);
        let heads: Vec<String> = descs.iter().filter(|d| d.kind.head()).map(|d| d.id.clone()).collect();
        let networks: Vec<String> = session.prj.plc.networks.iter().map(|n| n.name.clone()).collect();
        let controllers: Vec<String> = session.prj.plc.stations.iter().filter(|s| s.kind == StationKind::Controller).map(|s| s.name.clone()).collect();
        let mut st = session.prj.plc.stations[si].clone();
        let old_scheme = st.scheme;
        openecraft_ui::ui_kit::hairline(ui);
        egui::ScrollArea::horizontal().id_salt("plcstation_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("plcstation").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label(tr("Name"));
                ui.horizontal(|ui| {
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut state.rename, 120.0));
                    let new = state.rename.trim().to_string();
                    if ui.add_enabled(!new.is_empty() && new != st.name && !names.contains(&new), egui::Button::new(tr("Rename"))).clicked() {
                        actions.push(Action::Rename(st.name.clone(), new));
                    }
                });
                ui.label(tr("Type"));
                egui::ComboBox::from_id_salt("plckind").selected_text(st.kind.title()).show_ui(ui, |ui| {
                    for k in StationKind::ALL {
                        ui.selectable_value(&mut st.kind, k, k.title());
                    }
                });
                ui.end_row();
                ui.label(tr("Device tag"));
                let mut tag = st.tag.to_string();
                if ui.add(openecraft_ui::ui_kit::text_field(ui, &mut tag, 120.0)).changed() {
                    st.tag.set(tag);
                }
                ui.label(tr("Head (CPU / coupler)"));
                combo(ui, "plchead", &mut st.device, &heads, 200.0);
                ui.end_row();
                ui.label(tr("Address scheme"));
                egui::ComboBox::from_id_salt("plcscheme").selected_text(st.scheme.title()).show_ui(ui, |ui| {
                    for k in Scheme::ALL {
                        ui.selectable_value(&mut st.scheme, k, k.title());
                    }
                });
                ui.label(tr("Bus system"));
                let mut net = session.prj.plc.bus_name(st.bus).to_string();
                combo(ui, "plcnet", &mut net, &networks, 140.0);
                if net != session.prj.plc.bus_name(st.bus) {
                    st.bus = session.prj.plc.bus_id(&net);
                    st.network_name.clear();
                }
                ui.end_row();
                ui.label(tr("IP / bus address"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.address, 120.0));
                ui.label(tr("Device number"));
                ui.add(egui::DragValue::new(&mut st.device_number).range(0..=9999).clamp_existing_to_range(false));
                ui.end_row();
                if st.kind != StationKind::Controller {
                    ui.label(tr("Controller"));
                    let mut ctrl = session.prj.plc.controller_name(&st).to_string();
                    combo(ui, "plcctrl", &mut ctrl, &controllers, 120.0);
                    if ctrl != session.prj.plc.controller_name(&st) {
                        st.controller = session.prj.plc.station_id(&ctrl);
                        st.controller_name.clear();
                    }
                } else {
                    ui.label("");
                    ui.label("");
                }
                ui.label(tr("Comment"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.comment, 200.0));
                ui.end_row();
            });
        });
        if let Some(d) = plc_hw::station_description(&session.prj, &st) {
            ui.weak(tr_fmt!("{}: {} slots, ports {}", d.title(), d.slots, d.ports.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")));
        }
        openecraft_ui::ui_kit::hairline(ui);
        egui::Grid::new("plcracks").striped(true).num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Rack"), tr("Slots"), tr("Part number"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for r in &mut st.racks {
                ui.label(&r.number);
                ui.add(egui::DragValue::new(&mut r.slots).range(0..=999).clamp_existing_to_range(false)).on_hover_text(tr("Number of slots (0: no limit)"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut r.part, 160.0));
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    actions.push(Action::RemoveRack(st.name.clone(), r.number.clone()));
                }
                ui.end_row();
            }
        });
        if icons::text_button(ui, Icon::Plus, tr("Rack")).clicked() {
            actions.push(Action::AddRack(st.name.clone()));
        }
        if st != session.prj.plc.stations[si] {
            if st.scheme != old_scheme {
                actions.push(Action::Scheme(si, st.scheme));
                st.scheme = old_scheme;
            }
            let mut hw = session.prj.plc.clone();
            hw.stations[si] = st.clone();
            plc_open_edit(session, hw);
        }
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Delete, tr("Remove station")).clicked() {
                actions.push(Action::RemoveStation(st.name.clone()));
            }
            if !unassigned.is_empty() {
                let mut add = String::new();
                ui.label(tr("Plug in card"));
                combo(ui, "plcaddcard", &mut add, &unassigned, 100.0);
                if !add.is_empty() {
                    actions.push(Action::AddCard(add));
                }
            }
        });
    });
    let Some(si) = session.prj.plc.stations.iter().position(|s| s.name == state.station) else {
        return;
    };
    let st = session.prj.plc.stations[si].clone();
    let station = st.id;
    let descs = plc_hw::descriptions(&session.prj);
    let modules_desc: Vec<String> = descs.iter().filter(|d| !d.kind.head()).map(|d| d.id.clone()).collect();
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        let modules = plc_hw::modules(&session.prj, station);
        if modules.is_empty() {
            ui.weak(tr("No modules: plug in PLC cards of the schematic."));
            return;
        }
        egui::ScrollArea::horizontal().id_salt("plcmodules_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("plcmodules").striped(true).num_columns(9).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in [tr("Rack"), tr("Slot"), tr("Card"), tr("Device description"), tr("Inputs"), tr("Outputs"), tr("Input bytes"), tr("Output bytes"), ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for m in &modules {
                    let mut data = session.prj.plc_cards.get(&m.card).cloned().unwrap_or_default();
                    let before = data.clone();
                    let mut slot = m.slot;
                    rack_combo(ui, ("plcrack", &m.card), &mut data.rack, &st);
                    if data.rack != before.rack {
                        data.rack_number.clear();
                        // Its place in the table of the rack it left.
                        data.sort_key.clear();
                    }
                    ui.add(egui::DragValue::new(&mut slot).range(0..=999).clamp_existing_to_range(false));
                    data.slot = slot.to_string();
                    ui.label(RichText::new(&m.card).monospace());
                    let current = m.description.as_ref().map(|d| d.title()).unwrap_or_else(|| "–".into());
                    egui::ComboBox::from_id_salt(("plcmoddesc", &m.card)).width(220.0).selected_text(current).show_ui(ui, |ui| {
                        ui.selectable_value(&mut data.device, String::new(), tr("from the parts"));
                        for id in &modules_desc {
                            let title = descs.iter().find(|d| &d.id == id).map(|d| d.title()).unwrap_or_default();
                            ui.selectable_value(&mut data.device, id.clone(), title);
                        }
                    });
                    let cap = |used: u32, n: Option<u32>| match n {
                        Some(n) => format!("{used} / {n}"),
                        None => used.to_string(),
                    };
                    ui.label(cap(m.inputs_used, m.description.as_ref().map(|d| d.inputs)));
                    ui.label(cap(m.outputs_used, m.description.as_ref().map(|d| d.outputs)));
                    let range = |start: u32, bytes: u32| if bytes == 0 { "–".to_string() } else { format!("{start} … {}", start + bytes - 1) };
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut data.start_byte).range(0..=65535).clamp_existing_to_range(false));
                        ui.weak(range(m.input_start, m.input_bytes));
                    });
                    ui.horizontal(|ui| {
                        let mut out = data.output_byte.unwrap_or(data.start_byte);
                        ui.add(egui::DragValue::new(&mut out).range(0..=65535).clamp_existing_to_range(false));
                        data.output_byte = (out != data.start_byte).then_some(out);
                        ui.weak(range(m.output_start, m.output_bytes));
                    });
                    if icons::button(ui, Icon::Close, tr("Remove from the station")).clicked() {
                        session.prj.plc.leave_station(&mut data);
                    }
                    if data != before {
                        actions.push(Action::Card(m.card.clone(), Box::new(data)));
                    }
                    ui.end_row();
                }
            });
        });
    });
}

fn plc_bus(session: &mut Session, state: &mut PlcUi, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header_with(ui, tr("Bus systems"), |ui| {
            if icons::text_button(ui, Icon::Plus, tr("Bus system")).clicked() {
                actions.push(Action::AddNetwork);
            }
        });
        let mut nets = session.prj.plc.networks.clone();
        egui::ScrollArea::horizontal().id_salt("plcnets_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("plcnets").striped(true).num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in [tr("Bus system"), tr("Type"), tr("Subnet"), ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for (i, n) in nets.iter_mut().enumerate() {
                    ui.label(&n.name);
                    egui::ComboBox::from_id_salt(("plcnetkind", i)).selected_text(n.kind.title()).show_ui(ui, |ui| {
                        for k in BusKind::ALL {
                            ui.selectable_value(&mut n.kind, k, k.title());
                        }
                    });
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut n.subnet, 120.0).hint_text(tr("Subnet")));
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        actions.push(Action::RemoveNetwork(n.name.clone()));
                    }
                    ui.end_row();
                }
            });
        });
        if nets != session.prj.plc.networks {
            let hw = Hardware { networks: nets, ..session.prj.plc.clone() };
            plc_open_edit(session, hw);
        }
    });
    ui.add_space(6.0);
    plc_device_ports(session, state, ui, actions);
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        let open = session.prj.plc.connections.iter().filter(|c| c.cable.is_empty()).count();
        openecraft_ui::ui_kit::card_header_with(ui, tr("Connections"), |ui| {
            if ui.add_enabled_ui(open > 0, |ui| icons::text_button(ui, Icon::Plus, tr("Create bus cables"))).inner.on_hover_text(tr("A cable of the bus type for every connection without cable")).clicked() {
                actions.push(Action::CreateCables);
            }
        });
        let mut stations: Vec<String> = session.prj.plc.stations.iter().map(|s| s.name.clone()).collect();
        for p in &session.prj.plc.ports {
            if !stations.iter().any(|s| p.device == s.as_str()) {
                stations.push(p.device.to_string());
            }
        }
        let cables: Vec<String> = session.prj.cables.iter().map(|c| c.tag.clone()).collect();
        let ports_of = |name: &str| -> Vec<String> {
            match session.prj.plc.station(name) {
                Some(st) => plc_hw::ports(&session.prj, st).into_iter().map(|p| p.name).collect(),
                None => session.prj.plc.ports.iter().filter(|p| p.device == name).map(|p| p.name.clone()).collect(),
            }
        };
        egui::ScrollArea::horizontal().id_salt("plcconns_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("plcconns").striped(true).num_columns(6).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in [tr("Bus system"), tr("Port A"), tr("Port B"), tr("Cable"), tr("Type"), ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for (i, c) in session.prj.plc.connections.iter().enumerate() {
                    ui.label(session.prj.plc.bus_name(c.bus));
                    ui.label(session.prj.plc.port_text(&c.a));
                    ui.label(session.prj.plc.port_text(&c.b));
                    ui.label(c.cable.as_str());
                    match session.prj.cable(&c.cable) {
                        Some(cable) => ui.label(&cable.cable_type),
                        None if c.cable.is_empty() => ui.label(""),
                        None => ui.colored_label(ui.visuals().warn_fg_color, tr("missing")),
                    };
                    if icons::button(ui, Icon::Close, tr("Remove")).clicked() {
                        actions.push(Action::Disconnect(i));
                    }
                    ui.end_row();
                }
                ui.label("");
                // The new ports name their stations until they are connected.
                let (pa, pb) = (ports_of(&state.new_a.station_name), ports_of(&state.new_b.station_name));
                for (id, p, ports) in [("plcna", &mut state.new_a, &pa), ("plcnb", &mut state.new_b, &pb)] {
                    ui.horizontal(|ui| {
                        combo(ui, (id, 0), &mut p.station_name, &stations, 90.0);
                        combo(ui, (id, 1), &mut p.port, ports, 70.0);
                    });
                }
                combo(ui, "plcncable", &mut state.new_cable, &cables, 70.0);
                ui.label("");
                let ok = [&state.new_a, &state.new_b].iter().all(|p| !p.station_name.is_empty() && !p.port.is_empty());
                if ui.add_enabled(ok, egui::Button::new(tr("Connect"))).clicked() {
                    actions.push(Action::Connect);
                }
                ui.end_row();
            });
        });
    });
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("plctopo_scroll").auto_shrink([false, true]).show(ui, |ui| {
            plc_topology(&session.prj, ui);
        });
    });
}

/// The functions by drive, with their device types (E-10-008).
fn plc_drives(prj: &Project, ui: &mut egui::Ui) {
    let drives = plc_hw::drives(prj);
    openecraft_ui::ui_kit::card(ui, |ui| {
        if drives.is_empty() {
            ui.weak(tr("No drives: a function joins one with a drive name in its properties."));
            return;
        }
        egui::Grid::new("plcdrives").striped(true).num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Drive"), tr("Function"), tr("Drive: device type"), tr("Page")] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            let mut last = "";
            for f in &drives {
                ui.label(if f.drive == last { "" } else { f.drive.as_str() });
                last = &f.drive;
                ui.label(&f.tag);
                ui.label(&f.device_type);
                ui.label(&prj.pages[f.page].name);
                ui.end_row();
            }
        });
    });
}

/// The bus ports of devices that are no stations, with a line for a new one.
fn plc_device_ports(session: &mut Session, state: &mut PlcUi, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header_with(ui, tr("Bus ports of other devices"), |ui| {
            ui.weak(tr("Drives, valve terminals and converters on a bus that are no station"));
        });
        let mut hw = session.prj.plc.clone();
        let nets: Vec<(u64, String, BusKind)> = hw.networks.iter().map(|n| (n.id, n.name.clone(), n.kind)).collect();
        egui::ScrollArea::horizontal().id_salt("plcports_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("plcports").striped(true).num_columns(6).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in [tr("Device"), tr("Port"), tr("Type"), tr("Bus system"), tr("Address"), ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for p in &mut hw.ports {
                    ui.label(p.device.as_str());
                    ui.label(&p.name);
                    egui::ComboBox::from_id_salt(("plcportkind", p.id)).selected_text(p.kind.title()).show_ui(ui, |ui| {
                        for k in BusKind::ALL {
                            ui.selectable_value(&mut p.kind, k, k.title());
                        }
                    });
                    let before = p.bus;
                    let shown = nets.iter().find(|n| n.0 == p.bus).map_or(if p.network_name.is_empty() { "–" } else { p.network_name.as_str() }, |n| n.1.as_str()).to_string();
                    egui::ComboBox::from_id_salt(("plcportbus", p.id)).selected_text(shown).show_ui(ui, |ui| {
                        ui.selectable_value(&mut p.bus, 0, "–");
                        for (id, name, _) in &nets {
                            ui.selectable_value(&mut p.bus, *id, name);
                        }
                    });
                    if p.bus != before {
                        p.network_name.clear();
                        p.kind = nets.iter().find(|n| n.0 == p.bus).map_or(p.kind, |n| n.2);
                    }
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut p.address, 120.0));
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        actions.push(Action::RemovePort(p.id));
                    }
                    ui.end_row();
                }
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut state.port_device, 90.0).hint_text("-T1"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut state.port_name, 70.0).hint_text("X1 P1"));
                let (tag, name) = (state.port_device.trim(), state.port_name.trim());
                if ui.add_enabled(!tag.is_empty() && !name.is_empty(), egui::Button::new(tr("Add"))).clicked() {
                    actions.push(Action::AddPort(tag.to_string(), name.to_string()));
                }
                ui.end_row();
            });
        });
        if hw != session.prj.plc {
            plc_open_edit(session, hw);
        }
    });
}

/// Stations and devices of each bus system side by side with their ports and cables.
fn plc_topology(prj: &Project, ui: &mut egui::Ui) {
    let hw = &prj.plc;
    let (box_w, box_h, gap, row_h) = (130.0, 54.0, 50.0, 110.0);
    let on_bus = |on: &dyn Fn(u64) -> bool| -> Vec<BusBox> {
        let stations = hw.stations.iter().filter(|s| on(s.bus)).map(|s| BusBox::station(prj, s));
        stations.chain(BusBox::devices(hw, on)).collect()
    };
    let mut rows: Vec<(String, Vec<BusBox>)> = hw.networks.iter().map(|n| (format!("{} ({})", n.name, n.kind.title()), on_bus(&|bus| bus == n.id))).collect();
    let loose = on_bus(&|bus| hw.bus(bus).is_none());
    if !loose.is_empty() {
        rows.push((tr("Without bus system").to_string(), loose));
    }
    if rows.is_empty() {
        ui.weak(tr("No bus systems."));
        return;
    }
    let width = rows.iter().map(|r| r.1.len()).max().unwrap_or(1).max(1) as f32 * (box_w + gap) + 20.0;
    let (resp, painter) = ui.allocate_painter(vec2(width.max(ui.available_width()), rows.len() as f32 * row_h + 10.0), egui::Sense::hover());
    let v = ui.visuals();
    let (fg, weak, accent) = (v.text_color(), v.weak_text_color(), v.selection.bg_fill);
    let font = egui::FontId::proportional(12.0);
    let small = egui::FontId::proportional(10.0);
    let mut port_pos: std::collections::HashMap<PortRef, egui::Pos2> = Default::default();
    for (r, (title, boxes)) in rows.iter().enumerate() {
        let y0 = resp.rect.top() + r as f32 * row_h + 4.0;
        painter.text(pos2(resp.rect.left() + 4.0, y0), Align2::LEFT_TOP, title, font.clone(), weak);
        for (i, b) in boxes.iter().enumerate() {
            let rect = egui::Rect::from_min_size(pos2(resp.rect.left() + 10.0 + i as f32 * (box_w + gap), y0 + 22.0), vec2(box_w, box_h));
            let fill = if b.controller { accent.gamma_multiply(0.5) } else { Color32::TRANSPARENT };
            painter.rect(rect, 4.0, fill, Stroke::new(1.0, fg), egui::StrokeKind::Inside);
            painter.text(rect.center_top() + vec2(0.0, 4.0), Align2::CENTER_TOP, &b.name, font.clone(), fg);
            painter.text(rect.center_top() + vec2(0.0, 20.0), Align2::CENTER_TOP, &b.sub, small.clone(), weak);
            for (k, (port, name)) in b.ports.iter().enumerate() {
                let x = rect.left() + (k as f32 + 0.5) * box_w / b.ports.len() as f32;
                let pt = pos2(x, rect.bottom());
                painter.circle_filled(pt, 3.0, fg);
                painter.text(pt + vec2(0.0, -3.0), Align2::CENTER_BOTTOM, name, small.clone(), weak);
                port_pos.insert(port.clone(), pt);
            }
        }
    }
    for c in &hw.connections {
        let (Some(a), Some(b)) = (port_pos.get(&c.a), port_pos.get(&c.b)) else { continue };
        let dip = a.y.max(b.y) + 14.0;
        let pts = vec![*a, pos2(a.x, dip), pos2(b.x, dip), *b];
        painter.add(egui::Shape::line(pts, Stroke::new(2.0, accent)));
        if !c.cable.is_empty() {
            painter.text(pos2((a.x + b.x) / 2.0, dip + 2.0), Align2::CENTER_TOP, &c.cable, small.clone(), fg);
        }
    }
}

fn plc_descriptions(prj: &Project, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Upload, tr("Import GSDML / ESI…")).on_hover_text(tr("Device descriptions of PROFINET (GSDML) and EtherCAT (ESI) devices")).clicked() {
                actions.push(Action::ImportDescriptions);
            }
            ui.weak(tr("Parts of the product group PLC give descriptions as well (technical data: Inputs, Outputs, Slots, Bus, Ports)."));
        });
        egui::ScrollArea::horizontal().id_salt("plcdescs_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("plcdescs").striped(true).num_columns(8).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in [tr("Name"), tr("Type"), tr("Order number"), tr("Inputs"), tr("Outputs"), tr("Slots"), tr("Ports"), tr("Source")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for d in plc_hw::descriptions(prj) {
                    ui.label(d.title());
                    ui.label(d.kind.title());
                    ui.label(&d.order_number);
                    ui.label(format!("{} ({} B)", d.inputs, d.input_bytes));
                    ui.label(format!("{} ({} B)", d.outputs, d.output_bytes));
                    ui.label(if d.slots > 0 { d.slots.to_string() } else { String::new() });
                    ui.label(d.ports.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "));
                    ui.label(if d.source.is_empty() { tr("built-in") } else { d.source.as_str() });
                    ui.end_row();
                }
            });
        });
    });
}

/// The hardware `hw` instead of the project's, as an edit that stays open while the user types
/// or drags: one undo step at the commit after the gesture.
pub fn plc_open_edit(session: &mut Session, mut hw: Hardware) {
    // A bus system named as a station or connection of an older file names it takes them.
    hw.resolve_own_names();
    if hw != session.prj.plc {
        // Made from the project's own hardware: the op fits.
        _ = session.apply_ops(vec![Op::Typed(plc_op(&session.prj.plc, hw))]);
    }
}

/// Runs the PLC command `name` as one undo step (for what changes more than the PLC hardware);
/// an edit still open is committed first.
fn plc_command(session: &mut Session, plugins: &Plugins, name: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    if plugins.command(name).is_none() {
        return Err(tr("The PLC plugin is switched off").to_string());
    }
    super::plugins_ui::run_named(session, plugins, name, args)
}

/// Runs `name` and shows its error.
fn plc_run(session: &mut Session, plugins: &Plugins, out: &mut PlcOut, name: &str, args: serde_json::Value) -> Option<serde_json::Value> {
    plc_command(session, plugins, name, args).map_err(|e| out.told.push(Err(e))).ok()
}

/// Does what a click of the pane asked; `out` takes what is left for the window.
#[allow(clippy::too_many_lines)]
pub fn plc_action(session: &mut Session, plugins: &Plugins, state: &mut PlcUi, a: Action, out: &mut PlcOut) {
    let count = |v: &serde_json::Value, key: &str| v[key].as_u64().unwrap_or(0);
    match a {
        Action::Auto => {
            if let Some(v) = plc_run(session, plugins, out, "configure_plc_hardware", json!({ "cables": !state.no_cables })) {
                let r = &v["created"];
                out.told.push(Ok(tr_fmt!("{} stations, {} bus systems, {} cards assigned, {} addresses changed, {} connections, {} cables", count(r, "stations"), count(r, "bus_systems"), count(r, "cards_assigned"), count(r, "addresses_changed"), count(r, "connections"), count(r, "cables"))));
            }
        }
        Action::ExportAml => {
            session.analysis_now(plugins);
            let text = aml::export(&session.prj, &session.analysis.netlist);
            out.export = Some((format!("{}.aml", session.prj.info.name), ("AutomationML", "aml"), text));
        }
        Action::ImportAml => out.open = Some(Purpose::Aml),
        Action::ExportIec => {
            session.analysis_now(plugins);
            let text = plc::global_variables(&session.prj, &session.analysis.netlist);
            out.export = Some(("plc_variables.st".into(), ("IEC 61131-3", "st"), text));
        }
        Action::ImportDescriptions => out.open = Some(Purpose::DeviceDescription),
        Action::AddStation => {
            let name = (1..).map(|i| format!("PLC{i}")).find(|n| session.prj.plc.station(n).is_none()).unwrap();
            // The ID is taken in the same step, so that undo gives it back.
            _ = session.edit_typed(Origin::Editor, "set_station", |prj| {
                let (id, next) = prj.peek_id();
                let (mut hw, mut cards) = (prj.plc.clone(), prj.plc_cards.clone());
                hw.stations.push(Station { id, name: name.clone(), device: "GEN.CPU-PN".into(), ..Default::default() });
                hw.resolve_own_names();
                hw.resolve_cards(&mut cards);
                let mut ops = vec![TypedOp::set_field(FieldValue::next_id(prj.next_id), FieldValue::next_id(next)), plc_op(&prj.plc, hw)];
                if cards != prj.plc_cards {
                    ops.push(TypedOp::set_field(FieldValue::plc_cards(prj.plc_cards.clone()), FieldValue::plc_cards(cards)));
                }
                Ok(ops)
            });
            state.station = name.clone();
            state.rename = name;
        }
        Action::RemoveStation(name) => plc_step(session, "remove_station", |hw, cards| hw.remove_station(cards, &name)),
        Action::Rename(old, new) => {
            // Cards, remote I/O and connections refer to the ID: a rename changes only the name, and takes
            // those an older file put on a station of the new name.
            plc_step(session, "set_station", |hw, cards| {
                if let Some(st) = hw.stations.iter_mut().find(|s| s.name == old) {
                    st.name = new.clone();
                }
                hw.resolve_own_names();
                hw.resolve_cards(cards);
            });
            state.station = new;
        }
        Action::Scheme(i, scheme) => {
            let Some(name) = session.prj.plc.stations.get(i).map(|s| s.name.clone()) else { return };
            if let Some(v) = plc_run(session, plugins, out, "set_station", json!({ "name": name, "scheme": scheme.key() })) {
                out.told.push(Ok(tr_fmt!("{} addresses changed", count(&v, "addresses_changed"))));
            }
        }
        Action::AddCard(card) => {
            let station = state.station.clone();
            let slot = plc_hw::modules(&session.prj, session.prj.plc.station_id(&station)).iter().map(|m| m.slot + 1).max();
            let first = session.prj.plc.station(&station).map(|s| plc_hw::head_slot(s) + 1).unwrap_or(1);
            _ = plc_run(session, plugins, out, "set_plc_card", json!({ "card": card, "station": station, "rack": 0, "slot": slot.unwrap_or(first), "readdress": true }));
        }
        Action::AddRack(station) => {
            let racks = session.prj.plc.station(&station).map(|s| s.racks.clone()).unwrap_or_default();
            let number = (0..).find(|n: &u32| !racks.iter().any(|r| r.number == n.to_string())).unwrap_or(0);
            _ = plc_run(session, plugins, out, "set_rack", json!({ "station": station, "number": number.to_string() }));
        }
        Action::RemoveRack(station, number) => {
            _ = plc_run(session, plugins, out, "remove_rack", json!({ "station": station, "number": number }));
        }
        Action::Card(card, data) => {
            if let Err(e) = open_card(session, &card, *data) {
                out.told.push(Err(e));
            }
        }
        Action::AddNetwork => {
            let name = (1..).map(|i| format!("BUS_{i}")).find(|n| session.prj.plc.network(n).is_none()).unwrap();
            // The ID is taken in the same step, so that undo gives it back.
            _ = session.edit_typed(Origin::Editor, "set_bus_system", |prj| {
                let (id, next) = prj.peek_id();
                let mut hw = prj.plc.clone();
                hw.networks.push(BusSystem { id, name, kind: BusKind::Profinet, subnet: "192.168.0.0".into() });
                hw.resolve_own_names();
                Ok(vec![TypedOp::set_field(FieldValue::next_id(prj.next_id), FieldValue::next_id(next)), plc_op(&prj.plc, hw)])
            });
        }
        Action::RemoveNetwork(name) => plc_step(session, "set_bus_system", |hw, _| hw.remove_network(&name)),
        Action::AddPort(device, port) => {
            if plc_run(session, plugins, out, "set_bus_port", json!({ "device": device, "port": port })).is_some() {
                state.port_name.clear();
            }
        }
        Action::RemovePort(id) => plc_step(session, "remove_bus_port", |hw, _| hw.remove_port(id)),
        Action::Connect => {
            let (a, b, cable) = (state.new_a.clone(), state.new_b.clone(), state.new_cable.clone());
            let mut connected = Ok(());
            plc_step(session, "connect_ports", |hw, _| {
                let by_id = |p: PortRef| hw.find_port(&p.station_name, &p.port).unwrap_or(p);
                connected = hw.connect(by_id(a), by_id(b), &cable);
            });
            if let Err(e) = connected {
                out.told.push(Ok(e));
            }
        }
        Action::CreateCables => {
            if let Some(v) = plc_run(session, plugins, out, "create_bus_cables", json!({})) {
                out.told.push(Ok(tr_fmt!("{} bus cables created", count(&v, "created"))));
            }
        }
        Action::Disconnect(i) => {
            if i < session.prj.plc.connections.len() {
                plc_step(session, "disconnect_port", |hw, _| _ = hw.connections.remove(i));
            }
        }
    }
}

/// Changes the PLC hardware and the card settings by `f` as one undo step named `command`, with
/// no command of the plugin: the pane keeps working with the plugin switched off. An edit still
/// open is committed first.
pub fn plc_step(session: &mut Session, command: &str, f: impl FnOnce(&mut Hardware, &mut ByDevice<PlcCard>)) {
    // Made from the project's own fields: the ops fit.
    _ = session.edit_typed(Origin::Editor, command, |prj| {
        let (mut hw, mut cards) = (prj.plc.clone(), prj.plc_cards.clone());
        f(&mut hw, &mut cards);
        let mut ops = Vec::new();
        if cards != prj.plc_cards {
            ops.push(TypedOp::set_field(FieldValue::plc_cards(prj.plc_cards.clone()), FieldValue::plc_cards(cards)));
        }
        if hw != prj.plc {
            ops.push(plc_op(&prj.plc, hw));
        }
        Ok(ops)
    });
}
