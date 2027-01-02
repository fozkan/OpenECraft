//! The installation of a level in the Buildings pane: socket outlets, switches, lights
//! and heating elements put into the rooms with clicks in the site plan for a protective
//! device of the schematic (they go into the schematic with their cables), the devices
//! of the circuits of the schematic placed there one after the other, and the circuits
//! of the schematic with their cables, lengths (3D routing) and voltage drops, read only
//! (`openecraft_core::installation`).

use super::buildings_ui::{At, Step, Target};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use crate::panel_ui::site_plan;
use egui::{vec2, RichText};
use openecraft_core::analysis::Analysis;
use openecraft_core::installation as inst;
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};

#[derive(Default)]
pub struct InstallationUi {
    /// The part to put in (its number).
    pub part: String,
    /// The protective device the devices are put in for and whose circuit is shown
    /// (its tag).
    pub breaker: String,
    /// The device of the circuit the cable of the next device comes from (empty: the
    /// one before it).
    pub from: String,
    /// Clicks in the site plan put the part in.
    pub placing: bool,
    /// The device of the schematic clicks place (its tag).
    pub device: Option<String>,
    /// The circuits of the schematic as they are this frame.
    pub circuits: Vec<inst::Circuit>,
    pub status: String,
}

/// The parts of the installation to choose from: those of the project, the generic
/// ones of the catalog, then those of the bundled manufacturer catalogs (number, kind,
/// description).
pub fn choices(prj: &Project) -> Vec<(String, inst::Kind, String)> {
    let mut out: Vec<(String, inst::Kind, String)> = Vec::new();
    for p in prj.parts.iter().chain(openecraft_core::parts::catalog()).chain(inst::bundled_parts()) {
        // A variant is chosen by what it takes from its bases too (roadmap 2.22).
        let p = inst::resolved(prj, p);
        if let Some(k) = inst::kind_of(&p) {
            if !out.iter().any(|c| c.0 == p.number) {
                out.push((p.number.clone(), k, p.description.clone()));
            }
        }
    }
    out
}

impl InstallationUi {
    /// Clicks in the site plan are for this.
    pub fn picking(&self) -> bool {
        self.placing || self.device.is_some()
    }

    /// The circuit shown.
    pub fn circuit(&self) -> Option<&inst::Circuit> {
        self.circuits.iter().find(|c| c.breaker == self.breaker)
    }

    /// The circuits of the schematic, with the 3D routing of `an`.
    pub fn refresh(&mut self, prj: &Project, an: &Analysis) {
        self.circuits = inst::circuits(prj, &an.netlist, &an.connections, Some(&|k: &str| an.routing.routed_length(k)));
    }

    /// Putting devices in for a protective device, the devices of its circuit and the
    /// circuits of the schematic.
    pub fn section(&mut self, ui: &mut egui::Ui, prj: &Project, an: &Analysis, steps: &mut Vec<Step>) {
        let nl = &an.netlist;
        self.refresh(prj, an);
        ui.label(RichText::new(tr("Electrical installation")).strong());
        let breakers = inst::breakers(prj, nl);
        if breakers.is_empty() {
            ui.weak(tr("No protective devices of final circuits in the schematic yet: draw them in the schematic of the distribution board first."));
            self.placing = false;
            self.device = None;
        } else {
            if !breakers.iter().any(|b| b.tag == self.breaker) {
                self.breaker = breakers[0].tag.clone();
            }
            let parts = choices(prj);
            if self.part.is_empty() {
                self.part = parts.first().map(|p| p.0.clone()).unwrap_or_default();
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Protective device"));
                let label = |b: &inst::Breaker| if b.spare { tr_fmt!("{} (spare)", b.title()) } else { b.title() };
                let shown = breakers.iter().find(|b| b.tag == self.breaker).map(label).unwrap_or_default();
                egui::ComboBox::from_id_salt("instbreaker").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                    for b in &breakers {
                        if ui.selectable_value(&mut self.breaker, b.tag.clone(), label(b)).on_hover_text(format!("{} {} {:.0} A", b.tag, b.characteristic, b.rated)).clicked() {
                            self.device = None;
                        }
                    }
                });
                let shown = parts.iter().find(|p| p.0 == self.part).map_or_else(|| self.part.clone(), |p| format!("{} – {}", p.1.title(), p.0));
                egui::ComboBox::from_id_salt("instpart").selected_text(shown).width(240.0).show_ui(ui, |ui| {
                    for (number, kind, desc) in &parts {
                        ui.selectable_value(&mut self.part, number.clone(), format!("{} – {}", kind.title(), number)).on_hover_text(desc.as_str());
                    }
                });
                // Where the cable comes from: a device of the circuit (a junction box) or the
                // one before it.
                let devices: Vec<String> = self.circuit().map(|c| c.devices.iter().map(|d| d.tag.clone()).collect()).unwrap_or_default();
                if !self.from.is_empty() && self.from != self.breaker && !devices.contains(&self.from) {
                    self.from.clear();
                }
                let before = tr("the device before it");
                let shown = if self.from.is_empty() { before.to_string() } else { self.from.clone() };
                ui.label(tr("Cable from"));
                egui::ComboBox::from_id_salt("instfrom").selected_text(shown).width(150.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.from, String::new(), before);
                    for t in std::iter::once(&self.breaker).chain(&devices) {
                        ui.selectable_value(&mut self.from, t.clone(), t.as_str());
                    }
                })
                .response
                .on_hover_text(tr("The device or junction box of the circuit the cable of the next device comes from: a circuit branches there"));
                let tip = tr("Click in the rooms of the site plan below: the part goes into the room (a ceiling light where clicked, anything else on the nearest wall) and into the schematic, on the installation page of the protective device with a cable from the device before it");
                if ui.selectable_label(self.placing, tr("Put in")).on_hover_text(tip).clicked() {
                    self.placing = !self.placing;
                    self.device = None;
                }
            });
        }
        self.devices_section(ui, prj);
        ui.add_space(4.0);
        self.circuits_section(ui, prj, an, steps);
        if !self.status.is_empty() {
            ui.weak(self.status.as_str());
        }
    }

    /// The devices of the circuit shown, with where they are placed; a click on one
    /// places it with the next clicks in the site plan.
    pub fn devices_section(&mut self, ui: &mut egui::Ui, prj: &Project) {
        let Some(sc) = self.circuit().cloned() else {
            self.device = None;
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr_fmt!("Devices of {}", sc.title())).strong());
            if let Some(page) = sc.page {
                ui.weak(tr_fmt!("Installation page {}", prj.pages[page].name));
            }
            if let Some(next) = sc.devices.iter().find(|d| d.placed.is_none()) {
                if ui.button(tr("Place all")).on_hover_text(tr("Places the devices not placed yet one after the other: a click in the site plan below for each")).clicked() {
                    self.device = Some(next.tag.clone());
                    self.placing = false;
                }
            }
        });
        let cols = [
            Column::new("device", tr("Device")),
            Column::new("kind", tr("Kind")),
            Column::new("part", tr("Part")),
            Column::new("room", tr("Room")),
        ];
        let mut table = Table::new(ui, "instschemedev", &cols).max_height(240.0).scrolled();
        let rows: Vec<_> = sc
            .devices
            .iter()
            .map(|d| {
                let part = d.part.as_deref().unwrap_or_else(|| d.kind.default_part());
                let room = match d.placed {
                    Some((ri, _)) => prj.layout.enclosures[ri].name.as_str(),
                    None => tr("Not placed"),
                };
                (d.tag.as_str(), d.kind.title(), part, room)
            })
            .collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => rows.iter().take(500).map(|r| r.0).collect(),
                    1 => rows.iter().take(500).map(|r| r.1).collect(),
                    2 => rows.iter().take(500).map(|r| r.2).collect(),
                    _ => rows.iter().take(500).map(|r| r.3).collect(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, rows.iter().map(|r| r.0)),
                1 => table.fit_content(ui, col, rows.iter().map(|r| r.1)),
                2 => table.fit_content(ui, col, rows.iter().map(|r| r.2)),
                _ => table.fit_content(ui, col, rows.iter().map(|r| r.3)),
            }
        }
        let mut order: Vec<usize> = (0..sc.devices.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => rows[i].0,
                    1 => rows[i].1,
                    2 => rows[i].2,
                    _ => rows[i].3,
                };
                sort.compare(cell(a), cell(b))
            });
        }
        table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
            let d = &sc.devices[order[row.index()]];
            let menu = row_menu::begin(row_ui, ("device", d.tag.as_str()));
            let on = self.device.as_deref() == Some(d.tag.as_str());
            let mut placing = on;
            let tip = tr("Click in a room of the site plan below to place it there (again: to move it); a click on a socket outlet, switch, light or heating element placed without a device tag makes it this device");
            row.col(|ui| {
                if ui.selectable_label(on, d.tag.as_str()).on_hover_text(tip).offered_switch(tr("Place"), &mut placing).clicked() {
                    self.device = if on { None } else { Some(d.tag.clone()) };
                    self.placing = false;
                }
            });
            row.col(|ui| {
                ui.label(d.kind.title());
            });
            row.col(|ui| {
                match &d.part {
                    Some(p) => ui.label(p.as_str()),
                    None => ui.weak(d.kind.default_part()).on_hover_text(tr("No part yet: placed with this one, which becomes its part")),
                };
            });
            row.col(|ui| {
                match d.placed {
                    Some((ri, _)) => ui.label(prj.layout.enclosures[ri].name.as_str()),
                    None => ui.weak(tr("Not placed")),
                };
            });
            menu.end(row_ui);
        });
        if self.device.as_ref().is_some_and(|t| sc.device(t).is_none()) {
            self.device = None;
        }
    }

    /// The circuits of the schematic, read only: what they show comes from the schematic
    /// and the 3D routing.
    pub fn circuits_section(&mut self, ui: &mut egui::Ui, prj: &Project, an: &Analysis, steps: &mut Vec<Step>) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Circuits of the schematic")).strong());
            let tip = tr("Writes the lengths of the cables of the circuits (of their 3D routes, estimated where not routed yet) into the cable list");
            if self.circuits.iter().any(|c| !c.cables().is_empty()) && ui.button(tr("Write cable lengths")).on_hover_text(tip).clicked() {
                steps.push(Step::WriteCableLengths(self.circuits.clone()));
            }
        });
        if self.circuits.is_empty() {
            ui.weak(tr("No socket outlets, switches, lights or heating elements behind the protective devices of the schematic yet."));
            return;
        }
        ui.weak(tr("From the schematic: the devices behind each protective device, their connections and cables; the lengths of the 3D routes."));
        let supply = inst::Supply::of(prj, &an.netlist, &an.connections);
        let limit = openecraft_core::rules::limits(prj).voltage_drop;
        let cols = [
            Column::new("circuit", tr("Circuit")),
            Column::new("devices", tr("Devices")),
            Column::new("cables", tr("Cables")),
            Column::new("length", tr("Length")),
            Column::new("drop", tr("Voltage drop")),
            Column::new("supply", tr("From the supply")),
        ];
        let mut table = Table::new(ui, "instcircuits", &cols).max_height(260.0);
        let rows: Vec<_> = self.circuits.iter().map(|c| {
            let r = inst::run(prj, &supply, c);
            let title = c.title();
            let devs = format!("{}/{}", c.placed(), c.devices.len());
            let cables_list = c.cables();
            let cables_txt = if cables_list.is_empty() { "–".to_string() } else { cables_list.join(", ") };
            let cables_tip = c.legs.iter().filter(|l| !l.cable.is_empty()).map(|l| format!("{} {} ({})", l.cable, l.cable_type, l.length.map_or_else(|| "–".to_string(), |m| format!("{m:.1} m")))).collect::<Vec<_>>().join("\n");
            let len_txt = if r.routed { format!("{:.1} m", r.length) } else { format!("~{:.1} m", r.length) };
            let drop_txt = match r.drop { Some((_, pct)) => format!("{pct:.2} %"), None => "–".to_string() };
            let total_pct = r.total();
            let total_txt = match total_pct { Some(pct) => format!("{pct:.2} %"), None => "–".to_string() };
            let feeder = r.upstream.map_or_else(|| tr("No feeder cables with lengths up to the board").to_string(), |u| tr_fmt!("Of it the feeder cables up to the board: {} %", format!("{u:.2}")));
            (title, devs, cables_txt, cables_tip, cables_list.is_empty(), len_txt, r.routed, drop_txt, r.drop.is_some(), total_txt, total_pct, feeder)
        }).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => rows.iter().take(500).map(|r| r.0.as_str()).collect(),
                    1 => rows.iter().take(500).map(|r| r.1.as_str()).collect(),
                    2 => rows.iter().take(500).map(|r| r.2.as_str()).collect(),
                    3 => rows.iter().take(500).map(|r| r.5.as_str()).collect(),
                    4 => rows.iter().take(500).map(|r| r.7.as_str()).collect(),
                    _ => rows.iter().take(500).map(|r| r.9.as_str()).collect(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, rows.iter().map(|r| r.0.as_str())),
                1 => table.fit_content(ui, col, rows.iter().map(|r| r.1.as_str())),
                2 => table.fit_content(ui, col, rows.iter().map(|r| r.2.as_str())),
                3 => table.fit_content(ui, col, rows.iter().map(|r| r.5.as_str())),
                4 => table.fit_content(ui, col, rows.iter().map(|r| r.7.as_str())),
                _ => table.fit_content(ui, col, rows.iter().map(|r| r.9.as_str())),
            }
        }
        let mut order: Vec<usize> = (0..self.circuits.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => rows[i].0.as_str(),
                    1 => rows[i].1.as_str(),
                    2 => rows[i].2.as_str(),
                    3 => rows[i].5.as_str(),
                    4 => rows[i].7.as_str(),
                    _ => rows[i].9.as_str(),
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                let r = &rows[i];
                [r.0.as_str(), r.1.as_str(), r.2.as_str(), r.5.as_str(), r.7.as_str(), r.9.as_str()].iter().enumerate().fold(base_height, |h, (col, txt)| {
                    let Some(&w) = widths.get(col) else { return h };
                    h.max(wrapped_cell_height(ui, txt, &font, w))
                })
            }).collect()
        }, |_, _| {}, |row_ui, mut row| {
            let k = order[row.index()];
            let c = &self.circuits[k];
            let r = &rows[k];
            let menu = row_menu::begin(row_ui, ("circuit", &c.breaker));
            row.col(|ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, site_plan::circuit_color(k));
                    if ui.selectable_label(self.breaker == c.breaker, &r.0).on_hover_text(format!("{} {:.0} A", c.characteristic, c.rated)).offered(tr("Select")).clicked() {
                        self.breaker = c.breaker.clone();
                        self.device = None;
                    }
                });
            });
            row.col(|ui| {
                ui.label(&r.1);
            });
            row.col(|ui| {
                if r.4 {
                    ui.weak("–");
                } else {
                    let label = if wrap { egui::Label::new(&r.2).wrap() } else { egui::Label::new(&r.2).truncate() };
                    ui.add(label).on_hover_text(&r.3);
                }
            });
            row.col(|ui| {
                let tip = if r.6 { tr("From the 3D routing") } else { tr("Estimated along the installation zones: not all connections are routed in 3D yet") };
                ui.add(egui::Label::new(&r.5).truncate()).on_hover_text(tip);
            });
            row.col(|ui| {
                if r.8 {
                    ui.label(&r.7);
                } else {
                    ui.weak("–");
                }
            });
            row.col(|ui| {
                match r.10 {
                    Some(pct) if pct > limit => {
                        ui.colored_label(crate::style::warning(), &r.9).on_hover_text(&r.11);
                    }
                    Some(_) => {
                        ui.label(&r.9).on_hover_text(&r.11);
                    }
                    None => {
                        ui.weak("–");
                    }
                }
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    }

    /// A click at `p` for device `tag` of the schematic: an item placed there without a
    /// device tag becomes the device, otherwise the device is placed where clicked
    /// (with the part chosen when it has none and that part is of its kind). `None` for a
    /// click outside the rooms.
    pub fn place_step(&mut self, prj: &Project, sc: inst::Circuit, tag: String, plan: &site_plan::SitePlan, frame: &site_plan::Frame, p: egui::Pos2) -> Option<Step> {
        let free = site_plan::installation_at(prj, plan, frame, p).filter(|id| prj.layout.enclosures.iter().filter_map(|e| e.item(*id)).any(|it| it.tag.is_empty()));
        let at = match (free, site_plan::room_at(prj, plan, frame, p)) {
            (Some(item), _) => Target::Item(item),
            (None, Some(ri)) => {
                let chosen = choices(prj).iter().any(|c| c.0 == self.part && sc.device(&tag).is_some_and(|d| d.kind == c.1));
                Target::Room { room: At::new(ri, prj.layout.enclosures[ri].id), part: if chosen { self.part.clone() } else { String::new() }, at: frame.plant(p) }
            }
            (None, None) => {
                self.status = tr("Click in a room").to_string();
                return None;
            }
        };
        Some(Step::PlaceDevice { circuit: Box::new(sc), tag, at })
    }

    /// Device `tag` of circuit `sc` placed: on to the next device not placed yet.
    pub fn placed(&mut self, sc: &inst::Circuit, tag: &str) {
        self.status.clear();
        let at = sc.devices.iter().position(|d| d.tag == tag).unwrap_or(0);
        self.device = sc.devices.iter().skip(at + 1).chain(sc.devices.iter().take(at)).find(|d| d.placed.is_none() && d.tag != tag).map(|d| d.tag.clone());
    }

    /// The installation over the site plan drawn in `size`, and the clicks on it.
    #[allow(clippy::too_many_arguments)]
    pub fn overlay(&mut self, ui: &egui::Ui, prj: &Project, resp: &egui::Response, size: egui::Rect, bi: usize, level: u64, steps: &mut Vec<Step>) {
        let plan = site_plan::level_plan(prj, bi, level);
        site_plan::paint_installation(ui, size, prj, &plan, &self.circuits, Some(self.breaker.as_str()));
        if !self.picking() {
            return;
        }
        let color = ui.visuals().selection.stroke.color;
        let hint = match &self.device {
            Some(tag) => tr_fmt!("Click in a room to place {}", tag),
            None => tr_fmt!("Click in a room to put the part in for {}", self.breaker),
        };
        ui.painter_at(size).text(size.left_top() + vec2(8.0, 8.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(12.0), color);
        let Some(p) = resp.interact_pointer_pos().filter(|_| resp.clicked()) else { return };
        let frame = site_plan::frame(size, prj, &plan);
        if let (Some(tag), Some(sc)) = (self.device.clone(), self.circuit().cloned()) {
            steps.extend(self.place_step(prj, sc, tag, &plan, &frame, p));
        } else if self.placing {
            let Some(ri) = site_plan::room_at(prj, &plan, &frame, p) else {
                self.status = tr("Click in a room").to_string();
                return;
            };
            // Data and antenna outlets and smoke alarms only into the room.
            let mains = inst::find_part(prj, &self.part).and_then(|p| inst::kind_of(&p)).is_none_or(inst::Kind::mains);
            steps.push(Step::PutIn {
                part: self.part.clone(),
                room: At::new(ri, prj.layout.enclosures[ri].id),
                at: frame.plant(p),
                breaker: mains.then(|| self.breaker.clone()),
                from: Some(self.from.clone()).filter(|f| !f.is_empty()),
            });
        }
    }

    /// The installation over the site plan while its clicks are for something else.
    pub fn paint(&mut self, ui: &egui::Ui, prj: &Project, an: &Analysis, size: egui::Rect, bi: usize, level: u64) {
        let plan = site_plan::level_plan(prj, bi, level);
        self.refresh(prj, an);
        site_plan::paint_installation(ui, size, prj, &plan, &self.circuits, None);
    }
}

#[cfg(test)]
mod tests;
