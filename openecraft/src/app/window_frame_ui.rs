use super::*;
use eframe::glow::{self, HasContext};
use egui::Rect;
pub(crate) use openecraft_panes::app::window_frame_ui::*;

impl App {
    /// `--system-title-bar`: the main window was opened with the frame of the system; it
    /// keeps it, and the setting is turned on (and stored) so that later starts do too.
    pub(super) fn keep_system_title_bar(&mut self) {
        self.shell.system_title_bar = true;
        self.decorated = true;
    }

    /// Whether the main window has the title bar of the app.
    pub(super) fn own_title_bar(&self) -> bool {
        self.title_bar_choice() && !self.shell.system_title_bar && !self.ribbon_window && !self.driver_frame
    }

    /// The setting "Graphics card" for the pages (every editor: the page worked in, second pages, the
    /// projects in windows of their own) and the 3D views; `gl`: the context egui paints with.
    pub(super) fn follow_graphics_card(&mut self, gl: Option<&std::sync::Arc<glow::Context>>) {
        self.panel_ui.gpu_3d = self.shell.gpu_3d && gl.is_some();
        self.lighting.view.gpu_3d = self.panel_ui.gpu_3d;
        self.editor.use_graphics_card(gl.filter(|_| openecraft_canvas::scene2d::gpu::wanted(self.shell.gpu_3d)));
        for editor in self.views.slots.iter_mut().map(|s| &mut s.editor).chain(self.parked.iter_mut().map(|p| &mut p.editor)) {
            editor.share_graphics_card(&self.editor);
        }
    }

    /// Reads the graphics card and driver once, on the first frame: for bug reports and
    /// to keep the frame of the system for a driver that draws the window shifted
    /// without it.
    pub(super) fn read_graphics(&mut self, gl: Option<&glow::Context>) {
        if self.graphics.is_some() {
            return;
        }
        let Some(gl) = gl else {
            self.graphics = Some("none".into());
            return;
        };
        // SAFETY: plain queries of strings on the context eframe made current for the frame.
        let [vendor, renderer, version] = [glow::VENDOR, glow::RENDERER, glow::VERSION].map(|name| unsafe { gl.get_parameter_string(name) });
        self.graphics = Some(graphics_text(&vendor, &renderer, &version));
        self.driver_frame = frame_needed_by_driver(&vendor, &renderer, &version);
        if self.driver_frame {
            log::info!("the main window keeps the frame of the system for this graphics driver: {vendor}, {renderer}, {version}");
        }
    }

    /// Whether the user can choose the title bar of the main window (Settings ›
    /// Appearance): where the app draws its own.
    pub(super) fn title_bar_choice(&self) -> bool {
        openecraft_ui::io::OWN_TITLE_BAR && self.own_windows
    }

    /// The frame of the system the main window is to get or lose: the setting changed or
    /// the window was opened without the frame the setting wants.
    pub(super) fn decorations_to_send(&mut self) -> Option<bool> {
        if !self.title_bar_choice() {
            return None;
        }
        let decorated = !self.own_title_bar();
        (decorated != self.decorated).then(|| {
            self.decorated = decorated;
            decorated
        })
    }

    /// Gives the main window the title bar the setting asks for.
    pub(super) fn follow_title_bar(&mut self, ctx: &egui::Context) {
        if let Some(decorated) = self.decorations_to_send() {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Decorations(decorated));
        }
    }

    /// The quick access row as title bar, called before its widgets (they take their
    /// clicks, the free room moves the window).
    pub(super) fn title_bar_drag(&self, ui: &mut egui::Ui) {
        if !self.own_title_bar() {
            return;
        }
        // From the top and the left edge of the window: its margin moves it too.
        let row = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), ui.spacing().interact_size.y));
        let bounds = ui.clip_rect();
        let rect = row.with_min_y(bounds.top()).with_min_x(bounds.left()).with_max_x(bounds.right());
        let r = ui.interact(rect, egui::Id::unique("title_bar"), egui::Sense::click_and_drag());
        let ctx = ui.ctx();
        if r.double_clicked() {
            let (maximized, fullscreen) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
            for cmd in maximize_or_restore(maximized, fullscreen) {
                ctx.send_viewport_cmd(cmd);
            }
        } else if r.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }

    /// Minimize, maximize or restore and close at the right end of the title bar (in a
    /// layout from right to left).
    pub(super) fn caption_buttons(&mut self, ui: &mut egui::Ui) {
        if !self.own_title_bar() {
            return;
        }
        let ctx = ui.ctx().clone();
        let (maximized, fullscreen) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
        // Closing asks about unsaved changes, as the close button of the system did.
        if icons::caption_button(ui, Icon::Close, tr("Close"), true).clicked() {
            self.run(&ctx, Cmd::Quit);
        }
        let (icon, label) = if maximized || fullscreen { (Icon::WindowRestore, tr("Restore down")) } else { (Icon::WindowMaximize, tr("Maximize")) };
        if icons::caption_button(ui, icon, label, false).clicked() {
            for cmd in maximize_or_restore(maximized, fullscreen) {
                ctx.send_viewport_cmd(cmd);
            }
        }
        if icons::caption_button(ui, Icon::WindowMinimize, tr("Minimize"), false).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        ui.separator();
    }

    /// The title bar alone, while the window shows no ribbon (a project opening).
    pub(super) fn bare_title_bar(&mut self, ui: &mut egui::Ui) {
        if !self.own_title_bar() {
            return;
        }
        egui::Panel::top("bare_title_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                self.title_bar_drag(ui);
                logos::show_openecraft(ui, ui.spacing().interact_size.y);
                ui.label(egui::RichText::new(tr("OpenECraft")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.caption_buttons(ui));
            });
        });
        self.resize_edges(&ui.ctx().clone());
    }

    /// The edges of the main window resize it: it has no frame of the system.
    pub(super) fn resize_edges(&self, ctx: &egui::Context) {
        let (maximized, fullscreen) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
        if !self.own_title_bar() || maximized || fullscreen {
            return;
        }
        for (n, (direction, rect, cursor)) in edges(ctx.content_rect(), EDGE).into_iter().enumerate() {
            egui::Area::new(egui::Id::unique(("resize_edge", n))).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
                let (_, r) = ui.allocate_exact_size(rect.size(), egui::Sense::drag());
                if r.hovered() || r.dragged() {
                    ui.ctx().set_cursor_icon(cursor);
                }
                if r.drag_started_by(egui::PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests;
