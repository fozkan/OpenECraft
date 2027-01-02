use super::*;
use openecraft_core::forms::ReportRoot;
pub(crate) use openecraft_panes::app::navigator::*;

impl App {
    /// One navigator tab (a docked pane).
    #[allow(clippy::too_many_lines)]
    pub(super) fn navigator(&mut self, ui: &mut egui::Ui, idx: &Index, tab: LeftTab) {
        let sections = self.sections();
        match tab {
            LeftTab::Pages => {
                self.page_filter.follow(&self.session, ui.ctx());
                let def = self.shell.pane_views.shown(&self.plugins, &self.session.prj, ReportRoot::Page);
                if !pane_views::is_page_list(&def) {
                    // Back in the tree all pages are there again.
                    self.page_list.list_only(None);
                }
                let stamp = self.page_stamp();
                self.page_marks.follow(stamp);
                self.pages_toolbar(ui, &def);
                let env = PagesEnv {
                    area: self.session.prj.structures.work_area(&self.work_area).cloned(),
                    filter: self.page_filter.kept(),
                    scroll: self.scroll_nav,
                    limits: openecraft_panes::app::remote_ui::PageLimits {
                        shared: self.remote.shared.as_ref().filter(|_| self.current == crate::projects::MAIN),
                        sections,
                    },
                    view_only: self.view_only(),
                    copy_targets: self.copy_targets(),
                    can_paste: self.page_clip.is_some(),
                    hide_switched_off: self.shell.hide_switched_off,
                    stamp,
                };
                let out = if pane_views::is_page_list(&def) {
                    page_list_ui::page_list_pane(&mut self.session, &self.plugins, def, &mut self.page_marks, &mut self.page_list, &env, ui)
                } else {
                    pages_pane(&mut self.session, &self.plugins, def, &mut self.page_marks, &mut self.switched_off_ui.rows, &env, ui)
                };
                self.pages_asked(ui.ctx(), out);
            }
            LeftTab::Devices => {
                let (placing, selected) = (self.editor.place_tag.clone(), self.tree_tag());
                let can_create = self.cmd_enabled(Cmd::NewDevice);
                let out = self.devices_pane.ui(ui, &self.session, idx, &self.work_area, placing.as_deref(), selected.as_deref(), self.scroll_nav, &sections, can_create);
                if let Some((tag, a)) = out.menu {
                    self.device_action(&ui.ctx().clone(), &tag, a);
                }
                if out.new_device {
                    self.run(&ui.ctx().clone(), Cmd::NewDevice);
                }
                if let Some(view) = out.view {
                    self.shell.pane_views.choose(&ReportRoot::Device, view);
                    ui.ctx().request_repaint();
                }
                if let Some((pg, id)) = out.jump {
                    self.goto(pg, id);
                }
            }
            LeftTab::Review => {
                let user = self.user_name();
                let out = super::review_ui::review_pane(&mut self.session, &mut self.editor, &mut self.review_ui, &user, ui);
                self.review_asked(ui.ctx(), out);
            }
            LeftTab::Connections => {
                let can = self.plugins.command("add_connection_definition").is_some();
                let out = self.connections_pane.ui(ui, &self.session, can);
                self.connections_asked(ui.ctx(), out);
            }
            LeftTab::Cables => {
                let target = self.editor.cable_target.clone();
                let can = openecraft_panes::app::cables_pane::CablesCan { add: self.plugins.command("add_cable").is_some(), rename: self.can_rename_cable(), cores: self.plugins.command("assign_core").is_some(), target: &target, sections: &sections };
                let out = self.cables_pane.ui(ui, &self.session, &can);
                self.cables_asked(ui.ctx(), out);
            }
            LeftTab::Layers => {
                let out = super::drawing_ui::layers_pane(&mut self.session, &self.plugins, &mut self.editor, ui);
                self.layers_asked(ui.ctx(), out);
            }
            LeftTab::Check => {
                let user = self.user_name();
                let out = super::check_ui::check_pane(&mut self.session, &self.plugins, &mut self.check_ui, &self.editor.selection, &user, ui);
                self.check_asked(ui.ctx(), out);
            }
            LeftTab::Unplaced => {
                let out = self.unplaced_pane.ui(ui, &self.session, &self.parts_db, &sections);
                self.places_action(&ui.ctx().clone(), out);
            }
            LeftTab::Plc => {
                let out = self.plc_pane.ui(ui, &self.session, &sections);
                self.places_action(&ui.ctx().clone(), out);
            }
            LeftTab::Harnesses => {
                let out = self.harnesses_pane.ui(ui, &self.session, &self.editor.selection);
                self.harnesses_asked(out);
            }
            LeftTab::Strips => {
                let can_add = self.cmd_enabled(Cmd::NewTerminalStrip);
                let out = self.strips_pane.ui(ui, &self.session, can_add, &sections);
                self.places_action(&ui.ctx().clone(), out.places);
                if let Some((def, columns)) = out.columns {
                    match pane_views::set_columns(&mut self.session, &self.plugins, &def, columns) {
                        Ok(name) => self.shell.pane_views.choose(&def.root, &name),
                        Err(e) => self.notify_error(ui.ctx(), e),
                    }
                }
                if out.new_strip {
                    self.run(&ui.ctx().clone(), Cmd::NewTerminalStrip);
                }
                if let Some(tag) = out.spare {
                    self.add_spare_terminal(&ui.ctx().clone(), &tag);
                }
                if let Some(tag) = out.generate {
                    let mut dialog = openecraft_panes::app::terminal_gen_ui::GenerateUi::new(&tag);
                    dialog.project = Some(self.current);
                    self.eng.generate = Some(dialog);
                }
            }
        }
    }

    /// The commands above the page list, run by the window; `def`: the view it shows.
    fn pages_toolbar(&mut self, ui: &mut egui::Ui, def: &openecraft_core::forms::ViewDef) {
        let (by_structure, list) = (def.name == "pages_by_structure", pane_views::is_page_list(def));
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                self.icon_cmd(ui, Cmd::NewSchematicPage);
                self.icon_cmd(ui, Cmd::NewSection);
                self.icon_cmd(ui, Cmd::PageProperties);
                if icons::toggle_button(ui, Icon::List, tr("Show as list"), list).clicked() {
                    self.shell.pane_views.switch_page_list(&self.plugins, &self.session.prj);
                    ui.ctx().request_repaint();
                }
                if !list && icons::toggle_button(ui, Icon::Tree, tr("Group the pages by structure"), by_structure).clicked() {
                    self.shell.pane_views.choose(&ReportRoot::Page, if by_structure { "pages" } else { "pages_by_structure" });
                    ui.ctx().request_repaint();
                }
                self.icon_cmd(ui, Cmd::MovePageUp);
                self.icon_cmd(ui, Cmd::MovePageDown);
                self.icon_cmd(ui, Cmd::RenumberPages);
                if let Some(name) = page_filter_ui::filter_choice(ui, &self.session.prj, &self.page_filter, tr("Lists and turns only the pages of a working section; the page open is always listed")) {
                    self.shell.page_filter.clone_from(&name);
                    self.page_filter = page_filter_ui::PageFilter::new(name);
                    ui.ctx().request_repaint();
                }
            });
        });
    }

    /// Does what the Pages pane asked; the drop of a page or section, which may go to the window of another project.
    fn pages_asked(&mut self, ctx: &egui::Context, out: PagesOut) {
        if let Some(e) = out.error {
            self.notify_error(ctx, e);
        }
        if let Some((def, columns)) = out.columns {
            match pane_views::set_columns(&mut self.session, &self.plugins, &def, columns) {
                Ok(name) => self.shell.pane_views.choose(&def.root, &name),
                Err(e) => self.notify_error(ctx, e),
            }
        }
        let dropped = self.page_drop(&out.painter, &out.probe);
        match out.action.or(dropped) {
            PageAction::Goto(i) => self.goto_page(i, 0),
            PageAction::SwitchedOff(id) => self.open_switched_off_page(id),
            PageAction::Properties(i) => self.page_props = Some(i),
            PageAction::Lock(target, true) => {
                self.save_remote(vec![target]);
            }
            PageAction::Lock(target, false) => self.remote.lock(vec![target]),
            PageAction::Table => self.open_table(openecraft_core::tables::TableKind::Pages, ""),
            PageAction::Section(a) => self.section_action(ctx, a),
            PageAction::Structure(i, to) => self.ask_page_move(ctx, i, &to),
            PageAction::Rename(level, id) => {
                self.structure_ui.entry(self.current).or_default().ask_rename(level, &id);
                self.show_pane(Pane::Tool(ToolPane::Structure));
            }
            PageAction::Run(i, cmd) => {
                self.goto_page(i, 0);
                self.run(ctx, cmd);
            }
            PageAction::ListOnly(pages) => {
                self.page_list.list_only(Some(self.page_ids(&pages).into_iter().collect()));
                if !pane_views::is_page_list(&self.shell.pane_views.shown(&self.plugins, &self.session.prj, ReportRoot::Page)) {
                    self.shell.pane_views.switch_page_list(&self.plugins, &self.session.prj);
                }
                ctx.request_repaint();
            }
            PageAction::Preview(pages) => {
                self.page_preview.show(self.page_ids(&pages), &self.page_marks);
                self.show_pane(Pane::Tool(ToolPane::PagePreview));
            }
            PageAction::CopyTo(i, to) => {
                if let Some(id) = self.session.prj.pages.get(i).map(|p| p.id) {
                    self.copy_pages_to(ctx, &[id], to);
                }
            }
            // The marks are the pane's own.
            PageAction::Mark(..) | PageAction::None => {}
        }
    }

    fn page_ids(&self, pages: &[usize]) -> Vec<u64> {
        pages.iter().filter_map(|&i| self.session.prj.pages.get(i)).map(|p| p.id).collect()
    }
}

impl App {
    /// The views a navigator pane can show, and the copy of the one shown into the project.
    pub(super) fn view_menu(&mut self, ui: &mut egui::Ui, tab: LeftTab) {
        let roots: Vec<ReportRoot> = pane_views::roots(tab).collect();
        if roots.is_empty() {
            return;
        }
        ui.menu_button(tr("Choose view"), |ui| {
            for root in &roots {
                if roots.len() > 1 {
                    ui.weak(match root {
                        ReportRoot::PlugContact => tr("Plugs"),
                        ReportRoot::PlugSide => root.title(),
                        _ => tr("Terminal strips"),
                    });
                }
                let shown = self.shell.pane_views.shown(&self.plugins, &self.session.prj, root.clone());
                for def in pane_views::offered(&self.plugins, &self.session.prj, root) {
                    if ui.radio(def.name == shown.name, pane_views::title(&def)).on_hover_text(&def.name).clicked() {
                        self.shell.pane_views.choose(root, &def.name);
                        ui.ctx().request_repaint();
                        ui.close();
                    }
                }
                let can = self.plugins.command("define_view").is_some() && self.plugins.view_of(&self.session.prj, &shown.name).is_some();
                let copy = ui.add_enabled(can, egui::Button::new(tr("Copy to project"))).on_hover_text(tr("Copies the view shown into the project, where the command define_view changes it, and shows the copy"));
                if copy.on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                    match pane_views::copy_to_project(&mut self.session, &self.plugins, &shown) {
                        Ok(name) => self.shell.pane_views.choose(root, &name),
                        Err(e) => self.notify_error(ui.ctx(), e),
                    }
                    ui.ctx().request_repaint();
                    ui.close();
                }
                ui.separator();
            }
        });
    }
}

impl App {
    /// The table *Edit in table* of the pane menu opens for a navigator.
    pub(super) fn navigator_table(tab: LeftTab) -> Option<openecraft_core::tables::TableKind> {
        use openecraft_core::tables::TableKind;
        match tab {
            LeftTab::Pages => Some(TableKind::Pages),
            LeftTab::Devices => Some(TableKind::Devices),
            LeftTab::Connections => Some(TableKind::Connections),
            LeftTab::Cables => Some(TableKind::Cables),
            LeftTab::Plc => Some(TableKind::Plc),
            LeftTab::Strips => Some(TableKind::Terminals),
            _ => None,
        }
    }

    /// Opens Edit in table with a kind of rows (and a filter).
    pub(super) fn open_table(&mut self, kind: openecraft_core::tables::TableKind, filter: &str) {
        self.tables_ui.show(kind, filter);
        self.show_pane(Pane::Tool(ToolPane::Tables));
    }
}

impl App {
    pub(super) fn places_action(&mut self, ctx: &egui::Context, out: openecraft_panes::app::plc_pane::PlacesOut) {
        if let Some((page, id)) = out.jump {
            self.goto(page, id);
        }
        if let Some(p) = out.place {
            self.editor.place_item(p);
        }
        if let Some(id) = out.delete {
            self.named_step(ctx, "delete_unplaced_function", serde_json::json!({ "id": id }));
        }
        self.editor.place_in_sequence(out.place_all);
    }
}
