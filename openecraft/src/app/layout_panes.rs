use super::*;
pub(crate) use openecraft_panes::app::layout_panes::*;

impl App {
    /// Before the panes are drawn: whether the layout may change, and the assistants mark what is done in the 3D view.
    pub(super) fn layout_frame(&mut self) {
        self.panel_ui.shut = self.layout_outside();
        self.wiring_ui.follow = self.shell.checklist_follows;
        self.mounting_ui.follow = self.shell.checklist_follows;
        let workshop = self.pane_shown(Pane::WiringChecklist) || self.pane_shown(Pane::WiringWorkbench);
        if !workshop {
            self.panel_ui.done_wires.clear();
            self.panel_ui.done_items.clear();
        } else if self.mounting_ui.active {
            self.panel_ui.done_wires.clear();
            self.mounting_ui.sync(&self.session.prj, &mut self.panel_ui);
        } else {
            self.panel_ui.selection.clear();
            self.panel_ui.done_items.clear();
            self.wiring_ui.sync(&self.session.prj, &self.session.analysis, &mut self.panel_ui);
        }
    }

    /// Draws a view of the panel layout in a window of its own, on the copy of the project
    /// (`ViewCopy`): what it changed in a frame it may edit in is an edit that stays open, one undo step when the
    /// gesture ends; otherwise nothing is compared.
    pub(super) fn layout_view(&mut self, ctx: &egui::Context, view: impl FnOnce(&mut PanelUi, &mut Project, &openecraft_core::analysis::Analysis, &PartsDb)) {
        self.layout_view_as(super::frame_may_edit(ctx), view);
    }

    /// [`App::layout_view`] in a frame that `may_edit` or not.
    pub(super) fn layout_view_as(&mut self, may_edit: bool, view: impl FnOnce(&mut PanelUi, &mut Project, &openecraft_core::analysis::Analysis, &PartsDb)) {
        layout_view(&mut self.session, &mut self.view_copy, &mut self.panel_ui, &self.parts_db, may_edit, view);
    }

    /// After the panes: the requests of the panel layout and the assistants.
    pub(super) fn layout_requests(&mut self, ctx: &egui::Context, idx: &Index) {
        // Closed, the dialogs change nothing: no copy of the project (a drag on the page keeps its copy).
        if self.panel_ui.dialog_open() {
            self.layout_view(ctx, |v, prj, _, db| v.dialogs(ctx, prj, db));
        }
        if let Some(drop) = self.panel_ui.fetch_part.take() {
            self.fetch_enclosure(ctx, drop);
        }
        if let Some(drop) = self.panel_ui.drop_enclosure.take() {
            self.drop_enclosure(ctx, drop);
        }
        self.pv_properties(ctx);
        self.earthing_properties(ctx);
        if std::mem::take(&mut self.mounting_ui.export) {
            let content = openecraft_core::mounting::csv(&self.session.prj, self.mounting_ui.enclosure);
            self.export(ctx, "mounting.csv".into(), ("CSV", "csv"), content);
        }
        if std::mem::take(&mut self.wiring_ui.export) {
            let (prj, an) = (&self.session.prj, &self.session.analysis);
            let content = openecraft_core::wiring::csv(prj, &an.ends, &an.wiring, self.wiring_ui.order);
            self.export(ctx, "wiring.csv".into(), ("CSV", "csv"), content);
        }
        if std::mem::take(&mut self.panel_ui.show_schematic) {
            self.show_selection_in_schematic(ctx);
        }
        if let Some(tag) = self.panel_ui.goto_schematic.take() {
            let target = idx.devices.get(&tag).and_then(|d| d.mains.first().or(d.others.first()).or(d.auxs.first()).copied());
            if let Some(loc) = target {
                self.set_workspace(Workspace::Schematic);
                self.goto(loc.page, loc.sym_id);
            }
        }
        if let Some((ei, face, format)) = self.panel_ui.export.take() {
            if ei < self.session.prj.layout.enclosures.len() {
                let name = openecraft_core::production::nc_dxf::file_name(&self.session.prj, ei, face);
                match format {
                    NcFormat::Dxf => {
                        let content = openecraft_core::production::nc_dxf(&self.session.prj, ei, face);
                        self.export(ctx, format!("{name}.dxf"), (tr("DXF drawing"), "dxf"), content);
                    }
                    NcFormat::Dwg => {
                        let content = openecraft_dwg::dwg::nc_dwg(&self.session.prj, ei, face);
                        self.export_dwg(ctx, format!("{name}.dwg"), content);
                    }
                    NcFormat::Csv => {
                        let content = openecraft_core::production::nc_csv(&self.session.prj, ei, face);
                        self.export(ctx, format!("{name}_drilling.csv"), ("CSV", "csv"), content);
                    }
                }
            }
        }
        if let Some(id) = self.panel_ui.outline_file.take() {
            self.io.open(ctx, crate::io::Purpose::CutoutOutline(id));
        }
        if std::mem::take(&mut self.panel_ui.open_parts) {
            self.run(ctx, crate::commands::Cmd::PartsManagement);
        }
        if std::mem::take(&mut self.panel_ui.open_properties) {
            self.run(ctx, crate::commands::Cmd::LayoutProperties);
        }
        if let Some(id) = self.panel_ui.add_page.take() {
            self.add_page(PageKind::Mounting(id));
            self.set_workspace(Workspace::Schematic);
        }
    }

    /// Gives the cutout `id` the outline of a drawing.
    pub(super) fn cutout_outline(&mut self, ctx: &egui::Context, id: u64, bytes: &[u8]) {
        let Some(name) = self.session.prj.layout.enclosures.iter().find(|e| e.item(id).is_some()).map(|e| e.name.clone()) else { return };
        let done = openecraft_dwg::dwg::drawing_dxf(bytes).and_then(|dxf| {
            openecraft_panes::app::plugins_ui::run_named(&mut self.session, &self.plugins, "set_panel_item", serde_json::json!({ "enclosure": name, "id": id, "dxf": dxf }))
        });
        match done {
            Ok(_) => self.notify(ctx, tr("The cutout has the outline of the drawing")),
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
