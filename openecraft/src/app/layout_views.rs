//! Layout space › View › Saved views: the views of the 3D view kept in the project (roadmap F16.6).

use super::commands_ui::command_step;
use super::*;
use serde_json::{json, Value};

impl App {
    pub(super) fn layout_views_menu(&mut self, ui: &mut egui::Ui) {
        let may = self.cmd_enabled(Cmd::NewEnclosure);
        let layout = &self.session.prj.layout;
        let mut show = None;
        let mut step: Option<(&str, Value)> = None;
        for v in &layout.views {
            ui.horizontal(|ui| {
                let enclosure = layout.enclosures.iter().find(|e| e.id == v.enclosure).map(|e| e.name.as_str());
                let r = ui.add_enabled(enclosure.is_some(), egui::Button::new(&v.name)).on_hover_text(enclosure.unwrap_or_default());
                if r.on_disabled_hover_text(tr("The enclosure of this view is gone")).clicked() {
                    show = Some(v.id);
                }
                ui.add_enabled_ui(may, |ui| {
                    let tip = if v.home { tr("Home of the view cube goes to this view; click for the usual one") } else { tr("Home of the view cube is to go to this view") };
                    if icons::button(ui, if v.home { Icon::StarFilled } else { Icon::Star }, tip).clicked() {
                        step = Some(("set_layout_view", json!({ "view": v.name, "home": !v.home })));
                    }
                    if icons::button(ui, Icon::Close, tr("Delete this view")).clicked() {
                        step = Some(("delete_layout_view", json!({ "view": v.name })));
                    }
                });
            });
        }
        if layout.views.is_empty() {
            ui.weak(tr("No saved views yet."));
        }
        ui.separator();
        let args = self.panel_ui.layout_view_args(&self.session.prj, &self.view_name);
        let replaces = layout.views.iter().any(|v| v.name == self.view_name.trim());
        ui.add_enabled_ui(may && args.is_some(), |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.view_name).hint_text(tr("name")).desired_width(140.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let named = !self.view_name.trim().is_empty();
                let label = if replaces { tr("Replace") } else { tr("Save view") };
                let save = ui.add_enabled(named, egui::Button::new(label)).on_hover_text(tr("Keeps the 3D view as it is now under this name")).clicked();
                if let Some(args) = args.clone().filter(|_| named && (save || enter)) {
                    step = Some(("save_layout_view", args));
                }
            })
        })
        .response
        .on_disabled_hover_text(tr("Show an enclosure or a room in 3D to save its view"));
        if let Some(id) = show {
            self.panel_ui.show_layout_view(&self.session.prj, id);
            self.show_pane(Pane::LayoutView);
            ui.close();
        }
        if let Some((name, args)) = step {
            match command_step(&mut self.session, &self.plugins, name, args) {
                Ok(_) if name == "save_layout_view" => self.view_name.clear(),
                Ok(_) => {}
                Err(e) => self.notify_error(ui.ctx(), e),
            }
        }
    }
}

#[cfg(test)]
mod tests;
