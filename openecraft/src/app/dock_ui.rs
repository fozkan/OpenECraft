use super::*;
use super::after_files::Need;
use crate::dock::{self, Pane, ToolPane};
use crate::page_views::Place;
use openecraft_core::engine::Origin;
use openecraft_core::text_fields;
pub(crate) use openecraft_panes::app::dock_ui::*;


impl App {
    /// The panes of the workspace as the user arranged them.
    pub(super) fn docked(&mut self, ui: &mut egui::Ui, idx: &Index) {
        self.side_panels.sync(&mut self.dock, &self.shell.panel_auto_hide);
        let edges = self.edge_tabs(ui);
        let mut tree = std::mem::replace(&mut self.dock, egui_tiles::Tree::empty(egui::Id::unique("dock_swap")));
        let request = self.tree_ui(ui, idx, &mut tree, None);
        if tree.root().is_none() || dock::panes(&tree).is_empty() {
            tree = dock::default_tree_for(self.workspace);
        }
        self.dock = tree;
        // A click on a tab shows another document: keys and the status bar follow it.
        if !self.floating.contains(&self.active_doc) && self.shell.windows.find(self.active_doc).is_none() {
            self.active_doc = dock::shown_document(&self.dock, self.active_doc);
        }
        if let Some(r) = request {
            self.pane_request(r, None);
        }
        if self.side_panels.sync(&mut self.dock, &self.shell.panel_auto_hide) {
            ui.ctx().request_repaint();
        }
        self.edge_peek(ui.ctx(), idx, edges);
    }

    /// Draws a tree of panes: the main window's (`host` `None`) or a window's of panes.
    pub(super) fn tree_ui(&mut self, ui: &mut egui::Ui, idx: &Index, tree: &mut egui_tiles::Tree<Pane>, host: Option<u32>) -> Option<PaneRequest> {
        // In a window every pane can be closed: the main window keeps the documents.
        let documents = if host.is_some() { 2 } else { dock::panes(tree).iter().filter(|p| p.is_document()).count() };
        let windows = self.shell.windows.ids();
        let was = self.in_dock;
        self.in_dock = true;
        let own_drop = ui.ctx().data(|d| d.get_temp::<bool>(tree.id().with(OWN_DROP))).unwrap_or(false);
        let mut behavior = Docked { app: self, idx, request: None, documents, compact: Vec::new(), room: Vec::new(), host, windows, own_drop };
        // The frame between the panes: each pane a card of its own.
        let tones = crate::style::tones(ui.visuals());
        egui::Frame::new().fill(tones.frame).inner_margin(PANE_GAP / 2.0).show(ui, |ui| tree.ui(&mut behavior, ui));
        let request = behavior.request.take();
        self.in_dock = was;
        let request = request.or_else(|| self.drop_aids(ui.ctx(), tree, host));
        // egui_tiles shows the grab hand over tabs, which Windows draws as the move cross.
        ui.ctx().output_mut(|o| {
            if o.cursor_icon == egui::CursorIcon::Grab {
                o.cursor_icon = egui::CursorIcon::Default;
            }
        });
        request
    }

    /// The docking aids while a tab is dragged (`tree_ui`): the marker cross over the tabs
    /// under the pointer, where the pane docks when let go on a marker, and with Ctrl
    /// held, or let go outside the window, the pane undocked into a window of its own
    /// (with Ctrl floating in the editor without windows of their own). egui_tiles drops the pane first; a drop of the aids moves
    /// it on from there.
    pub(super) fn drop_aids(&mut self, ctx: &egui::Context, tree: &mut egui_tiles::Tree<Pane>, host: Option<u32>) -> Option<PaneRequest> {
        let key = tree.id().with(OWN_DROP);
        let (Some(dragged), Some(pos)) = (tree.dragged_id(ctx), ctx.input(|i| i.pointer.interact_pos())) else {
            ctx.data_mut(|d| d.remove::<bool>(key));
            return None;
        };
        let released = ctx.input(|i| i.pointer.any_released());
        let ctrl = ctx.input(|i| i.modifiers.command);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, key));
        let visuals = ctx.global_style().visuals.clone();
        let tones = crate::style::tones(&visuals);
        let accent = visuals.selection.stroke.color;
        let pane = tree.tiles.get_pane(&dragged).copied();
        let mut own = false;
        let mut request = None;
        // Dragged out of the window it leaves it, onto another monitor for example.
        let outside = self.own_windows && !ctx.content_rect().contains(pos);
        if let Some(undock) = pane.filter(|_| ctrl || outside).and_then(|p| self.undock_request(ctx, tree, p, host)) {
            // Where the window opens: its title bar under the pointer.
            own = true;
            let size = match undock {
                PaneRequest::Undock(_, g) => egui::vec2(g.size[0], g.size[1]),
                _ => egui::vec2(480.0, 320.0),
            };
            undock_outline(&painter, pos, size, accent);
            if released {
                request = Some(undock);
            }
        } else if let Some((target, rect)) = dock::drop_target(tree, dragged, pos).and_then(|t| tree.tiles.rect(t).map(|r| (t, r))) {
            let hit = dock::marker_at(rect, pos);
            if let Some(m) = hit {
                own = true;
                let room = dock::marker_preview(rect, m);
                painter.rect(room, 2.0, accent.gamma_multiply(0.3), egui::Stroke::new(2.0, accent), egui::StrokeKind::Inside);
            }
            for (m, r) in dock::markers(rect) {
                let on = hit == Some(m);
                painter.rect(r, 4.0, if on { tones.accent_soft } else { tones.card }, egui::Stroke::new(1.0, if on { accent } else { tones.card_border }), egui::StrokeKind::Inside);
                // The room the pane takes, drawn small in the marker.
                let inner = r.shrink(5.0);
                painter.rect_stroke(inner, 1.0, egui::Stroke::new(1.0, visuals.weak_text_color()), egui::StrokeKind::Inside);
                painter.rect_filled(dock::marker_preview(inner, m), 1.0, if on { accent } else { tones.accent_fg.gamma_multiply(0.7) });
            }
            if released {
                if let Some(m) = hit {
                    dock::dock_at(tree, dragged, target, m);
                    if let Some(p) = pane {
                        self.active_pane = Some(p);
                    }
                }
            }
        }
        ctx.data_mut(|d| {
            if released {
                d.remove::<bool>(key);
            } else {
                d.insert_temp(key, own);
            }
        });
        request
    }

    /// What Ctrl and a drag of `pane` out of `tree` does when let go: a window of its own
    /// where it was let go, else floating in the editor (the main window); `None` where
    /// the pane menu offers neither.
    pub(super) fn undock_request(&self, ctx: &egui::Context, tree: &egui_tiles::Tree<Pane>, pane: Pane, host: Option<u32>) -> Option<PaneRequest> {
        if self.own_windows && !matches!(pane, Pane::Project(_)) && (host.is_some() || pane == Pane::Page || dock::can_close(tree, pane)) {
            return can_undock(tree, pane, host).then(|| PaneRequest::Undock(pane, undock_place(ctx, pane)));
        }
        (host.is_none() && dock::can_close(tree, pane)).then_some(PaneRequest::Float(pane))
    }

    /// The pane in use that *Pane in new window* takes out of its window, `None` while there
    /// is none that may leave it.
    pub(super) fn pane_for_window(&self) -> Option<Pane> {
        if let Some(p) = self.active_pane.filter(|p| self.floating.contains(p)) {
            return Some(p);
        }
        let (pane, window) = self.tab_group_pane()?;
        let host = (window != crate::pane_windows::MAIN_WINDOW).then_some(window);
        self.pane_tree(window).is_some_and(|tree| can_undock(tree, pane, host)).then_some(pane)
    }

    /// Does what the pane menu of the main window (`host` `None`) or of a window of
    /// panes asked for.
    pub(super) fn pane_request(&mut self, request: PaneRequest, host: Option<u32>) {
        match request {
            PaneRequest::Show(p) => self.show_pane(p),
            PaneRequest::Float(p) => {
                dock::close(&mut self.dock, p);
                if dock::find(&self.dock, p).is_none() {
                    self.shell.placement.set(p, true);
                    self.show_pane(p);
                }
            }
            // The page is never closed: its window's close button puts it back.
            PaneRequest::Close(Pane::Page) if host.is_some() => {
                self.shell.windows.back(&mut self.dock, Pane::Page);
                self.show_pane(Pane::Page);
            }
            PaneRequest::Close(p) if host.is_some() => self.shell.windows.remove(p),
            PaneRequest::Close(p) => dock::close(&mut self.dock, p),
            PaneRequest::Help(p) => self.help_for(p),
            PaneRequest::AddNew(p, new) => {
                self.projects.open_for(new, self.current);
                let tree = match host {
                    None => Some(&mut self.dock),
                    Some(id) => self.shell.windows.get_mut(id).map(|w| &mut w.tree),
                };
                if let Some(tree) = tree {
                    dock::add_beside(tree, p, new);
                }
            }
            PaneRequest::Split(p, dir) => {
                let tree = match host {
                    None => Some(&mut self.dock),
                    Some(id) => self.shell.windows.get_mut(id).map(|w| &mut w.tree),
                };
                if let Some(tree) = tree {
                    dock::split(tree, p, dir);
                }
            }
            PaneRequest::NewWindow(p) => self.open_in_window(p),
            PaneRequest::Undock(p, at) => {
                let before = self.shell.windows.ids();
                self.open_in_window(p);
                // A new window opens where the pane was let go.
                if let Some(w) = self.shell.windows.find(p).filter(|id| !before.contains(id)).and_then(|id| self.shell.windows.get_mut(id)) {
                    w.geometry = Some(at);
                }
            }
            PaneRequest::MoveTo(p, id) => {
                if self.shell.windows.move_to(&mut self.dock, p, id) {
                    self.raise_window = Some(id);
                }
            }
            PaneRequest::Back(p) => {
                self.shell.windows.back(&mut self.dock, p);
                self.show_pane(p);
            }
            PaneRequest::Hide(p) => self.hide_pane(p),
            PaneRequest::AutoHideSide(p, edge, hide) => {
                self.shell.panel_auto_hide.set(p, edge, hide);
                if !hide {
                    self.side_panels.clear_manual(edge);
                }
            }
        }
        self.side_panels.sync(&mut self.dock, &self.shell.panel_auto_hide);
    }

    /// Panes shown as windows, opening at the right of the editor; Dock puts them into
    /// the workspace (and they open docked from then on).
    pub(super) fn floating_panes(&mut self, ctx: &egui::Context) {
        if self.closed {
            // Without a project the panes of the project wait; the windows of panes too, so
            // that their free panes float (`show_pane`).
            self.floating.retain(|p| !crate::commands::pane_needs_project(*p) && dock::find(&self.dock, *p).is_none());
        } else {
            // A pane docked in the workspace switched to is shown there only.
            self.floating.retain(|p| dock::find(&self.dock, *p).is_none() && self.shell.windows.find(*p).is_none() && !self.shell.hidden.contains(*p));
        }
        let idx = std::mem::take(&mut self.session.index);
        let screen = ctx.content_rect();
        for (i, pane) in self.floating.clone().into_iter().enumerate() {
            let mut open = true;
            let mut dock_back = false;
            let mut own_window = false;
            let title = self.pane_title(pane).text().to_string();
            let id = egui::Id::unique(("floating", pane));
            let [w, h] = match pane {
                Pane::Tool(t) => t.window_size(),
                _ => [640.0, 440.0],
            };
            let size = egui::vec2(w.min(screen.width() * 0.9), h.min(screen.height() * 0.8));
            // Over the right side of the editor (the Insert center and the properties),
            // so that the page stays visible; anchored by the left-top corner so resizing
            // keeps the left edge fixed. Old RIGHT_TOP states are converted once.
            let offset = egui::vec2(-24.0, 24.0) * (i % 8) as f32;
            let at = egui::pos2((screen.right() - 16.0 - size.x + offset.x).max(screen.left()), screen.top() + 140.0 + offset.y);
            let layer = egui::LayerId::new(egui::Order::Middle, id);
            if let Some(area) = egui::AreaState::load(ctx, id).filter(|area| area.pivot != egui::Align2::LEFT_TOP) {
                let left_top = if area.size.is_some() { area.left_top_pos() } else { at };
                ctx.memory_mut(|mem| mem.areas_mut().set_state(layer, egui::AreaState { pivot: egui::Align2::LEFT_TOP, pivot_pos: Some(left_top), ..area }));
            }
            if self.raise == Some(pane) {
                self.raise = None;
                ctx.move_to_top(layer);
            }
            let max = egui::vec2(screen.width() * 0.95, screen.height() * 0.9);
            let can_dock = !self.closed || self.shell.windows.find(pane).is_none();
            let mut content_top = 0.0;
            let resp = egui::Window::new(title).id(id).open(&mut open).collapsible(false).default_size(size).max_size(max).constrain(true).default_pos(at).show(ctx, |ui| {
                content_top = ui.cursor().top();
                // A pane of a window of panes waits there for a project.
                if can_dock {
                    ui.horizontal(|ui| {
                        if icons::text_button(ui, Icon::Panes, tr("Dock")).on_hover_text(tr("Put the pane back into the workspace")).clicked() {
                            dock_back = true;
                        }
                        if self.own_windows && icons::text_button(ui, Icon::Float, tr("Open in new window")).on_hover_text(tr("Show the pane in a window of its own, to move to another monitor and maximize")).clicked() {
                            own_window = true;
                        }
                        if let Pane::Navigator(tab) = pane {
                            self.view_menu(ui, tab);
                        }
                    });
                    ui.separator();
                }
                self.pane_ui(ui, pane, &idx);
            });
            if can_dock {
                if let Some(win) = resp {
                    let rect = win.response.rect;
                    let title_rect = egui::Rect::from_min_max(rect.min, egui::pos2((rect.right() - 28.0).max(rect.left()), content_top.max(rect.top())));
                    let at = ctx.input(|i| if i.pointer.button_double_clicked(egui::PointerButton::Primary) { i.pointer.interact_pos() } else { None });
                    // Not through a window or a menu that lies over the title bar.
                    if at.is_some_and(|p| title_rect.contains(p) && ctx.layer_id_at(p) == Some(win.response.layer_id)) {
                        dock_back = true;
                    }
                }
            }
            if own_window {
                self.open_in_window(pane);
            } else if !open || dock_back {
                self.floating.retain(|p| *p != pane);
                if !open {
                    // The flag that asked for the pane would open it again next frame.
                    self.forget_request(pane);
                }
                if dock_back {
                    self.shell.placement.set(pane, false);
                    self.show_pane(pane);
                }
            }
        }
        self.session.index = idx;
    }

    /// The content of a pane.
    pub(super) fn pane_content(&mut self, ui: &mut egui::Ui, pane: Pane, idx: &Index) {
        // Clicks make a pane the active one: keys go to the document worked in.
        let pressed = ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(ui.max_rect());
        if pressed {
            self.active_pane = Some(pane);
            self.focus_pane = None;
            if pane.is_document() {
                self.active_doc = pane;
            }
        }
        if self.focus_pane == Some(pane) {
            ui.painter().rect_stroke(ui.max_rect().shrink(1.0), 2.0, ui.visuals().selection.stroke, egui::StrokeKind::Inside);
        }
        // Without a project the panes of the project stay in their places, empty.
        if self.closed && crate::commands::pane_needs_project(pane) {
            let rect = ui.max_rect();
            if pane.is_document() {
                ui.painter().rect_filled(rect, 0.0, crate::style::tones(ui.visuals()).header);
            }
            let color = ui.visuals().weak_text_color();
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, tr("No project is open"), egui::TextStyle::Body.resolve(ui.style()), color);
            ui.allocate_rect(rect, egui::Sense::hover());
            return;
        }
        match pane {
            Pane::Page | Pane::PageView(_) => {
                let back = self.enter_page_view(pane, pressed);
                self.page_pane(ui, idx);
                self.leave_page_view(back);
            }
            Pane::Project(_) => self.page_pane(ui, idx),
            Pane::LayoutView => super::layout_panes::layout_view_pane(&mut self.session, &mut self.view_copy, &mut self.panel_ui, &self.parts_db, ui),
            Pane::WiringWorkbench => {
                let hidden = &mut self.shell.workbench_details_hidden;
                for e in super::layout_panes::wiring_workbench_pane(&mut self.session, &self.plugins, &mut self.mounting_ui, &mut self.wiring_ui, &mut self.panel_ui, hidden, ui) {
                    self.notify_error(ui.ctx(), e);
                }
            }
            Pane::LightingView => {
                if let Some(e) = super::lighting_ui::lighting_view_pane(&mut self.session, &self.plugins, &mut self.lighting, ui) {
                    self.notify_error(ui.ctx(), e);
                }
            }
            pane => {
                egui::Frame::new().inner_margin(4).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    match pane {
                        Pane::Navigator(tab) => self.navigator(ui, idx, tab),
                        Pane::Library => {
                            let placing = match &self.editor.tool {
                                Tool::Place(k) => Some(k.to_string()),
                                _ => None,
                            };
                            let mut st = super::insert_center_ui::InsertState { center: &mut self.insert_center, catalog: &mut self.insert_catalog, unplaced: &mut self.unplaced_pane };
                            let out = super::insert_center_ui::insert_center_pane(&self.session, &self.macro_lib, &self.parts_db, &mut st, placing.as_deref(), ui);
                            self.insert_center_asked(ui.ctx(), out);
                        }
                        Pane::Properties => {
                            let out = egui::ScrollArea::vertical().id_salt("props").auto_shrink([false, false]).show(ui, |ui| properties_panel::properties_pane(self.properties_state(), idx, ui)).inner;
                            self.properties_asked(ui.ctx(), out);
                        }
                        Pane::LayoutSpaces => super::layout_panes::layout_spaces_pane(&mut self.session, &self.plugins, &mut self.view_copy, &mut self.panel_ui, &self.parts_db, ui),
                        Pane::LayoutProperties => super::layout_panes::layout_properties_pane(&mut self.session, &self.plugins, &mut self.view_copy, &mut self.panel_ui, &self.parts_db, ui),
                        Pane::WiringChecklist => {
                            for e in super::layout_panes::wiring_checklist_pane(&mut self.session, &self.plugins, &mut self.mounting_ui, &mut self.wiring_ui, &mut self.panel_ui, ui) {
                                self.notify_error(ui.ctx(), e);
                            }
                        }
                        Pane::Tool(t) => self.tool_pane(ui, t),
                        Pane::Page | Pane::PageView(_) | Pane::Project(_) | Pane::LayoutView | Pane::WiringWorkbench | Pane::LightingView => {}
                    }
                });
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn tool_pane(&mut self, ui: &mut egui::Ui, t: ToolPane) {
        use ToolPane as T;
        match t {
            // Only the main window's stand-in while the page is in a window of its own
            // (`PaneWindows::keep_document`); dropped from stored arrangements.
            T::Start => {
                let project = (!self.closed).then_some(self.session.prj.info.name.as_str());
                if let Some(ask) = super::start_page::start_page(project, &mut self.shell.welcome, &self.recent, ui) {
                    self.start_asked(ui.ctx(), ask);
                }
            }
            T::Help => {
                let out = super::help_pane::help_pane(&self.editor, &mut self.help, ui);
                if out.show {
                    self.show_pane(Pane::Tool(T::Help));
                }
                if out.shortcuts {
                    self.settings.open_at(settings_ui::Node::Shortcuts);
                }
            }
            T::Reports => {
                let out = super::windows::reports_pane(&mut self.session, &self.plugins, &mut self.report_filter, &mut self.report_kind, &mut self.report_section, ui);
                self.reports_asked(ui.ctx(), out);
            }
            T::BillOfMaterials => {
                let (sections, view_only) = (self.sections(), self.view_only());
                let out = openecraft_panes::app::bill_ui::bill_pane(&mut self.session, &self.plugins, &mut self.bill_ui, self.current, view_only, &sections, ui);
                self.bill_asked(ui.ctx(), out);
            }
            T::Tables => {
                let sections = self.sections();
                let out = super::tables_ui::tables_pane(&mut self.session, &self.plugins, &mut self.tables_ui, &sections, ui);
                let ctx = ui.ctx().clone();
                if let Some((name, csv)) = out.csv {
                    self.export(&ctx, name, ("CSV", "csv"), csv);
                }
                if let Some((name, bytes)) = out.xlsx {
                    self.export_bytes(&ctx, name, ("Excel", "xlsx"), &bytes);
                }
                if let Some(kind) = out.import {
                    self.io.open(&ctx, Purpose::Table(kind));
                }
                for n in out.notices {
                    self.notify(&ctx, n);
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
            }
            T::Find => {
                let out = super::find_ui::find_pane(&mut self.session, &mut self.find_ui, ui);
                if let Some(n) = out.notice {
                    self.notify(&ui.ctx().clone(), n);
                }
                if let Some((p, id)) = out.jump {
                    self.goto(p, id);
                }
                if let Some(pane) = out.show {
                    self.show_pane(pane);
                }
            }
            T::PagePreview => {
                let stamp = self.page_stamp();
                match openecraft_panes::app::page_preview_ui::page_preview_pane(&self.session, &mut self.page_preview, &mut self.page_marks, stamp, ui) {
                    navigator::PageAction::Goto(i) => self.goto_page(i, 0),
                    navigator::PageAction::Properties(i) => self.page_props = Some(i),
                    _ => {}
                }
            }
            T::PageProperties => {
                let (folder, editable) = (self.ref_folder(), self.page_editable());
                let read_only = self.page_read_only(self.session.page);
                let defaults = if matches!(self.session.prj.pages.get(self.session.page).map(|p| p.kind), Some(PageKind::Model(_))) {
                    &self.shell.model_defaults
                } else {
                    &self.shell.mounting_defaults
                };
                let out = super::windows::page_properties_pane(&mut self.session, folder.as_deref(), editable, read_only.as_deref(), defaults, ui);
                self.page_properties_asked(ui.ctx(), out);
            }
            T::Cables => {
                let sections = self.sections();
                let out = super::cables_ui::cables_pane(&mut self.session, &self.parts_db, &sections, ui);
                let ctx = ui.ctx().clone();
                for e in out.errors {
                    self.notify_error(&ctx, e);
                }
                if out.overview {
                    self.report_kind = ReportKind::CableOverview.into();
                    self.show_reports = true;
                }
            }
            T::Potentials => {
                let sections = self.sections();
                let asked = super::potentials_ui::potentials_pane(&mut self.session, &sections, ui);
                if asked.overview {
                    self.report_kind = ReportKind::PotentialList.into();
                    self.show_reports = true;
                }
                if let Some((page, id)) = asked.jump {
                    self.goto(page, id);
                }
                if let Some(wire) = asked.track {
                    self.follow_wire(&ui.ctx().clone(), Some(wire), openecraft_core::potentials::Extent::Potential);
                }
            }
            T::ConnectionClasses => {
                use openecraft_panes::app::connection_classes_ui as classes;
                if let Some(asked) = classes::connection_classes_pane(&mut self.session, ui) {
                    let step = asked.step;
                    self.ask_next_revision("edit_connection_classes", asked.refusal, move |prj| classes::apply_step(prj, &step));
                }
            }
            T::TerminalStrips => {
                let can_add = self.cmd_enabled(Cmd::NewTerminalStrip);
                let sections = self.sections();
                let out = super::engineering::strips_pane(&mut self.session, &self.plugins, &mut self.eng, can_add, &sections, ui);
                if let Some(optimize) = &mut self.eng.optimize {
                    optimize.project.get_or_insert(self.current);
                }
                if let Some(generate) = &mut self.eng.generate {
                    generate.project.get_or_insert(self.current);
                }
                let ctx = ui.ctx().clone();
                for e in out.errors {
                    self.notify_error(&ctx, e);
                }
                for step in out.steps {
                    self.engineering_step(&ctx, step);
                }
                if out.new_strip {
                    self.run(&ctx, Cmd::NewTerminalStrip);
                }
                if let Some((strip, id)) = out.area_part {
                    self.parts_ui.select_for_area(&strip, id);
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
            }
            T::MonitoredParts => {
                let out = openecraft_panes::app::monitored_ui::monitored_pane(&mut self.session, &self.plugins, &self.parts_db, &mut self.monitored_ui, ui);
                let ctx = ui.ctx().clone();
                if let Some(e) = out.error {
                    self.notify_error(&ctx, e);
                }
                if let Some(part) = out.place {
                    self.pick_up_part(&ctx, part);
                }
                if let Some(replace) = out.import {
                    self.io.open(&ctx, Purpose::MonitoredParts(replace));
                }
                if let Some((name, filter, bytes)) = out.export {
                    self.export_bytes(&ctx, name, filter, &bytes);
                }
            }
            T::Plugs => {
                let sections = self.sections();
                let out = super::plugs_ui::plugs_pane(&mut self.session, &self.plugins, &mut self.shell.pane_views, &mut self.plugs_ui, &sections, ui);
                if out.diagram {
                    self.report_kind = ReportKind::PlugDiagram.into();
                    self.show_reports = true;
                }
                self.places_action(&ui.ctx().clone(), openecraft_panes::app::plc_pane::PlacesOut { jump: out.jump, place: out.place, place_all: Vec::new(), delete: None });
                if let Some(e) = out.error {
                    self.notify_error(ui.ctx(), e);
                }
            }
            T::PlcOverview => {
                let sections = self.sections();
                let out = super::engineering::plc_overview_pane(&mut self.session, &self.plugins, &mut self.eng, &sections, ui);
                let ctx = ui.ctx().clone();
                if let Some(e) = out.error {
                    self.notify_error(&ctx, e);
                }
                for n in out.notes {
                    self.notify(&ctx, n);
                }
                if let Some(step) = out.step {
                    self.engineering_step(&ctx, step);
                }
                if out.csv {
                    self.when_analysed(&ctx, "plc_symbols", Vec::new(), |app, ctx| {
                        app.export_beside(ctx, "plc_symbols.csv".into(), ("CSV", "csv"), |prj, an| Ok(openecraft_core::plc::symbol_table(prj, &an.netlist).into_bytes()));
                    });
                }
                if out.import {
                    self.io.open(&ctx, Purpose::PlcTable);
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
                if let Some(p) = out.probe {
                    self.probe_plc_point(&p);
                }
            }
            T::PlcHardware => {
                let sections = self.sections();
                let out = super::plc_ui::plc_hw_pane(&mut self.session, &self.plugins, &mut self.plc_ui, &sections, ui);
                self.plc_asked(ui.ctx(), out);
            }
            T::Macros => {
                let selection = !self.editor.selection.is_empty();
                let source = self.representation_source();
                let sections = self.sections();
                let out = super::engineering::macros_pane(&self.session, &mut self.macro_lib, &mut self.eng, selection, &source, &sections, ui);
                self.macros_asked(ui.ctx(), out);
            }
            T::Harnesses => {
                let mut out = super::harness_ui::harness_pane(&mut self.session, &self.plugins, &mut self.harness_ui, ui);
                let ctx = ui.ctx().clone();
                for e in out.errors.drain(..) {
                    self.notify_error(&ctx, e);
                }
                if out.report {
                    self.report_kind = openecraft_core::model::ReportKind::HarnessData.into();
                    self.show_reports = true;
                }
                self.harness_outputs(&ctx, &mut out);
                if let Some((name, tag)) = out.export {
                    if let Some(e) = self.plugins.exporter(name).cloned() {
                        let mut args = serde_json::Map::new();
                        if let Some(tag) = tag {
                            args.insert("harness".into(), tag.into());
                        }
                        self.run_exporter_with(&ctx, &e, None, args);
                    }
                }
            }
            T::Machining => {
                self.machining_ui.selection = (self.session.page, self.editor.selection.clone());
                self.machining_ui.items = self.panel_ui.selection.clone();
                let out = super::machining_ui::machining_pane(&mut self.session, &self.plugins, &mut self.machining_ui, self.panel_ui.enclosure, ui);
                self.machining_asked(ui.ctx(), out);
            }
            T::FieldWiring => {
                let out = super::field_ui::field_pane(&mut self.session, &self.plugins, &mut self.field_ui, ui);
                let ctx = ui.ctx().clone();
                if let Some(svg) = out.svg {
                    self.export(&ctx, self.suggested_name("svg"), (tr("SVG drawing"), "svg"), svg);
                }
                if let Some(k) = out.report {
                    self.report_kind = k;
                    self.show_reports = true;
                }
                for n in out.notices {
                    self.notify(&ctx, n);
                }
            }
            T::Buildings => {
                let folder = self.ref_folder();
                let out = super::buildings_ui::buildings_pane(&mut self.session, &self.plugins, &mut self.buildings_ui, ui, folder.as_deref());
                if let Some(a) = out.ref_action {
                    self.ref_drawing_action(ui.ctx(), a);
                }
                if let Some(tool) = out.site_tool {
                    self.panel_ui.choose_site_tool(tool);
                }
                if let Some(level) = out.open_plan {
                    self.io.open(ui.ctx(), Purpose::FloorPlan(level));
                }
            }
            T::Revisions => {
                let user = self.user_name();
                self.count_weak_checks(ui.ctx());
                let out = super::revisions_ui::revisions_pane(&mut self.session, &mut self.revisions_ui, &user, &mut self.editor.show_revision_marks, ui);
                let ctx = ui.ctx().clone();
                match out.notice {
                    Some(Ok(msg)) => self.notify(&ctx, msg),
                    Some(Err(e)) => self.notify_error(&ctx, e),
                    None => {}
                }
                if let Some((pg, id)) = out.jump {
                    self.goto(pg, id);
                }
                if out.overview {
                    self.report_kind = ReportKind::RevisionOverview.into();
                    self.show_reports = true;
                }
            }
            T::History => {
                let selected = (self.editor.selection.len() == 1).then(|| self.editor.selection.first().copied()).flatten();
                let out = super::history_ui::history_pane(&mut self.session, &mut self.history_ui, selected, ui);
                if let Some((pg, id)) = out.jump {
                    self.goto(pg, id);
                }
            }
            T::Compare => {
                let user = self.user_name();
                if self.compare_ui.runner.is_none() && openecraft_ui::io::threads() {
                    self.compare_ui.runner = Some(crate::jobs::runner(ui.ctx()));
                }
                let out = super::compare_ui::compare_pane(&mut self.session, &mut self.compare_ui, &user, ui);
                let ctx = ui.ctx().clone();
                if out.open_file {
                    self.io.open(&ctx, Purpose::Compare);
                }
                if let Some(n) = out.notice {
                    self.notify(&ctx, n);
                }
                for e in out.errors {
                    self.notify_error(&ctx, e);
                }
                if let Some(pi) = out.jump {
                    self.goto(pi, 0);
                }
            }
            T::LibraryItems => super::library_items_ui::library_items_pane(&self.session, &mut self.library_items, ui),
            T::Schemes => {
                let out = super::schemes_ui::schemes_pane(&mut self.session, &self.plugins, &mut self.schemes_ui, ui);
                let ctx = ui.ctx().clone();
                if let Some((name, text)) = out.export {
                    self.save_bytes(&ctx, name, (tr("Scheme (JSON)"), "json"), text.as_bytes());
                }
                if out.import {
                    self.io.open(&ctx, Purpose::Scheme);
                }
            }
            T::Standards => {
                super::standards_ui::standards_pane(&mut self.session, &self.plugins, &mut self.standards_ui, ui);
                self.standards_asked(ui.ctx());
            }
            T::ImportPreview => {
                let out = super::import_preview_ui::import_preview_pane(&mut self.session, &mut self.import_preview, ui);
                let ctx = ui.ctx().clone();
                if out.open_file {
                    self.io.open(&ctx, Purpose::ImportInto);
                }
                if let Some(page) = out.page {
                    self.goto_page(page, 0);
                }
                if let Some(n) = out.notice {
                    self.notify_ok(&ctx, n);
                }
                for e in out.errors {
                    self.notify_error(&ctx, e);
                }
            }
            T::ReplayConflicts => {
                super::windows::name_line(ui, self.name_among_others(self.current).as_deref());
                let out = super::replay_ui::replay_pane(&mut self.session, &mut self.replay_ui, ui);
                let ctx = ui.ctx().clone();
                if let Some(n) = out.notice {
                    self.notify_ok(&ctx, n);
                }
                for e in out.errors {
                    self.notify_error(&ctx, e);
                }
            }
            T::Branches => {
                let open: Vec<_> = self.parked.iter().map(|p| &p.session).chain([&self.session]).filter_map(|s| s.branches_manifest()).collect();
                self.branches_ui.keep_only(|of| open.iter().any(|open| open == of));
                self.branches_ui.waits = self.waits_for_files(Need::Branches);
                let out = super::branches_ui::branches_pane(&mut self.session, &mut self.branches_ui, ui);
                self.branches_asked(ui.ctx(), out);
            }
            T::Git => {
                if self.git_ui.runner.is_none() {
                    self.git_ui.runner = Some(crate::jobs::runner(ui.ctx()));
                    self.git_ui.program = crate::io::command_line().map(|exe| super::git_ui::Program::installed(&exe));
                    self.git_ui.gh = Some(super::git_ui::Gh::on_path());
                }
                self.git_ui.beside = self.parked.iter().filter_map(|p| p.session.file_name.as_ref()).map(std::path::PathBuf::from).collect();
                self.git_ui.waits = self.waits_for_files(Need::Git);
                let selection = &self.editor.selection;
                self.git_ui.shown = (self.session.page, selection.first().copied().filter(|_| selection.len() == 1));
                let out = super::git_ui::git_pane(&mut self.session, &self.plugins, &mut self.git_ui, ui);
                let ctx = ui.ctx().clone();
                if let Some(wish) = out.wish {
                    self.after_files(&ctx, Need::Git, |app, ctx| app.git_wish(ctx, wish));
                }
                if let Some(e) = out.error {
                    self.notify_error(&ctx, e);
                }
                if let Some(n) = out.note {
                    self.notify(&ctx, n);
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
                if let Some(c) = out.compare {
                    self.compare_ui.set_kept(c.name, c.project);
                    self.compare_ui.show = c.object;
                    self.show_pane(Pane::Tool(T::Compare));
                }
            }
            T::SessionLog => {
                if let Some(csv) = openecraft_panes::app::session_log_ui::session_log_pane(&mut self.session_log, ui) {
                    let ctx = ui.ctx().clone();
                    self.export(&ctx, "session_log.csv".into(), ("CSV", "csv"), csv);
                }
            }
            T::ChangeRequests => {
                let user = self.user_name();
                let out = super::requests_ui::requests_pane(&mut self.session, &mut self.requests_ui, &user, ui);
                let ctx = ui.ctx().clone();
                for e in out.errors {
                    self.notify_error(&ctx, e);
                }
                if out.import {
                    self.io.open(&ctx, Purpose::ChangeRequests);
                }
                if let Some((name, filter, content)) = out.export {
                    self.export(&ctx, name, filter, content);
                }
                if let Some(pi) = out.jump {
                    self.goto_page(pi, 0);
                }
                if let Some(hit) = out.review {
                    self.review_ui.select(Some(hit));
                    self.show_tab(LeftTab::Review);
                }
            }
            T::Preplanning => {
                let out = super::preplanning_ui::preplanning_pane(&mut self.session, &self.plugins, &mut self.preplanning_ui, &self.macro_lib, ui);
                let ctx = ui.ctx().clone();
                if out.import {
                    self.io.open(&ctx, Purpose::Preplanning);
                }
                if let Some((name, filter, bytes)) = out.export {
                    self.export_bytes(&ctx, name, filter, &bytes);
                }
            }
            T::SingleLine => {
                if let Some((page, id)) = super::singleline_ui::singleline_pane(&mut self.session, &mut self.singleline_ui, ui) {
                    self.goto(page, id);
                }
            }
            T::Process => {
                let out = super::process_ui::process_pane(&mut self.session, &self.plugins, &mut self.process_ui, ui);
                if let Some(k) = out.report {
                    self.report_kind = k;
                    self.show_reports = true;
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
            }
            T::Electrical => {
                let out = super::electrical_ui::electrical_pane(&mut self.session, &mut self.electrical_ui, ui);
                let ctx = ui.ctx().clone();
                if out.import {
                    self.io.open(&ctx, Purpose::RuleSets);
                }
                if let Some(json) = out.export {
                    self.export(&ctx, "rule_sets.json".into(), (tr("OpenECraft rule sets"), "json"), json);
                }
                if let Some(k) = out.report {
                    self.report_kind = k;
                    self.show_reports = true;
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
            }
            T::Inspection => {
                let user = self.user_name();
                let out = super::inspection_ui::inspection_pane(&mut self.session, &mut self.inspection_ui, &user, ui);
                if let Some((name, bytes)) = out.excel {
                    self.export_bytes(&ui.ctx().clone(), name, ("Excel", "xlsx"), &bytes);
                }
                if out.reports {
                    self.report_kind = ReportKind::InspectionSummary.into();
                    self.show_reports = true;
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
            }
            T::Integration => {
                let ctx = ui.ctx().clone();
                let out = super::integration_ui::integration_pane(&mut self.session, &self.plugins, &mut self.integration_ui, ui);
                if let Some(e) = out.error {
                    self.notify_error(&ctx, e);
                }
                for a in out.actions {
                    self.integration_action(&ctx, a);
                }
            }
            T::Languages => {
                let translators: Vec<_> = self.plugins.translators().cloned().collect();
                let out = super::languages_ui::languages_pane(&mut self.session, &mut self.languages_ui, &translators, ui);
                let ctx = ui.ctx().clone();
                if let Some(csv) = out.csv {
                    self.export(&ctx, "dictionary.csv".into(), ("CSV", "csv"), csv);
                }
                if out.import_csv {
                    self.io.open(&ctx, Purpose::Dictionary);
                }
                if out.import_missing {
                    self.io.open(&ctx, Purpose::MissingWords);
                }
                if let Some((e, args)) = out.missing_words.and_then(|(name, args)| Some((self.plugins.exporter(name)?.clone(), args))) {
                    self.run_exporter_with(&ctx, &e, None, args);
                }
                if let Some(l) = out.pdf {
                    self.export_pdf_in(&ctx, &l);
                }
                if let Some(n) = out.notice {
                    self.notify(&ctx, n);
                }
                for e in out.errors {
                    self.notify_error(&ctx, e);
                }
            }
            T::Configurator => {
                let held = self.pages_held_by_others();
                let mut configurations = super::config_ui::Configurations { state: &mut self.config_ui.configurations, window: self.current, held: &held };
                let out = super::config_ui::config_pane(&mut self.session, &self.plugins, &self.macro_lib, &mut configurations, ui);
                self.configurator_asked(ui.ctx(), out);
            }
            T::ProjectTemplate => {
                if super::templates_ui::template_pane(&mut self.session, ui) {
                    self.save_as_template();
                }
            }
            T::Projects => {
                let out = super::projects_ui::projects_pane(&mut self.session, &self.plugins, &mut self.projects_ui, &mut self.editor.selection, ui);
                self.projects_asked(ui.ctx(), out);
            }
            T::Structure => {
                let (view_only, sections) = (self.view_only(), self.sections());
                let st = self.structure_ui.entry(self.current).or_default();
                let out = super::structure_ui::structure_pane(&mut self.session, &self.plugins, st, view_only, &sections, ui);
                let ctx = ui.ctx().clone();
                if let Some(e) = out.error {
                    self.notify_error(&ctx, e);
                }
                if let Some(a) = out.action {
                    self.structure_action(&ctx, a);
                }
            }
            T::PropertyDatabase => {
                if self.properties_ui.project != self.current {
                    // The preview of the gallery is of an object of the other project.
                    self.properties_ui.gallery = None;
                }
                self.properties_ui.project = self.current;
                let out = super::properties_ui::property_db_pane(&mut self.session, &self.plugins, &mut self.properties_ui, ui);
                let ctx = ui.ctx().clone();
                for n in out.notices {
                    self.notify(&ctx, n);
                }
                if let Some(a) = out.action {
                    self.property_db_action(&ctx, a);
                }
            }
            T::SymbolEditor => {
                let sections = self.sections();
                let out = super::symbol_editor::symbol_editor_pane(&mut self.session, &mut self.symed, &mut self.shell.drawing_export, &sections, ui);
                self.symbols_asked(ui.ctx(), out);
            }
            T::BulkReplace => {
                let can_replace = !self.view_only() && self.plugins.command("update_symbol").is_some();
                let sections = self.sections();
                let held = self.pages_left_out(&sections);
                let out = openecraft_panes::app::bulk_replace::bulk_replace_pane(ui, &mut self.session, &self.plugins, &mut self.bulk_replace, can_replace, &held, &sections);
                let ctx = ui.ctx().clone();
                if let Some(n) = out.notice {
                    self.notify(&ctx, n);
                }
                if let Some(e) = out.error {
                    self.notify_error(&ctx, e);
                }
                if let Some((page, id)) = out.jump {
                    self.goto(page, id);
                }
            }
            T::Forms => {
                let reports = super::windows::report_list(&self.session, "");
                let server_ok = !self.parts_ui.server.read_only() && !self.parts_ui.server.busy();
                let env = super::forms_ui::FormsEnv { project: self.current, reports: &reports, server_ok };
                let out = super::forms_ui::forms_pane(&mut self.session, &self.plugins, &mut self.forms_ui, &mut self.pages_ui, &env, &mut self.shell.drawing_export, ui);
                self.forms_asked(ui.ctx(), out);
            }
            T::ReportDesigner => {
                let view_only = self.view_only();
                if let Some((page, id)) = super::report_designer_ui::report_designer_pane(&mut self.session, &mut self.report_designer_ui, &self.plugins, self.current, view_only, ui) {
                    self.goto(page, id);
                }
            }
            T::WorkingSections => {
                let view_only = self.view_only();
                super::working_sections_ui::working_sections_pane(&mut self.session, &mut self.working_sections_ui, &self.plugins, self.current, view_only, ui);
            }
            T::ReportBlocks => {
                let reports = super::windows::report_list(&self.session, "");
                let stale = self.session.outdated_blocks(&self.plugins);
                let out = super::report_blocks_ui::report_blocks_pane(&mut self.session, &mut self.report_blocks_ui, &reports, &stale, ui);
                let ctx = ui.ctx().clone();
                match out.notice {
                    Some(notice) => self.notify_result(&ctx, notice),
                    None => match (out.generate, out.generate_level) {
                        (Some(i), _) => self.request_report_block(&ctx, i),
                        (None, Some(level)) => self.request_report_level(&ctx, level),
                        (None, None) => {}
                    },
                }
                if let Some((i, frozen)) = out.freeze {
                    self.request_on_block(&ctx, i, "freeze_block", move |app, i| app.freeze_report_block(i, frozen).map(|()| None));
                }
                if let Some((i, auto)) = out.follow {
                    self.request_on_block(&ctx, i, "follow_block", move |app, i| app.follow_report_block(i, auto).map(|()| None));
                }
                if out.generate_all {
                    self.generate_report_blocks(&ctx);
                }
                if out.output_target {
                    self.io.open(&ctx, Purpose::OutputTarget);
                }
            }
            T::Parts => {
                self.parts_ui.follow_project(self.current);
                self.parts_ui.kept = self.limits().find_map(|l| l.parts().map(String::from));
                let (actions, refused) = super::windows::parts_pane(&mut self.session, &mut self.view_copy, &mut self.parts_ui, &mut self.parts_db, self.closed, ui);
                if let Some(e) = refused {
                    self.notify_error(ui.ctx(), e);
                }
                self.parts_actions(ui.ctx(), actions);
            }
            T::DataPortal => {
                let actions = super::windows::portal_pane(&mut self.parts_ui, &mut self.parts_db, self.shell.catalog_logos, ui);
                self.parts_actions(ui.ctx(), actions);
            }
            T::ProjectServer => {
                let backup = self.remote_backup();
                let out = super::remote_ui::remote_pane(&mut self.session, &mut self.remote, &mut self.shell.server_autosave, backup.as_ref(), ui);
                self.remote_asked(ui.ctx(), out);
            }
            T::Vault => {
                let ctx = ui.ctx().clone();
                let offers = if self.vault.signed_in { self.vault_offers() } else { Vec::new() };
                for a in super::vault_ui::vault_pane(&mut self.vault, &mut self.vault_ui, &self.session.prj, &self.parts_db, &offers, ui) {
                    self.vault_action(&ctx, a);
                }
            }
            T::Plugins => {
                if super::plugins_ui::plugins_pane(&mut self.session, &mut self.plugins, &mut self.plugins_ui, ui) {
                    self.io.open(ui.ctx(), crate::io::Purpose::Plugin);
                }
                self.tell_trust_error(ui.ctx());
            }
            T::PluginCommands => {
                if let Some(c) = super::plugins_ui::plugin_commands_pane(&self.session.prj, &self.plugins, &mut self.plugin_cmds, self.closed, ui) {
                    self.start_plugin_command(c);
                }
            }
            T::PluginPanes => {
                use super::plugins_ui::{plugin_panes, run_named, PaneAnswer};
                match plugin_panes(ui, &mut self.plugins_ui, &self.plugins, self.current, &self.session.prj, self.session.prj.generation()) {
                    Some(PaneAnswer::Goto(pg, id)) => self.goto(pg, id),
                    Some(PaneAnswer::Record(step)) => {
                        if let Err(e) = step.and_then(|(name, args)| run_named(&mut self.session, &self.plugins, name, args)) {
                            self.notify_error(ui.ctx(), e);
                        }
                    }
                    None => {}
                }
            }
            T::Assistant => {
                let out = super::assistant_ui::assistant_pane(&mut self.session, &self.plugins, &mut self.assistant, &self.editor.selection, ui);
                self.assistant_asked(ui.ctx(), out);
            }
            T::Simulation => {
                self.simulation_toolbar(ui);
                let out = super::simulation_ui::simulation_pane(&mut self.session, &self.plugins, &mut self.simulation, ui);
                self.simulation_asked(ui.ctx(), out);
            }
            T::Timing => super::simulation_ui::simulation_timing_pane(&mut self.simulation, ui),
            T::PlcProgram => {
                if super::simulation_ui::simulation_plc_pane(&self.session, &self.plugins, &mut self.simulation, ui) {
                    self.simulation_apply_program(ui.ctx());
                }
            }
            T::Lighting => {
                if let Some(e) = super::lighting_ui::lighting_data_pane(&mut self.session, &self.plugins, &mut self.lighting, ui) {
                    self.notify_error(ui.ctx(), e);
                }
            }
            T::LightingResults => {
                if super::lighting_ui::lighting_results_pane(&mut self.session, &mut self.lighting, ui) {
                    self.show_pane(Pane::LightingView);
                }
            }
            T::LightingYear => {
                let ask = super::lighting_ui::lighting_year_pane(&mut self.session, &self.plugins, &mut self.lighting, ui);
                self.lighting_year_asked(ui.ctx(), ask);
            }
        }
    }

    /// Shows a navigator tab (opens it again if it was closed).
    pub(super) fn show_tab(&mut self, tab: LeftTab) {
        self.show_pane(Pane::Navigator(tab));
    }

    /// Title of a pane's tab; the messages and review tabs count what is open.
    pub(super) fn pane_title(&self, pane: Pane) -> egui::WidgetText {
        match pane {
            // The page tabs below name the page.
            Pane::Page => tr("Page").into(),
            Pane::PageView(n) => match self.view_page_name(n) {
                name if name.is_empty() => tr("Second page").into(),
                name => tr_fmt!("Page {}", name).into(),
            },
            Pane::Project(n) => self.project_label(n).into(),
            Pane::Properties => tr("Properties").into(),
            Pane::Navigator(LeftTab::Check) => {
                let n = self.session.analysis.issues.iter().filter(|i| i.severity == Severity::Error && !i.accepted).count();
                // After a cancelled check the count is of an earlier state.
                if self.session.issues_outdated() {
                    let title = if n > 0 { tr_fmt!("Messages ({})", n) } else { tr("Messages").to_string() };
                    RichText::new(format!("{title} ?")).weak().into()
                } else if n > 0 {
                    RichText::new(tr_fmt!("Messages ({})", n)).color(crate::style::colors(self.dark).error).into()
                } else {
                    tr("Messages").into()
                }
            }
            Pane::Navigator(LeftTab::Review) => {
                let n = self.session.prj.review.live_comments().filter(|c| !c.status.is_done()).count();
                if n > 0 { tr_fmt!("Review ({})", n).into() } else { tr("Review").into() }
            }
            Pane::Tool(ToolPane::Reports) => tr("Reports").into(),
            Pane::Tool(ToolPane::Find) => tr("Find").into(),
            Pane::Tool(ToolPane::Tables) => tr("Edit in table").into(),
            pane => match crate::commands::for_pane(pane) {
                Some(c) => tr(crate::commands::def(c).title).trim_end_matches('…').to_string().into(),
                None => String::new().into(),
            },
        }
    }

    /// The page being edited, with the page tabs above it.
    pub(super) fn page_pane(&mut self, ui: &mut egui::Ui, idx: &Index) {
        let ctx = ui.ctx().clone();
        let env = TabsEnv { tabs: &self.ordered_page_tabs(), project: self.current, frozen: self.page_frozen(), own_windows: self.own_windows, closable: self.page_tabs.len() > 1, limits: self.page_limits() };
        let tabs = page_tabs(&self.session, &env, ui);
        self.page_tabs_asked(&ctx, tabs);
        let page = self.session.page;
        let locked_by = self.page_locked_by();
        let outside = self.page_outside(page);
        self.editor.read_only = locked_by.is_some() || self.view_only() || outside.is_some();
        self.editor.read_only_reason = match locked_by {
            Some(user) => tr_fmt!("Locked by {} on the project server – read only", user),
            None if self.remote.viewer() => tr("You may only view this project.").to_string(),
            None if self.edited_in_another_tab() => tr("Another tab of the browser edits this project – read only").to_string(),
            None => outside.unwrap_or_default(),
        };
        self.editor.review_selected = self.review_ui.selected;
        self.editor.full_crosshair = self.shell.full_crosshair;
        self.editor.dynamic.on = self.shell.dynamic_input;
        self.editor.show_switched_off = !self.shell.hide_switched_off;
        self.simulation_on_page(page);
        self.drag_objects_to_project(&ctx);
        let (out, failure) = page_pane(&mut self.session, &mut self.editor, &mut self.page_copy, idx, ui);
        if let Some(e) = failure {
            self.notify_failure(&ctx, tr("The change could not be made an undo step and was not made"), e);
        }
        self.end_texts_left(&ctx);
        if out.open_properties && matches!(self.editor.tool, Tool::Junction(_)) {
            self.show_symbol_tool_properties();
        } else if out.open_properties && !(out.double_clicked && self.double_click_shows_layout(&ctx)) {
            self.open_properties(&ctx);
        }
        if let Some(url) = out.open_url {
            openecraft_ui::links::open(&ctx, &url);
        }
        if let Some((page, id)) = out.goto {
            self.goto(page, id);
        }
        if let Some(msg) = out.message {
            self.notify(&ctx, msg);
        }
        if let Some(id) = out.faint_item {
            self.switched_off_ui.offer = ctx.pointer_interact_pos().map(|at| (id, at + egui::vec2(12.0, 12.0)));
        }
        if let (Some(id), Some(part)) = (out.placed, out.placed_part) {
            self.placed(&ctx, page, id, &part);
            if matches!(self.editor.tool, Tool::Place(_)) {
                // The next one with the symbol of this one, without asking again.
                let built_in = self.built_in_poles.as_ref() == Some(&part);
                self.arm_part_as(&ctx, &part, None, built_in);
            } else if self.insert_center.all_functions {
                let tag = self.session.prj.pages.get(page).and_then(|p| p.symbols.iter().find(|s| s.id == id)).map(|s| s.tag.clone());
                if let Some(tag) = tag.filter(|t| !t.is_empty()) {
                    self.place_open_functions(&tag);
                }
            }
        } else if let Some(id) = out.placed {
            let linked = link_placed_channel(&mut self.session, &self.parts_db, page, id);
            self.follow_up_of_placing(&ctx, linked);
        }
        if let Some(req) = out.place_function {
            self.place_function(&ctx, req);
        }
        if let Some(req) = out.place_stored {
            self.place_stored(&ctx, req);
        }
        if let Some(c) = out.place_copies {
            self.multiple_copy(&ctx, c.items, c.count, (c.by.x, c.by.y));
        }
        if let Some((number, at)) = out.dropped_part {
            self.drop_part(&ctx, page, number, at);
        }
        if let Some(resp) = &out.response {
            self.simulation_hover(resp, page);
        }
        if let Some(resp) = &out.response {
            // A right click while the menu is open closes it; the next frame opens it
            // again at the new spot.
            let menu = egui::Popup::default_response_id(resp);
            let reopen = menu.with("reopen");
            let mut popup = egui::Popup::context_menu(resp);
            if ctx.data_mut(|d| d.remove_temp::<bool>(reopen)).is_some() {
                popup = popup.open_memory(egui::SetOpenCommand::Bool(true));
            } else if resp.secondary_clicked() && egui::Popup::is_id_open(&ctx, menu) {
                ctx.data_mut(|d| d.insert_temp(reopen, true));
                ctx.request_repaint();
            }
            popup.show(|ui| self.page_context_menu(ui));
        }
        if let Some(input) = out.review {
            self.review_input(&ctx, input);
        } else if let Some(at) = out.clicked {
            if self.simulation.sim.running() {
                self.simulation_click(&ctx, page, at);
            } else {
                self.review_pick(at);
            }
        }
    }

    /// Text mode was left: what its texts have set as their symbol gives it is not user defined any more.
    fn end_texts_left(&mut self, ctx: &egui::Context) {
        // While there is a step to redo this is asked every frame: nothing to count then.
        if self.editor.texts_left().is_empty() || self.editor.read_only || self.session.history.can_redo() {
            return;
        }
        if self.session.has_open_ops() {
            // Once the last change of the texts is a step.
            ctx.request_repaint();
            return;
        }
        // Not on a page that is read only meanwhile.
        let locked: BTreeSet<u64> = (0..self.session.prj.pages.len()).filter(|i| self.page_read_only(*i).is_some()).flat_map(|i| self.session.prj.pages[i].symbols.iter().map(|s| s.id)).collect();
        let owners = self.editor.texts_left() - &locked;
        if drop_given_texts(&mut self.session, &owners) {
            self.editor.end_texts_left();
        }
    }

    /// A symbol was placed with a part chosen in the Insert center: the part goes to
    /// its device.
    pub(super) fn placed(&mut self, ctx: &egui::Context, page_i: usize, id: u64, number: &str) {
        let assigned = assign_placed_part(&mut self.session, &self.parts_db, page_i, id, number);
        self.follow_up_of_placing(ctx, assigned);
        self.offer_accessories(ctx, page_i, id);
    }

    /// Tells that accessories fit the parts of the device just placed as symbol `id`, which has its required
    /// ones; they are chosen in its properties (roadmap F13.4).
    pub(super) fn offer_accessories(&mut self, ctx: &egui::Context, page_i: usize, id: u64) {
        let Some(tag) = self.session.prj.pages.get(page_i).and_then(|p| p.symbols.iter().find(|s| s.id == id)).map(|s| s.tag.clone()) else { return };
        let n = parts::accessory_choices(&self.session.prj, Some(&self.parts_db), &tag).iter().filter(|(p, _)| !p.is_accessory_list()).count();
        if n > 0 {
            self.notify(ctx, tr_fmt!("{} placed; {} more accessories fit its parts: choose them in the properties, tab Parts", tag, n));
        }
    }

    /// The part or card link of a placed symbol that could not be written: the symbol stays placed.
    fn follow_up_of_placing(&mut self, ctx: &egui::Context, done: Result<(), String>) {
        if let Err(e) = done {
            self.notify_failure(ctx, tr("The part of the placed symbol could not be assigned."), e);
        }
    }

    /// Does what the page tabs asked.
    fn page_tabs_asked(&mut self, ctx: &egui::Context, out: TabsOut) {
        if out.new_page {
            self.add_page(PageKind::Schematic);
        }
        if let Some(i) = out.properties {
            self.page_props = Some(i);
        }
        if out.freeze {
            self.toggle_freeze();
        }
        let second = match out.dragged {
            Some((id, released)) => self.page_tab_drag(ctx, released).map(|place| (place, id)),
            None => out.second,
        };
        if let Some((place, id)) = second {
            self.open_second_page(place, id);
        }
        // Turning to another page tab leaves the page where it is.
        if let Some(i) = out.goto {
            self.turn_page(i, 0);
        }
        if let Some(id) = out.close {
            self.close_page_tab(id);
        }
    }

    /// While a page tab is dragged: outside its window, or with Ctrl held, its page opens in a
    /// window of its own at the pointer, over another window in that one. Where, once `released`.
    fn page_tab_drag(&mut self, ctx: &egui::Context, released: bool) -> Option<Place> {
        let (pos, inner, ctrl) = ctx.input(|i| (i.pointer.interact_pos(), i.viewport().inner_rect, i.modifiers.command));
        let pos = pos?;
        let place = if ctrl {
            Some(Place::WindowAt(undock_place(ctx, Pane::Page)))
        } else if ctx.content_rect().contains(pos) {
            None
        } else {
            let (from, top) = inner.and_then(|r| self.windows_on_top(ctx, r.min + pos.to_vec2())).unwrap_or_default();
            match top[..] {
                [] => Some(Place::WindowAt(undock_place(ctx, Pane::Page))),
                [w] if w == from => None,
                [None] => Some(Place::Into(crate::pane_windows::MAIN_WINDOW)),
                // Not into the window of another project.
                [Some(id)] => self.shell.windows.get(id).filter(|w| w.project().is_none()).map(|w| Place::Into(w.id)),
                _ => {
                    if released {
                        self.notify_error(ctx, tr("Several windows lie under the pointer: click the one to drop the page into and drag the page again.").to_string());
                    }
                    None
                }
            }
        };
        if released {
            return place;
        }
        if let Some(Place::WindowAt(g)) = place {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("page_tab_drag")));
            undock_outline(&painter, pos, g.size.into(), ctx.global_style().visuals.selection.stroke.color);
        }
        ctx.set_cursor_icon(if place.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::NoDrop });
        None
    }

    /// Right click on the page: the commands for the selection or the page.
    /// On a page that cannot be edited only the entries that change nothing are shown.
    fn page_context_menu(&mut self, ui: &mut egui::Ui) {
        let has_sel = !self.editor.selection.is_empty();
        let editable = self.page_takes_graphics();
        let allowed: Vec<Cmd> = crate::commands::ALL.iter().map(|d| d.cmd).filter(|c| self.may_change_page(*c)).collect();
        let shown = |c: Cmd| allowed.contains(&c);
        if has_sel {
            self.cmd_button(ui, Cmd::Properties);
            if editable && self.core_label_definition().is_some() { self.cmd_button(ui, Cmd::AlignCoreLabels); }
            if self.selected_cable().is_some() {
                self.cmd_button(ui, Cmd::RenameCable);
                ui.separator();
            }
            if self.selected_tag().is_some() {
                for c in [Cmd::RenameDevice, Cmd::ExchangeDeviceTags, Cmd::FunctionTexts, Cmd::PartSelection].into_iter().filter(|c| shown(*c)) {
                    self.cmd_button(ui, c);
                }
                // A device placed in a cabinet or room: there in the layout or in 3D.
                let placed: Vec<Cmd> = [Cmd::ShowInLayout, Cmd::ShowIn3d].into_iter().filter(|c| self.cmd_enabled(*c)).collect();
                for c in placed {
                    self.cmd_button(ui, c);
                }
                ui.menu_button(tr("Go to"), |ui| self.cmd_menu(ui, Cmd::GoTo));
            }
            // The definition of the placed symbol, in the symbol editor; another symbol for it.
            let symbol: Vec<Cmd> = [Cmd::EditSymbol, Cmd::CopySymbolToProject, Cmd::ReplaceSymbol, Cmd::PlaceInAnotherRepresentation, Cmd::UnplaceFunction].into_iter().filter(|c| self.cmd_enabled(*c)).collect();
            for c in &symbol {
                self.cmd_button(ui, *c);
            }
            if self.selected_tag().is_some() || !symbol.is_empty() {
                ui.separator();
            }
            if editable && self.cmd_enabled(Cmd::TextMode) {
                self.cmd_button(ui, Cmd::TextMode);
                if self.cmd_enabled(Cmd::ResetTextPosition) {
                    self.cmd_button(ui, Cmd::ResetTextPosition);
                }
                ui.separator();
            }
            if self.cmd_enabled(Cmd::ExchangeConnectionEnds) {
                self.cmd_button(ui, Cmd::ExchangeConnectionEnds);
                ui.separator();
            }
            for c in [Cmd::Cut, Cmd::Copy, Cmd::Duplicate, Cmd::Delete, Cmd::Rotate, Cmd::Mirror].into_iter().filter(|c| shown(*c)) {
                self.cmd_button(ui, c);
            }
            if editable {
                self.layer_menu(ui);
                for (cmd, title) in [(Cmd::Align, tr("Align")), (Cmd::Distribute, tr("Distribute"))] {
                    let menu = ui.menu_button((icons::room(ui), title), |ui| self.cmd_menu(ui, cmd));
                    icons::before_text(ui, &menu.response, crate::commands::def(cmd).icon, false);
                }
                let menu = ui.menu_button((icons::room(ui), tr("Order")), |ui| {
                    for c in [Cmd::BringToFront, Cmd::BringForward, Cmd::SendBackward, Cmd::SendToBack] {
                        self.cmd_button(ui, c);
                    }
                });
                icons::before_text(ui, &menu.response, Icon::ToFront, false);
            }
            for c in [Cmd::SelectSameType, Cmd::SelectSameTypeInFrame, Cmd::MoveBy, Cmd::MultipleCopy, Cmd::AutoConnectSelection, Cmd::SaveSelectionAsMacro].into_iter().filter(|c| shown(*c)) {
                self.cmd_button(ui, c);
            }
            ui.separator();
            if icons::text_button(ui, Icon::Assistant, tr("Ask the AI assistant about the selection")).clicked() {
                self.assistant.settings.along.selection = true;
                self.ask_assistant(tr("Explain the selected items and how they are connected.").to_string());
                ui.close();
            }
        } else {
            if self.deletes_of_views() {
                if self.editor.selected_dimension(&self.session.prj, self.session.page).is_none() {
                    let cmds = if self.model_page().is_some() {
                        [Cmd::ModelViewIndependent, Cmd::ModelViewDimension, Cmd::ModelViewDetail, Cmd::ModelViewCrop, Cmd::ModelViewTags]
                    } else {
                        [Cmd::MountingIndependent, Cmd::MountingViewDimension, Cmd::MountingDetail, Cmd::MountingCrop, Cmd::MountingTags]
                    };
                    for c in cmds {
                        self.cmd_button(ui, c);
                    }
                    if self.model_page().is_some() {
                        self.cmd_button(ui, Cmd::ModelViewDoors);
                        self.cmd_button(ui, Cmd::ModelViewSection);
                        self.cmd_button(ui, Cmd::ModelViewExplode);
                    }
                }
                self.cmd_button(ui, Cmd::Delete);
                self.cmd_button(ui, Cmd::Properties);
                ui.separator();
            }
            for c in [Cmd::Paste, Cmd::SelectAll, Cmd::InsertCenter, Cmd::WireTool, Cmd::TextTool].into_iter().filter(|c| shown(*c)) {
                self.cmd_button(ui, c);
            }
            ui.separator();
            for c in [Cmd::PageProperties, Cmd::NewSchematicPage, Cmd::FitPage, Cmd::JoinCollinear].into_iter().filter(|c| shown(*c)) {
                self.cmd_button(ui, c);
            }
        }
    }
}


/// Whether `pane` may leave `tree` for a window of its own: not the window of a project, the
/// last document of the main window except the page, or what is alone in its window already.
fn can_undock(tree: &egui_tiles::Tree<Pane>, pane: Pane, host: Option<u32>) -> bool {
    !matches!(pane, Pane::Project(_)) && if host.is_some() { dock::panes(tree).len() > 1 } else { pane == Pane::Page || dock::can_close(tree, pane) }
}

/// The place of a window of its own for `pane` with its title bar under the pointer.
fn undock_place(ctx: &egui::Context, pane: Pane) -> crate::pane_windows::Geometry {
    let size = match pane {
        Pane::Tool(t) => t.window_size(),
        _ => [960.0, 640.0],
    };
    let (inner, pos) = ctx.input(|i| (i.viewport().inner_rect.map_or(egui::Pos2::ZERO, |r| r.min), i.pointer.interact_pos().unwrap_or_default()));
    let at = inner + pos.to_vec2() - egui::vec2(40.0, 14.0);
    crate::pane_windows::Geometry::of([at.x, at.y], size, ctx.pixels_per_point())
}

/// Where a pane of `size` let go at `pos` opens its window, drawn at half its size with the
/// title bar under the pointer.
fn undock_outline(painter: &egui::Painter, pos: egui::Pos2, size: egui::Vec2, accent: egui::Color32) {
    let outline = egui::Rect::from_min_size(pos - egui::vec2(40.0, 14.0), size * 0.5);
    painter.rect(outline, 4.0, accent.gamma_multiply(0.25), egui::Stroke::new(2.0, accent), egui::StrokeKind::Inside);
}

/// Key of whether a drop of the docking aids is shown (`drop_aids`): egui_tiles' preview
/// gives way to it.
const OWN_DROP: &str = "own_drop";

/// Size of the icon of a tab and its margin on either side.
const TAB_ICON: f32 = 14.0;
const TAB_MARGIN: f32 = 4.0;
/// The frame between the panes.
const PANE_GAP: f32 = 4.0;

/// Draws the panes of the tile tree with the app.
pub struct Docked<'a> {
    pub app: &'a mut App,
    pub idx: &'a Index,
    pub request: Option<PaneRequest>,
    pub documents: usize,
    /// Tabs of bars too narrow for their titles: icons with tooltips instead.
    pub compact: Vec<egui_tiles::TileId>,
    /// The active tab of a bar of tool panes and the width its title may take: the
    /// rest of the bar, so that the bar never scrolls.
    pub room: Vec<(egui_tiles::TileId, f32)>,
    /// The window of panes drawn (`None`: the main window).
    pub host: Option<u32>,
    /// The windows of panes there are.
    pub windows: Vec<u32>,
    /// A drop of the docking aids is shown (a marker under the pointer, Ctrl held):
    /// egui_tiles draws no preview of its own.
    pub own_drop: bool,
}

impl egui_tiles::Behavior<Pane> for Docked<'_> {
    fn pane_ui(&mut self, ui: &mut egui::Ui, _tile: egui_tiles::TileId, pane: &mut Pane) -> egui_tiles::UiResponse {
        ui.painter().rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
        self.app.pane_ui(ui, *pane, self.idx);
        egui_tiles::UiResponse::None
    }

    fn tab_title_for_pane(&mut self, pane: &Pane) -> egui::WidgetText {
        self.app.pane_title(*pane)
    }

    /// A tab holding several panes (split inside a tab) is named after them.
    fn tab_title_for_tile(&mut self, tiles: &egui_tiles::Tiles<Pane>, tile: egui_tiles::TileId) -> egui::WidgetText {
        let mut panes = Vec::new();
        let mut open = vec![tile];
        while let Some(id) = open.pop() {
            match tiles.get(id) {
                Some(egui_tiles::Tile::Pane(p)) => panes.push(*p),
                Some(egui_tiles::Tile::Container(c)) => open.extend(c.children_vec().into_iter().rev()),
                None => {}
            }
        }
        match panes.as_slice() {
            [pane] => self.app.pane_title(*pane),
            _ => panes.iter().map(|p| self.app.pane_title(*p).text().to_string()).collect::<Vec<_>>().join(" + ").into(),
        }
    }

    fn is_tab_closable(&self, tiles: &egui_tiles::Tiles<Pane>, tile: egui_tiles::TileId) -> bool {
        tiles.get_pane(&tile).is_some_and(|p| p.has_close_button() && (!p.is_document() || self.documents > 1))
    }

    /// Tabs of a bar too narrow for their titles show their icon (the title on hover).
    /// The tabs of tool panes always do, but for the active one, which opens to its icon
    /// and as much of its title as the bar has room for.
    fn tab_ui(&mut self, tiles: &mut egui_tiles::Tiles<Pane>, ui: &mut egui::Ui, id: egui::Id, tile: egui_tiles::TileId, state: &egui_tiles::TabState) -> egui::Response {
        let r = self.tab(tiles, ui, id, tile, state);
        // The active tab: the colour of the content, with an accent line on top.
        if state.active && !state.is_being_dragged {
            let top = r.rect.shrink2(egui::vec2(0.5, 0.0));
            ui.painter().line_segment([top.left_top(), top.right_top()], egui::Stroke::new(2.0, ui.visuals().selection.stroke.color));
        }
        if let Some(pane) = tiles.get_pane(&tile).copied() {
            let tabs_len = tiles.parent_of(tile).and_then(|p| tiles.get(p)).map_or(1, |t| match t {
                egui_tiles::Tile::Container(egui_tiles::Container::Tabs(tabs)) => tabs.children.len(),
                _ => 1,
            });
            r.context_menu(|ui| self.pane_menu_ui(ui, tiles, pane, tabs_len));
        }
        r
    }

    fn top_bar_right_ui(&mut self, tiles: &egui_tiles::Tiles<Pane>, ui: &mut egui::Ui, _tile: egui_tiles::TileId, tabs: &egui_tiles::Tabs, _scroll: &mut f32) {
        let Some(pane) = tabs.active.and_then(|id| tiles.get_pane(&id)).copied() else { return };
        // Titles that do not fit: icons, and a list of all tabs of the bar.
        let tools = tabs.children.iter().all(|c| tiles.get_pane(c).is_some_and(|p| !p.is_document()));
        let font = egui::TextStyle::Button.resolve(ui.style());
        let needed: f32 = if tools {
            // Icons only; the active tab's title takes the room left.
            tabs.children.len() as f32 * (TAB_ICON + 2.0 * TAB_MARGIN)
        } else {
            tabs.children
                .iter()
                .map(|c| {
                    let title = self.tab_title_for_tile(tiles, *c).text().to_string();
                    let close = if self.is_tab_closable(tiles, *c) { 16.0 } else { 0.0 };
                    ui.painter().layout_no_wrap(title, font.clone(), egui::Color32::WHITE).size().x + 16.0 + close
                })
                .sum()
        };
        // Bars of tool panes that do not fit scroll; they have no list of their own.
        let compact = !tools && tabs.children.len() > 1 && needed > ui.available_width() - 34.0;
        ui.add_space(4.0);
        let r = icons::button(ui, Icon::Dots, tr("Pane menu"));
        egui::Popup::menu(&r).show(|ui| self.pane_menu_ui(ui, tiles, pane, tabs.children.len()));
        if compact {
            self.compact.extend(tabs.children.iter().copied());
            let r = icons::button(ui, Icon::ChevronDown, tr("All tabs"));
            egui::Popup::menu(&r).show(|ui| {
                for c in &tabs.children {
                    let Some(p) = tiles.get_pane(c).copied() else { continue };
                    let title = self.tab_title_for_tile(tiles, *c);
                    let picked = ui
                        .horizontal(|ui| {
                            icons::show(ui, pane_icon(p), 14.0);
                            ui.selectable_label(Some(*c) == tabs.active, title).clicked()
                        })
                        .inner;
                    if picked {
                        self.request = Some(PaneRequest::Show(p));
                        ui.close();
                    }
                }
            });
        }
        if tools {
            if let Some(active) = tabs.active {
                let tab = TAB_ICON + 2.0 * TAB_MARGIN;
                let close = if self.is_tab_closable(tiles, active) { 16.0 } else { 0.0 };
                let room = ui.available_width() - tabs.children.len() as f32 * tab - close - 6.0 - 8.0;
                self.room.push((active, room));
            }
        }
    }

    fn paint_drag_preview(&self, visuals: &egui::Visuals, painter: &egui::Painter, parent_rect: Option<egui::Rect>, preview_rect: egui::Rect) {
        if self.own_drop {
            return;
        }
        let stroke = visuals.selection.stroke;
        if let Some(parent) = parent_rect {
            painter.rect_stroke(parent, 1.0, stroke, egui::StrokeKind::Inside);
        }
        painter.rect(preview_rect, 1.0, stroke.color.gamma_multiply(0.5), stroke, egui::StrokeKind::Inside);
    }

    fn gap_width(&self, _style: &egui::Style) -> f32 {
        PANE_GAP
    }

    fn tab_bar_color(&self, visuals: &egui::Visuals) -> egui::Color32 {
        crate::style::tones(visuals).header
    }

    /// The gaps are the frame; the line between two panes shows when it is grabbed.
    fn resize_stroke(&self, ui: &egui::Ui, _resize_id: egui::Id, state: egui::HighlightState) -> egui::Stroke {
        match state {
            egui::HighlightState::Idle => egui::Stroke::NONE,
            egui::HighlightState::Hovered => egui::Stroke::new(2.0, ui.visuals().selection.bg_fill),
            egui::HighlightState::Active => egui::Stroke::new(2.0, ui.visuals().selection.stroke.color),
        }
    }

    fn simplification_options(&self) -> egui_tiles::SimplificationOptions {
        egui_tiles::SimplificationOptions { all_panes_must_have_tabs: true, ..Default::default() }
    }
}

impl Docked<'_> {
    /// Contents of the pane menu (`…` button and right-click on a pane tab).
    fn pane_menu_ui(&mut self, ui: &mut egui::Ui, tiles: &egui_tiles::Tiles<Pane>, pane: Pane, tabs_len: usize) {
        let table = match pane {
            Pane::Navigator(tab) => App::navigator_table(tab),
            _ => None,
        };
        let closable = self.host.is_some() || (pane != Pane::Page && (!pane.is_document() || self.documents > 1));
        let own_windows = self.app.own_windows;
        if let Some(k) = table {
            if icons::text_button(ui, Icon::Table, tr("Edit in table…")).clicked() {
                self.app.tables_ui.show(k, "");
                self.request = Some(PaneRequest::Show(Pane::Tool(ToolPane::Tables)));
                ui.close();
            }
            ui.separator();
        }
        if let Pane::Navigator(tab) = pane {
            self.app.view_menu(ui, tab);
        }
        // Closed panes as tabs beside this one, in the sections of View › Panes.
        let groups = dock::closed_groups(tiles, |p| self.app.pane_shown(p) || self.app.floating.contains(&p) || self.app.shell.windows.find(p).is_some());
        if !groups.is_empty() {
            ui.menu_button(tr("Add pane"), |ui| {
                for (title, panes) in groups {
                    ui.menu_button(tr(title), |ui| {
                        for p in panes {
                            if ui.button(self.app.pane_title(p)).clicked() {
                                self.request = Some(PaneRequest::AddNew(pane, p));
                                ui.close();
                            }
                        }
                    });
                }
            });
            ui.separator();
        }
        if tabs_len > 1 {
            if icons::text_button(ui, Icon::SplitRight, tr("Split right")).on_hover_text(tr("Show the pane beside its tabs")).clicked() {
                self.request = Some(PaneRequest::Split(pane, egui_tiles::LinearDir::Horizontal));
                ui.close();
            }
            if icons::text_button(ui, Icon::SplitDown, tr("Split down")).on_hover_text(tr("Show the pane below its tabs")).clicked() {
                self.request = Some(PaneRequest::Split(pane, egui_tiles::LinearDir::Vertical));
                ui.close();
            }
            ui.separator();
        }
        if self.host.is_none() && pane.is_document() {
            let title = self.app.pane_title(pane).text().to_string();
            ui.weak(tr_fmt!("When {} is active", title));
            let mut hide_left = self.app.shell.panel_auto_hide.hides(pane, dock::Edge::Left);
            if ui.checkbox(&mut hide_left, tr("Hide left panel")).on_hover_text(tr("Automatically hide the left side panel while this pane is active")).changed() {
                self.request = Some(PaneRequest::AutoHideSide(pane, dock::Edge::Left, hide_left));
            }
            let mut hide_right = self.app.shell.panel_auto_hide.hides(pane, dock::Edge::Right);
            if ui.checkbox(&mut hide_right, tr("Hide right panel")).on_hover_text(tr("Automatically hide the right side panel while this pane is active")).changed() {
                self.request = Some(PaneRequest::AutoHideSide(pane, dock::Edge::Right, hide_right));
            }
            ui.separator();
        }
        if self.host.is_none() && icons::text_button(ui, Icon::Float, tr("Float")).on_hover_text(tr("Show the pane as a window inside the editor")).clicked() {
            self.request = Some(PaneRequest::Float(pane));
            ui.close();
        }
        let hide = crate::commands::def(Cmd::HidePane);
        if self.host.is_none() && closable && pane.edge().is_some() && icons::text_button(ui, hide.icon, tr(hide.title)).on_hover_text(tr(hide.tip)).clicked() {
            self.request = Some(PaneRequest::Hide(pane));
            ui.close();
        }
        if own_windows && (closable || pane == Pane::Page) && !matches!(pane, Pane::Project(_)) {
            let alone = self.host.is_some() && tabs_len == 1 && self.documents_in_window(tiles) == 1;
            if !alone && icons::text_button(ui, Icon::Float, tr("Open in new window")).on_hover_text(tr("Show the pane in a window of its own, to move to another monitor and maximize")).clicked() {
                self.request = Some(PaneRequest::NewWindow(pane));
                ui.close();
            }
            let others: Vec<u32> = self.windows.iter().copied().filter(|w| Some(*w) != self.host).collect();
            if !others.is_empty() {
                ui.menu_button(tr("Move to window"), |ui| {
                    for w in others {
                        if ui.button(tr_fmt!("Window {}", w)).clicked() {
                            self.request = Some(PaneRequest::MoveTo(pane, w));
                            ui.close();
                        }
                    }
                });
            }
            if self.host.is_some() && icons::text_button(ui, Icon::Panes, tr("Back to main window")).on_hover_text(tr("Put the pane back into the main window")).clicked() {
                self.request = Some(PaneRequest::Back(pane));
                ui.close();
            }
        }
        if closable && icons::text_button(ui, Icon::Close, tr("Close")).clicked() {
            self.request = Some(PaneRequest::Close(pane));
            ui.close();
        }
        if icons::text_button(ui, Icon::Help, tr("Help")).clicked() {
            self.request = Some(PaneRequest::Help(pane));
            ui.close();
        }
    }

    /// A tab: icon and title, or the icon alone (see `tab_ui`).
    fn tab(&mut self, tiles: &mut egui_tiles::Tiles<Pane>, ui: &mut egui::Ui, id: egui::Id, tile: egui_tiles::TileId, state: &egui_tiles::TabState) -> egui::Response {
        use egui_tiles::Behavior as _;
        let title = self.tab_title_for_tile(tiles, tile);
        let compact = self.compact.contains(&tile);
        let pane = tiles.get_pane(&tile).copied();
        match pane {
            Some(pane) if compact || !pane.is_document() => {
                let (icon, gap) = (TAB_ICON, 6.0);
                let room = self.room.iter().find(|(t, _)| *t == tile).map_or(f32::INFINITY, |(_, w)| *w);
                let font = egui::TextStyle::Button.resolve(ui.style());
                let mut job = egui::text::LayoutJob::simple_singleline(title.text().to_string(), font, egui::Color32::WHITE);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
                let galley = ui.painter().layout_job(job);
                let open = state.active && (!compact || !pane.is_document()) && room >= 24.0;
                let full = icon + gap + galley.size().x;
                let width = ui.ctx().animate_value_with_time(id.with("width"), if open { full } else { icon }, 0.12);
                // Blanks as wide as the icon and the part of the title shown, painted over.
                let mut blank = egui::text::LayoutJob::default();
                blank.append(" ", (width - 3.0).max(0.0), egui::TextFormat::default());
                let closable = state.closable && open;
                let mut plain = PlainTab(blank.into(), TAB_MARGIN);
                let r = plain.tab_ui(tiles, ui, id, tile, &egui_tiles::TabState { closable, ..*state });
                let color = if state.active { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
                let left = r.rect.left() + TAB_MARGIN;
                let at = egui::Rect::from_min_size(egui::pos2(left, r.rect.center().y - icon / 2.0), egui::Vec2::splat(icon));
                icons::paint(ui.painter(), at.shrink(0.5), pane_icon(pane), color);
                if width > icon + 1.0 {
                    let clip = egui::Rect::from_x_y_ranges(left..=left + width, r.rect.y_range());
                    let text = egui::pos2(left + icon + gap, r.rect.center().y - galley.size().y / 2.0);
                    ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())).galley_with_override_text_color(text, galley.clone(), color);
                }
                if open && !galley.elided { r } else { r.on_hover_text(title.text()) }
            }
            _ => PlainTab(title, 8.0).tab_ui(tiles, ui, id, tile, state),
        }
    }

    /// The panes of the window drawn.
    pub fn documents_in_window(&self, tiles: &egui_tiles::Tiles<Pane>) -> usize {
        tiles.tiles().filter(|t| matches!(t, egui_tiles::Tile::Pane(_))).count()
    }
}

/// Drops the settings of the texts of `owners` that are as their symbol gives them ([`text_fields::drop_given`]), in
/// the undo step before it: nothing is seen of it, so it is none of its own. Gives false while there is a step to
/// redo, which a change would take away.
fn drop_given_texts(session: &mut Session, owners: &BTreeSet<u64>) -> bool {
    if session.history.can_redo() {
        return false;
    }
    if text_fields::has_given(&session.prj, owners) {
        let before = session.history.state();
        let done = session.edit_typed(Origin::Editor, "drop_given_texts", |prj| {
            let mut copy = openecraft_core::engine::CopyOnWrite::new(prj);
            text_fields::drop_given(copy.write(), owners);
            Ok(copy.ops())
        });
        if done.is_ok() && session.history.state() != before {
            session.history.join_last();
        }
    }
    true
}

#[cfg(test)]
mod tests;
