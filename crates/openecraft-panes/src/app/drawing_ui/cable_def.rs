//! The properties of a cable definition line: the data of its cable, the part of the cable and what the line shows of
//! both.

use super::{command_hint, steps::same, Step};
use crate::app::cables_ui::{self, part_menu};
use crate::app::properties_panel::steps::{open_edit, Open};
use crate::app::properties_panel::{grid_edits, PropertiesState};
use crate::app::remote_ui::kept;
use crate::app::{cable_rename, properties_ui};
use crate::editor::Tool;
use egui::RichText;
use openecraft_core::engine::Object;
use openecraft_core::model::*;
use openecraft_core::parts::Part;
use openecraft_core::properties::{self, ObjectClass};
use openecraft_core::{cabledef, props};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};

/// What the user asked for in a frame, besides the values drawn.
#[derive(Default)]
struct Asked {
    /// The cable of the definition (a tag).
    picked: Option<String>,
    /// The cores typed for the cable.
    cores: Option<String>,
    number_cores: bool,
    assign: bool,
    part: Option<Box<Part>>,
    /// The name typed for the drawn shield.
    shield: Option<String>,
    /// Values of the cable typed into the rows of its properties.
    values: Vec<Open>,
    /// The definition was changed by a click: a step of its own.
    click: bool,
}

impl PropertiesState<'_> {
    pub(super) fn cable_def_properties(&mut self, ui: &mut egui::Ui, id: u64, cables: &[(String, Vec<String>)]) {
        let pi = self.session.page;
        ui.label(RichText::new(tr("Cable definition")).strong());
        let Some(before) = self.session.prj.pages[pi].cable_defs.iter().find(|c| c.id == id).cloned() else { return };
        let mut def = before.clone();
        let mut asked = Asked::default();
        let row = self.session.prj.cables.iter().position(|c| c.tag == def.cable);
        let was = row.map(|row| self.session.prj.cables[row].clone());
        let mut cable = was.clone();
        let cable_tag = def.cable.clone();
        self.cable_def_data(ui, &def, cable.as_mut(), cables, &mut asked);
        self.cable_def_assignment(ui, &def, &mut asked);
        if let Some(c) = &mut cable {
            ui.separator();
            self.cable_def_part(ui, c, &mut asked);
        }
        ui.separator();
        self.cable_def_display(ui, &mut def, &mut asked);
        // The edits of the frame first, then the click.
        let mut edits = Vec::new();
        if !same(&def, &before) {
            let (before, after) = (Object::CableDef(Box::new(before)), Object::CableDef(Box::new(def)));
            edits.push(if asked.click { Step::Replace { page: pi, name: "update_cable_definition", before, after } } else { Step::OpenObject { page: pi, before, after } });
        }
        if let (Some(row), Some(was), Some(cable)) = (row, was, cable) {
            if !cable.same(&was) {
                let mut cables = self.session.prj.cables.clone();
                cables[row] = cable;
                edits.push(Step::OpenCables(cables));
            }
            if let Some(part) = asked.part {
                self.drawing_steps(std::mem::take(&mut edits));
                if let Err(e) = cables_ui::cables_step(self.session, self.parts_db, cables_ui::Step::Pick(row, was.id, part)) {
                    self.asked.error(e);
                }
            }
        }
        if let Some(name) = asked.shield {
            edits.push(Step::NameShield(pi, id, name));
        }
        if let Some(text) = asked.cores {
            edits.push(Step::Cores(cable_tag, text));
        }
        if let Some(tag) = asked.picked {
            edits.push(Step::PickCable(pi, id, tag));
        }
        if asked.number_cores {
            edits.push(Step::NumberCores(pi, id));
        }
        if asked.assign {
            edits.push(Step::AssignCrossed(pi, id));
        }
        self.drawing_steps(edits);
        for value in asked.values {
            if let Err(e) = open_edit(self.session, value) {
                self.asked.error(e);
            }
        }
    }

    /// Picking a cable and numbering its cores assign the crossed wires too: they need the command.
    fn assigning_off(&self) -> bool {
        self.plugins.command("apply_cable_definition").is_none()
    }

    /// The cable of the line and its data.
    fn cable_def_data(&mut self, ui: &mut egui::Ui, def: &CableDef, cable: Option<&mut Cable>, cables: &[(String, Vec<String>)], asked: &mut Asked) {
        if let Some(cable) = &cable {
            if ui.add_enabled(cable_rename::can_rename(self.plugins), egui::Button::new(tr("Rename cable…"))).clicked() { self.asked.rename_cable = Some(cable.id); }
        }
        let switched_off = self.assigning_off();
        egui::Grid::new("cbdprops").num_columns(2).show(ui, |ui| {
            ui.label(tr("Cable"));
            ui.add_enabled_ui(!switched_off, |ui| {
                egui::ComboBox::from_id_salt("cbdcable").selected_text(def.cable.clone()).show_ui(ui, |ui| {
                    for (tag, _) in cables {
                        if ui.selectable_label(def.cable == *tag, tag).clicked() && def.cable != *tag {
                            asked.picked = Some(tag.clone());
                        }
                    }
                })
                .response
            })
            .inner
            .on_disabled_hover_text(tr("The plugin of this command is switched off"));
            ui.end_row();
            ui.label(tr("Crossed wires"));
            ui.label(cabledef::crossed_wires(&self.session.prj.pages[self.session.page], def.a, def.b).len().to_string());
            ui.end_row();
        });
        let Some(c) = cable else { return };
        let object = properties::Object::Cable(c.tag.clone());
        ui.separator();
        egui::Grid::new("cbdcable_data").num_columns(2).show(ui, |ui| {
            let values = self.session.values();
            if let Some(d) = properties::def(values.prj, "cable.function_text") {
                let mut edits = Vec::new();
                properties_ui::property_row(ui, (values, self.plugins), &object, &mut self.grids.cable_grid, "cable.function_text", d, &mut edits);
                asked.values.extend(grid_edits(&object, edits));
                ui.end_row();
            }
            ui.label(tr("Description"));
            ui.text_edit_singleline(&mut c.description);
            ui.end_row();
            ui.label(tr("Type"));
            ui.text_edit_singleline(&mut c.cable_type);
            ui.end_row();
            ui.label(tr("Cores"));
            let width = ui.spacing().text_edit_width;
            asked.cores = cables_ui::cable_cores_input(ui, c, width);
            ui.end_row();
            ui.label(tr("Cross-section"));
            ui.text_edit_singleline(&mut c.cross_section);
            ui.end_row();
            ui.label(tr("Length"));
            ui.add(egui::DragValue::new(&mut c.length).range(0.0..=10000.0).clamp_existing_to_range(false).speed(0.1).suffix(" m"));
            ui.end_row();
        });
        egui::CollapsingHeader::new(tr("Properties")).id_salt("cbdvalues").show(ui, |ui| {
            let edits = properties_ui::property_grid_edits(ui, (self.session.values(), self.plugins), &object, &mut self.grids.cable_grid, "cbdgrid");
            asked.values.extend(grid_edits(&object, edits));
        });
        ui.horizontal_wrapped(|ui| {
            let button = ui.add_enabled(!switched_off, egui::Button::new(tr("Number cores"))).on_hover_text(tr("Cores 1, 2, 3 … for the wires crossed, plus GNYE"));
            if command_hint(button, !switched_off).clicked() {
                asked.number_cores = true;
            }
        });
    }

    /// Which wires the line crosses and the cores they have or get.
    fn cable_def_assignment(&mut self, ui: &mut egui::Ui, def: &CableDef, asked: &mut Asked) {
        let pi = self.session.page;
        let switched_off = self.assigning_off();
        let uses = openecraft_core::render::cable_wires(&self.session.prj, &self.session.analysis.connections).remove(&def.cable).unwrap_or_default();
        let preview = cabledef::plan_with_uses(&self.session.prj, pi, def.a, def.b, &def.cable, &uses);
        ui.label(preview.summary());
        if !preview.can_apply() && preview.unassigned() > 0 {
            ui.colored_label(crate::style::warning(), tr_fmt!("{} additional cores required; {} conflicting assignments. No wire assignments will be changed.", preview.missing.len(), preview.conflicts.len()));
            ui.label(tr("Edit the cable's core list or select another cable, then assign the crossed wires. Existing assignments must be changed explicitly in the wire properties."));
        }
        ui.collapsing(tr("Assignment order from line start"), |ui| {
            ui.label(tr("Order follows the line start. Existing assignments stay in place."));
            for (index, wid) in preview.crossed.iter().enumerate() {
                let Some(wire) = self.session.prj.pages[pi].wires.iter().find(|w| w.id == *wid) else { continue };
                let shown = uses.iter().find(|u| u.0 == pi && u.1 == *wid).map_or(wire.core.as_str(), |u| u.2.as_str());
                let core = preview.assignments.iter().find(|(id, _)| id == wid).map_or(shown, |(_, core)| core.as_str());
                ui.horizontal(|ui| {
                    ui.label(format!("{}. {}", index + 1, core));
                    if preview.conflicts.contains(wid) { ui.label(&wire.cable); }
                    if preview.missing.contains(wid) { ui.weak(tr("No free core")); }
                });
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(self.session.prj.cable(&def.cable).is_some() && preview.can_apply() && !switched_off, egui::Button::new(tr("Assign crossed wires")))
                .on_hover_text(tr("The crossed wires get free cores of the cable in order"))
                .on_disabled_hover_text(if switched_off { tr("The plugin of this command is switched off").to_string() } else { tr_fmt!("{} additional cores required; {} conflicting assignments. No wire assignments will be changed.", preview.missing.len(), preview.conflicts.len()) }).clicked() {
                asked.assign = true;
            }
            if ui.button(tr("Draw another line for this cable")).clicked() {
                self.editor.cable_target = def.cable.clone();
                self.editor.set_tool(Tool::CableDef);
            }
        });
        if ui.button(tr("Align core labels…")).clicked() { self.asked.align_core_labels = true; }
    }

    /// The part of the cable, chosen as in the cables pane, with what it is.
    fn cable_def_part(&mut self, ui: &mut egui::Ui, c: &mut Cable, asked: &mut Asked) {
        let sections = &self.limits.sections;
        let object = properties::Object::Cable(c.tag.clone());
        let values = self.session.values();
        egui::Grid::new("cbdpart").num_columns(2).show(ui, |ui| {
            ui.label(tr("Part"));
            if let Some(why) = kept(sections, |l| l.cable_part(&c.tag)) {
                ui.label(&c.part).on_hover_text(why);
            } else {
                ui.horizontal(|ui| {
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut c.part, 120.0));
                    asked.part = part_menu(ui, values.prj, self.parts_db, kept(sections, |l| l.parts()));
                });
            }
            ui.end_row();
            for key in ["part.manufacturer", "part.type_number", "part.description"] {
                if let Some(d) = properties::def(values.prj, key).filter(|_| !c.part.is_empty()) {
                    properties_ui::property_row(ui, (values, self.plugins), &object, &mut self.grids.cable_grid, key, d, &mut Vec::new());
                    ui.end_row();
                }
            }
        });
    }

    /// What the line shows: its shield, the properties of the cable and where their texts are.
    fn cable_def_display(&mut self, ui: &mut egui::Ui, def: &mut CableDef, asked: &mut Asked) {
        let prj = &self.session.prj;
        ui.label(tr("Display"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut def.shield, tr("Shield"));
            if def.shield {
                asked.shield = cables_ui::shield_name_input(ui, def, self.plugins.command("show_shield").is_some());
            }
        });
        let object = properties::Object::Cable(def.cable.clone());
        let mut keys: Vec<String> = def.shown_keys().into_iter().map(String::from).collect();
        let (n, mut moved, mut removed) = (keys.len(), None, None);
        egui::Grid::new("cbdshown").num_columns(3).show(ui, |ui| {
            for (i, key) in keys.iter().enumerate() {
                ui.label(properties::def(prj, key).map_or_else(|| key.clone(), |d| d.title_of(key))).on_hover_text(key);
                let value = props::object_text(prj, &object, key);
                if value.is_empty() {
                    ui.weak(tr("(empty)"));
                } else {
                    ui.add(egui::Label::new(value).truncate());
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                        moved = Some((i, i - 1));
                    }
                    if ui.add_enabled_ui(i + 1 < n, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                        moved = Some((i, i + 1));
                    }
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        removed = Some(i);
                    }
                });
                ui.end_row();
            }
        });
        let added = properties_ui::key_picker(ui, prj, &[ObjectClass::Cable, ObjectClass::Part], false, tr("➕ Place property")).filter(|key| !keys.contains(key));
        asked.click = moved.is_some() || removed.is_some() || added.is_some();
        if asked.click {
            if let Some((a, b)) = moved {
                keys.swap(a, b);
            }
            if let Some(i) = removed {
                keys.remove(i);
            }
            keys.extend(added);
            def.show(keys);
        }
        if def.shown.is_some() && ui.button(tr("Default")).clicked() {
            (def.shown, asked.click) = (None, true);
        }
        if def.shield && def.shield_offset != Default::default() && ui.button(tr("Reset shield position")).clicked() {
            (def.shield_offset, asked.click) = (Default::default(), true);
        }
        if def.text_offset != Default::default() && ui.button(tr("Reset text position")).clicked() {
            (def.text_offset, asked.click) = (Default::default(), true);
        }
    }
}
