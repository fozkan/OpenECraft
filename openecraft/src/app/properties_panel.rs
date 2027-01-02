use super::*;
use openecraft_ui::ui_kit;
pub(crate) use openecraft_panes::app::properties_panel::*;
use openecraft_panes::app::remote_ui::PageLimits;

impl App {
    /// F2 and a double click: the Properties pane when it is shown in the workspace
    /// (with a frame until the next click), otherwise a window beside the pointer.
    pub(super) fn open_properties(&mut self, ctx: &egui::Context) {
        if crate::dock::visible(&self.dock).contains(&Pane::Properties) || self.floating.contains(&Pane::Properties) {
            self.focus_pane = Some(Pane::Properties);
            return;
        }
        // In a window of its own, on another monitor perhaps: that one comes to the front.
        if self.shell.windows.find(Pane::Properties).is_some() {
            self.show_pane(Pane::Properties);
            self.focus_pane = Some(Pane::Properties);
            return;
        }
        if self.shell.hidden.contains(Pane::Properties) {
            self.show_pane(Pane::Properties);
            return;
        }
        if !self.props_window {
            let screen = ctx.content_rect();
            let size = egui::vec2(380.0, 520.0);
            self.props_at = match ctx.pointer_latest_pos().filter(|p| screen.contains(*p)) {
                // Beside the pointer (the double-clicked symbol), inside the window.
                Some(p) => egui::pos2((p.x + 32.0).min(screen.right() - size.x - 8.0).max(screen.left()), (p.y - 40.0).min(screen.bottom() - size.y - 8.0).max(screen.top() + 40.0)),
                None => screen.center() - size / 2.0,
            };
        }
        self.props_window = true;
    }

    /// The Properties pane with the routing of the next connection symbol, shown again
    /// when it was closed, without taking the keyboard from the page.
    pub(super) fn show_symbol_tool_properties(&mut self) {
        // Hidden to an edge it stays there: the user shows it from its tab.
        // In a window of its own it is shown there: the page keeps the front and the keys.
        let shown = crate::dock::visible(&self.dock).contains(&Pane::Properties) || self.floating.contains(&Pane::Properties) || self.shell.windows.find(Pane::Properties).is_some();
        if shown || self.shell.hidden.contains(Pane::Properties) || self.side_panels.is_manually_hidden(crate::dock::Edge::Right) {
            return;
        }
        let active = self.active_pane;
        self.show_pane(Pane::Properties);
        self.active_pane = active;
    }

    /// The properties of the selection in a window beside the page (F2, double click).
    pub(super) fn properties_float_window(&mut self, ctx: &egui::Context) {
        if !self.props_window {
            return;
        }
        let idx = std::mem::take(&mut self.session.index);
        let (window, esc) = self.dialogs.window(ctx, tr("Properties"), "properties", Some(self.props_at));
        let mut open = !esc;
        let mut own_window = false;
        let mut out = PropertiesOut::default();
        let frame = ui_kit::floating_frame(&ctx.global_style());
        window.frame(frame).open(&mut open).default_size([380.0, 560.0]).min_width(320.0).show(ctx, |ui| {
            if self.own_windows {
                own_window = icons::text_button(ui, Icon::Float, tr("Open in new window")).on_hover_text(tr("Show the pane in a window of its own, to move to another monitor and maximize")).clicked();
                ui.separator();
            }
            egui::ScrollArea::vertical().id_salt("props_window").auto_shrink([false, false]).show(ui, |ui| out = properties_pane(self.properties_state(), &idx, ui));
        });
        self.session.index = idx;
        self.properties_asked(ctx, out);
        self.props_window = open && !own_window;
        if own_window {
            self.open_in_window(Pane::Properties);
        }
    }

    /// What the Properties pane draws on.
    pub(super) fn properties_state(&mut self) -> PropertiesState<'_> {
        let (editable, view_only) = (self.page_takes_graphics(), self.view_only());
        let (sections, outside) = (self.limits().collect(), self.selection_outside());
        let commands = if self.editor.selection.len() > 1 { SEVERAL_COMMANDS.map(|c| self.command_state(c)).into() } else { Vec::new() };
        PropertiesState {
            session: &mut self.session,
            plugins: &self.plugins,
            parts_db: &self.parts_db,
            macro_lib: &self.macro_lib,
            editor: &mut self.editor,
            tab: &mut self.props_tab,
            grids: &mut self.properties_ui,
            project: self.current,
            tab_step: self.tab_step.filter(|step| step.0 == super::commands_ui::Tabbed::Properties).map(|step| step.1),
            limits: PageLimits { shared: self.remote.shared.as_ref().filter(|_| self.current == crate::projects::MAIN), sections },
            outside,
            mounting_defaults: &self.shell.mounting_defaults,
            model_defaults: &self.shell.model_defaults,
            editable,
            view_only,
            commands,
            asked: PropertiesOut::default(),
        }
    }

    /// Does what the Properties pane asked.
    pub(super) fn properties_asked(&mut self, ctx: &egui::Context, out: PropertiesOut) {
        for message in out.messages {
            self.post(ctx, message);
        }
        if out.tab_stepped {
            self.tab_step = None;
        }
        if let Some(page) = out.page_props {
            self.page_props = Some(page);
        }
        if let Some(cable) = out.rename_cable {
            self.open_cable_rename(cable);
        }
        if let Some(tags) = out.rename_device {
            self.rename_device = Some(tags);
        }
        if let Some(picker) = out.replace_symbol {
            self.replace_symbol = Some(picker);
        }
        if out.align_core_labels {
            self.start_core_label_alignment();
        }
        match out.part {
            Some(PartAsk::Show(number)) => self.parts_ui.show_part(&number, true),
            Some(PartAsk::Select(tag)) => self.parts_ui.select_for(&tag),
            Some(PartAsk::Replace(tag, number)) => self.parts_ui.replace_for(&tag, &number),
            Some(PartAsk::Terminals(strip, terminals)) => self.parts_ui.terminals_for(&strip, terminals),
            None => {}
        }
        if let Some(tag) = out.focus_device {
            self.focus_device(&tag, false);
        }
        if let Some(cmd) = out.run {
            self.run(ctx, cmd);
        }
        if let Some((page, id)) = out.jump {
            self.goto(page, id);
        }
    }
}

#[cfg(test)]
mod tests;
