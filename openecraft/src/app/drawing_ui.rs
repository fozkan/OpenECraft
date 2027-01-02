use openecraft_core::placement_ops;
use openecraft_core::ops::{self, ClipExt};
use openecraft_i18n::{tr, tr_fmt};
use super::{App, LeftTab, Pane};
use crate::editor::Tool;
use openecraft_core::graphics::{self};
use crate::io::Loaded;
use openecraft_core::model::*;
use openecraft_core::structure;
use openecraft_dxf::dxf_import::DrawingClip;
use egui::RichText;
use openecraft_ui::icons::{self, Icon};
use openecraft_panes::app::cables_pane::CablesOut;
use openecraft_panes::app::connections_pane::ConnectionsOut;
pub(crate) use openecraft_panes::app::drawing_ui::*;
use openecraft_panes::app::drawing_ui::steps::{Done, Step};

/// A drawing file picked to be placed on the page, or to become a macro, and the scale chosen for it.
pub(super) struct DrawingInsert {
    /// The project it was read for, whose missing layers it brings.
    project: u32,
    name: String,
    drawing: DrawingClip,
    scale: f32,
    /// It goes into the macro library, not on the page.
    as_macro: bool,
}

impl App {
    /// Runs the steps a frame of a drawing property collected and shows their messages (`drawing_steps`).
    fn drawing_steps(&mut self, ctx: &egui::Context, steps: Vec<Step>) -> Vec<Done> {
        let mut told = Vec::new();
        let made = drawing_steps(&mut self.session, &self.plugins, steps, &mut told);
        for message in told {
            self.post(ctx, message);
        }
        made
    }

    /// The layers for the selected items of the page, when one of them is on a layer: symbols and wires are on none.
    pub(super) fn layer_menu(&mut self, ui: &mut egui::Ui) {
        let (page, prj) = (self.session.page, &self.session.prj);
        let current = selected_layers(&prj.pages[page], &self.editor.selection);
        if current.is_empty() {
            return;
        }
        let menu = ui.menu_button((icons::room(ui), tr("Layer")), |ui| layer_choices(ui, prj, &current));
        icons::before_text(ui, &menu.response, Icon::Layer, false);
        let step = menu.inner.flatten().and_then(|layer| layer_step(prj, page, &self.editor.selection, &layer));
        if let Some(step) = step {
            self.drawing_steps(ui.ctx(), vec![step]);
        }
    }

    /// An image file was picked: it is inserted at the next click.
    pub(super) fn load_image(&mut self, ctx: &egui::Context, loaded: &Loaded) {
        let name = crate::io::short_name(&loaded.name).to_string();
        let Some(px) = graphics::image_pixels(&loaded.bytes) else {
            self.notify(ctx, tr_fmt!("{} is not a PNG or JPEG image", name));
            return;
        };
        let size = graphics::image_size(px, 60.0);
        let img = ImageItem {
            a: openecraft_core::geom::p(0.0, 0.0),
            b: size,
            file: openecraft_core::document::Document::new(&name, &loaded.bytes),
            px,
            layer: graphics::new_item_layer(&self.session.prj, &self.editor.active_layer, graphics::GraphicKind::Image),
            ..Default::default()
        };
        self.editor.set_tool(Tool::Insert);
        let mut clip = ops::Clip::new();
        clip.images.push(img);
        self.editor.insert = Some(clip);
        self.editor.insert_macro = None;
        self.notify(ctx, tr("Click into the page to place the image"));
    }

    /// A DXF or DWG file was picked: its size is asked, then it is placed at the next click, or saved as a macro when it
    /// was picked among the macros.
    pub(super) fn load_drawing(&mut self, ctx: &egui::Context, loaded: &Loaded) {
        let name = crate::io::short_name(&loaded.name).to_string();
        let as_macro = matches!(loaded.purpose, crate::io::Purpose::Macros);
        // A macro is for other projects too: it brings all its layers.
        let empty = Project::default();
        let prj: &Project = if as_macro { &empty } else { &self.session.prj };
        let drawing = openecraft_dwg::dwg::drawing_dxf(&loaded.bytes).and_then(|dxf| DrawingClip::read(prj, &dxf));
        match drawing {
            Ok(drawing) => {
                if !drawing.skipped.is_empty() {
                    self.notify(ctx, tr_fmt!("Not imported: {}", drawing.skipped.join(", ")));
                }
                self.drawing_insert = Some(Box::new(DrawingInsert { project: self.current, name, drawing, scale: 1.0, as_macro }));
            }
            Err(e) => self.notify_error(ctx, tr_fmt!("Cannot read {}: {}", name, e)),
        }
    }

    /// Asks for the size of the drawing picked.
    pub(super) fn drawing_insert_ask(&mut self, ctx: &egui::Context) {
        // With the window of another project in front it waits.
        let Some(ask) = self.drawing_insert.as_mut().filter(|a| a.project == self.current) else { return };
        let area = openecraft_core::frame::of_page(&self.session.prj, self.session.page).area();
        let (mut insert, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::unique("insert_drawing")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(&ask.name).strong());
            let size = ask.drawing.size;
            openecraft_panes::app::symbol_editor::drawing_size_rows(ui, size, &mut ask.scale, true);
            let fit = (area.width() / size.x.max(1e-3)).min(area.height() / size.y.max(1e-3));
            if ask.scale > fit * 1.0001 {
                ui.label(tr_fmt!("Larger than the drawing area of the page ({} x {} mm)", format!("{:.0}", area.width()), format!("{:.0}", area.height())));
                if ui.button(tr("Fit into the drawing area")).clicked() {
                    ask.scale = fit;
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                insert = ui.button(if ask.as_macro { tr("Next") } else { tr("Insert") }).clicked();
                cancel = ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        if cancel {
            self.drawing_insert = None;
        } else if insert {
            self.place_drawing(ctx);
        }
    }

    /// The drawing hangs at the pointer at the scale chosen until the next click; as a macro it gets its name first.
    fn place_drawing(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.drawing_insert.take().map(|ask| *ask) else { return };
        if ask.as_macro {
            match ask.drawing.into_macro(ask.scale, &ask.name) {
                Ok(m) => self.save_drawing_macro(m),
                Err(e) => self.notify_error(ctx, e),
            }
            return;
        }
        let layer = |kind| graphics::new_item_layer(&self.session.prj, &self.editor.active_layer, kind);
        let (shapes, texts) = (layer(graphics::GraphicKind::Shape), layer(graphics::GraphicKind::Text));
        self.editor.set_tool(Tool::Insert);
        self.editor.insert = Some(ask.drawing.into_clip(ask.scale, (&shapes, &texts)));
        self.editor.insert_macro = None;
        self.notify(ctx, tr_fmt!("Click into the page to place {}", ask.name));
    }

    // ------------------------------------------------------------------ navigators

    /// Does what the Layers pane asked.
    pub(super) fn layers_asked(&mut self, ctx: &egui::Context, out: LayersOut) {
        if out.import {
            self.io.open(ctx, crate::io::Purpose::SettingsScheme);
        }
        if let Some(json) = out.export {
            self.export(ctx, "layers.json".into(), (tr("Settings scheme (JSON)"), "json"), json);
        }
        for e in out.errors {
            self.notify_error(ctx, e);
        }
    }

    /// Does what the Connections pane asked.
    pub(super) fn connections_asked(&mut self, ctx: &egui::Context, out: ConnectionsOut) {
        if let Some((pg, id)) = out.jump {
            self.goto(pg, id);
        }
        if let Some(wires) = out.select {
            self.editor.selection = wires.iter().filter(|w| w.0 == self.session.page).map(|w| w.1).collect();
        }
        if let Some(ids) = out.place {
            self.editor.place_connections(ids);
            self.show_pane(Pane::Page);
        }
        if let Some(step) = out.plan {
            self.drawing_steps(ctx, vec![Step::Unplaced(step)]);
        }
        if let Some((wires, change)) = out.change {
            self.drawing_steps(ctx, vec![Step::Connections(wires, change)]);
        }
        if let Some((from, to)) = out.carry {
            self.drawing_steps(ctx, vec![Step::Run("carry_over_wire_number", serde_json::json!({ "from": from, "to": to }))]);
        }
        if let Some((pg, wid)) = out.define {
            if let Some(Done::Id(id)) = self.drawing_steps(ctx, vec![Step::NewConnDef(pg, wid)]).pop() {
                self.goto(pg, id);
            }
        }
    }

    /// Does what the Cables pane asked.
    pub(super) fn cables_asked(&mut self, ctx: &egui::Context, out: CablesOut) {
        if out.show_cables {
            self.show_cables = true;
        }
        if out.new_cable {
            let structure = structure::page_structure(&self.session.prj.pages[self.session.page]);
            if let Some(Done::Tag(tag)) = self.drawing_steps(ctx, vec![Step::NewCable(structure)]).pop() {
                self.editor.cable_target = tag;
            }
        }
        if let Some(tag) = out.draw {
            self.editor.cable_target = tag;
            self.editor.set_tool(Tool::CableDef);
        }
        if let Some(id) = out.rename { self.open_cable_rename(id); }
        let step = out.moved.and_then(|(tag, i, up)| Some((ops::core_step(&self.session.prj.cable(&tag)?.core_list(), i, up)?, tag)));
        if let Some(((core, before), cable)) = step {
            self.named_step(ctx, "move_cable_core", super::plugins_ui::move_args(serde_json::json!({ "cable": cable, "core": core }), before));
        }
        if let Some((name, args)) = out.command {
            let answer = self.named_step(ctx, name, args);
            if let Some(answer) = answer.filter(|_| name == "reassign_cores") {
                let text = openecraft_panes::app::cables_pane::reassigned(&self.session.prj, &self.session.analysis.connections, &answer);
                self.notify(ctx, text);
            }
        }
        if let Some((pg, id)) = out.jump {
            self.goto(pg, id);
        }
    }

    pub(super) fn device_action(&mut self, ctx: &egui::Context, tag: &str, action: DeviceAction) {
        match action {
            DeviceAction::Select => {
                self.editor.selection = self.session.prj.pages[self.session.page].symbols.iter().filter(|s| s.tag == tag).map(|s| s.id).collect();
            }
            DeviceAction::Place => self.place_device(ctx, tag),
            DeviceAction::PlaceAll => {
                if !self.place_open_functions(tag) {
                    self.notify(ctx, tr_fmt!("The parts of {} have no open function to place", tag));
                }
            }
            DeviceAction::StopPlacing => self.editor.place_tag = None,
            DeviceAction::Rename => self.rename_device = Some((tag.to_string(), tag.to_string())),
            DeviceAction::SelectPart => self.parts_ui.select_for(tag),
            DeviceAction::Delete => _ = self.named_step(ctx, "delete_device", serde_json::json!({ "tag": tag })),
        }
    }

    /// Exchanges the tags of the devices `a` and `b`; with functions on released pages the next revision is asked
    /// for first. Gives whether the exchange was made or asked for.
    pub(super) fn exchange_device_tags(&mut self, ctx: &egui::Context, a: &str, b: &str) -> bool {
        let released = placement_ops::exchange_released(&self.session.prj, a, b);
        let problem = placement_ops::exchange_problem(&self.session.prj, a, b);
        if problem.is_none() && released.can_start_revision() && self.remote.shared.is_none() {
            let (a, b) = (a.to_string(), b.to_string());
            self.ask_next_revision("exchange_device_tags", released, move |prj| {
                placement_ops::exchange_tags(prj, &a, &b);
                openecraft_core::netlist::ends::align_routes(prj);
                Ok(())
            });
            return true;
        }
        let done = self.named_step(ctx, "exchange_device_tags", serde_json::json!({ "tag": a, "other": b })).is_some();
        if done {
            self.notify_ok(ctx, tr_fmt!("{} and {} exchanged their tags", a, b));
        }
        done
    }

    /// The symbols placed next are functions of the device `tag`; one without a symbol hangs at the
    /// pointer: the function kept with its data, else the symbol of its part.
    fn place_device(&mut self, ctx: &egui::Context, tag: &str) {
        if !self.session.index.devices.contains_key(tag) {
            if let Some(kept) = openecraft_core::unplaced::stored(&self.session.prj).into_iter().find(|u| u.tag == tag) {
                return self.editor.place_item(openecraft_panes::app::unplaced_pane::payload(&kept));
            }
            let main = openecraft_core::parts::main_part(&self.session.prj, Some(&self.parts_db), tag).map(String::from);
            if let Some(number) = main {
                self.editor.set_tool(Tool::Select);
                self.arm_part(ctx, &number, None);
                // The device has the part already.
                self.editor.place_part = None;
            }
            if !matches!(self.editor.tool, Tool::Place(_)) {
                self.notify(ctx, tr_fmt!("Choose a symbol in the Insert center: it gets the tag {}", tag));
            }
        }
        self.editor.place_tag = Some(tag.to_string());
    }

    /// The next clicks place the open functions of the device `tag`, one each. Gives whether it has any.
    pub(super) fn place_open_functions(&mut self, tag: &str) -> bool {
        let open = openecraft_core::unplaced::open_functions(&self.session.prj, Some(&self.parts_db), tag);
        self.editor.place_in_sequence(open.iter().map(openecraft_panes::app::unplaced_pane::payload).collect());
        !open.is_empty()
    }

    /// Opens the dialog for new devices, with the next free tag in the structure of the page.
    pub(super) fn open_new_device(&mut self) {
        let structure = structure::page_structure(&self.session.prj.pages[self.session.page]);
        self.new_device = Some(NewDevice::new(&self.session.prj, &self.parts_db, structure));
    }

    /// Dialog for new devices without a symbol.
    pub(super) fn new_device_window(&mut self, ctx: &egui::Context) {
        let Some(mut new) = self.new_device.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("New device"), "new_device", None);
        let mut open = true;
        let mut asked = NewDeviceAsk::Nothing;
        window.open(&mut open).resizable(false).show(ctx, |ui| asked = new.ui(ui, &self.session.prj));
        match asked {
            // Esc closes the part selection first.
            NewDeviceAsk::Nothing if open && (!esc || new.picking) => {}
            NewDeviceAsk::Nothing | NewDeviceAsk::Cancel => return,
            NewDeviceAsk::SelectPart => {
                self.parts_ui.select_for(new.spec.first.trim());
                new.picking = true;
            }
            NewDeviceAsk::Create => match create_devices(&mut self.session, &self.parts_db, &new.spec) {
                Ok(tags) => {
                    self.show_pane(Pane::Navigator(LeftTab::Devices));
                    self.notify_ok(ctx, tr_fmt!("Created without a symbol: {}", tags.join(", ")));
                    return;
                }
                Err(e) => self.notify_error(ctx, e),
            },
        }
        self.new_device = Some(new);
    }

    /// Dialog to rename a device (all its functions).
    pub(super) fn rename_device_window(&mut self, ctx: &egui::Context) {
        let Some((old, mut new)) = self.rename_device.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Rename device"), "rename_device", None);
        let mut open = !esc;
        let mut done = false;
        let mut asked = None;
        let mut renamed = None;
        let can_rename = self.plugins.command("rename_device").is_some();
        let can_exchange = self.plugins.command("exchange_device_tags").is_some();
        let mut merge = false;
        let mut exchange = false;
        let may_start = self.remote.shared.is_none();
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(tr_fmt!("New tag for {}", old));
            let r = ui.text_edit_singleline(&mut new);
            // A device that has the tag already is joined, after the dialog said so: by a click, not by Enter.
            // A tag the plain rename takes (of a cable that shares it with a device) stays a rename.
            merge = placement_ops::meets_device(&self.session.prj, &old, new.trim()) && old.trim() == old && ops::rename_problem_split(&self.session.prj, &old, new.trim()).0.is_some();
            let (problem, released) = if merge {
                (placement_ops::merge_problem(&self.session.prj, &old, new.trim()), ops::rename_released(&self.session.prj, &old))
            } else {
                ops::rename_problem_split(&self.session.prj, &old, new.trim())
            };
            let offered = released.can_start_revision() && may_start;
            let problem = problem.or_else(|| (!released.is_empty() && !offered).then(|| released.message()));
            if offered {
                ui.weak(tr_fmt!("The pages {} are released: renaming asks to start the next revision.", released.names.join(", ")));
            }
            if let Some(p) = &problem {
                ui.colored_label(crate::style::error(), p);
            }
            if merge && problem.is_none() {
                ui.colored_label(crate::style::warning(), tr_fmt!("Device {} exists: {} joins it with its functions, parts and places.", new.trim(), old));
                ui.weak(tr("The description and the values of the existing device stay; only missing ones are filled in."));
                self.device_merge.show(ui, &self.session.prj, &old, new.trim());
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ok = problem.is_none() && can_rename;
            ui.horizontal(|ui| {
                let button = ui.add_enabled(ok, egui::Button::new(if merge { tr("Merge devices") } else { tr("Rename") }));
                let button = if can_rename { button } else { button.on_disabled_hover_text(tr("The plugin of this command is switched off")) };
                if (button.clicked() || (enter && ok && !merge)) && new.trim() != old {
                    if released.is_empty() {
                        renamed = Some(new.trim().to_string());
                    } else {
                        asked = Some((old.clone(), new.trim().to_string(), released.clone()));
                        done = true;
                    }
                }
                // The other answer to a tag in use: both devices stay.
                if merge && can_exchange && placement_ops::exchange_problem(&self.session.prj, &old, new.trim()).is_none() && ui.button(tr("Exchange tags")).on_hover_text(tr_fmt!("{} gets the tag {}, and the other way round", new.trim(), old)).clicked() {
                    exchange = true;
                }
                if ui.button(tr("Cancel")).clicked() {
                    done = true;
                }
            });
        });
        if exchange {
            done = self.exchange_device_tags(ctx, &old, new.trim());
        }
        // A rename that fails leaves the dialog open with what was typed.
        let take = if merge { self.device_merge.taken(&old, new.trim()) } else { Vec::new() };
        if let Some(text) = renamed {
            if !self.drawing_steps(ctx, vec![if merge { Step::MergeDevice(old.clone(), text, take.clone()) } else { Step::RenameDevice(old.clone(), text) }]).is_empty() {
                done = true;
            }
        }
        if let Some((old, new, released)) = asked {
            self.ask_next_revision("rename_device", released, move |prj| {
                if merge {
                    openecraft_core::device_merge::merge(prj, &old, &new, &take)?;
                } else {
                    ops::rename_device(prj, &old, &new);
                }
                openecraft_core::netlist::ends::align_routes(prj);
                Ok(())
            });
        }
        if open && !done {
            self.rename_device = Some((old, new));
        }
    }
}

#[cfg(test)]
mod tests;
