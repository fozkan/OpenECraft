use super::*;
use crate::commands;
pub(crate) use openecraft_panes::app::start_page::*;

impl App {
    /// The projects of the project server, apart from the local files: a click opens
    /// one there (asking before unsaved changes are dropped).
    pub(super) fn server_projects(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr_fmt!("Projects on the project server {}", self.remote.url)).strong());
        let has_user = self.remote.named();
        ui.horizontal(|ui| {
            if ui.add_enabled_ui(!self.remote.busy(), |ui| icons::text_button(ui, Icon::Rotate, tr("List projects"))).inner.clicked() {
                self.remote.list_again();
            }
            let d = commands::def(Cmd::ProjectServer);
            if icons::text_button(ui, d.icon, tr(d.title)).on_hover_text(tr("Server address and sign-in")).clicked() {
                self.run(&ui.ctx().clone(), Cmd::ProjectServer);
            }
            if self.remote.busy() {
                ui.spinner();
            }
            ui.weak(&self.remote.status);
        });
        if !has_user {
            ui.colored_label(crate::style::lock(), tr("Enter a user name: other users see it on your locks."));
        }
        let mut open = None;
        let view = &mut self.remote.folder_view;
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut view.filter, 200.0).hint_text(tr("Search all folders…")));
        let folders = self.remote.folders.clone().unwrap_or_default();
        let searching = !view.filter.trim().is_empty();
        for row in crate::remote::folders::rows(&folders, &self.remote.projects, &view.open, &view.filter) {
            match row {
                crate::remote::folders::Row::Folder { path, depth, open: shown, projects } => {
                    ui.horizontal(|ui| {
                        ui.add_space(depth as f32 * 16.0);
                        let icon = if shown { Icon::ChevronDown } else { Icon::ChevronRight };
                        let name = openecraft_core::collab::folders::folder_name(&path);
                        if icons::text_button(ui, icon, name).on_hover_text(tr_fmt!("{} projects", projects)).clicked() && !searching {
                            if shown {
                                view.open.remove(&path);
                            } else {
                                view.open.insert(path.clone());
                            }
                        }
                    });
                }
                crate::remote::folders::Row::Project { index, depth } => {
                    let p = &self.remote.projects[index];
                    ui.horizontal(|ui| {
                        ui.add_space(depth as f32 * 16.0);
                        icons::show(ui, Icon::Server, 16.0);
                        let r = ui.add_enabled(has_user, egui::Link::new(&p.name));
                        if r.on_hover_text(tr_fmt!("{} pages, users: {}", p.pages, p.users.join(", "))).clicked() {
                            open = Some(p.name.clone());
                        }
                        ui.weak(&p.title);
                    });
                }
            }
        }
        if let Some(name) = open {
            self.request_replace(&ui.ctx().clone(), Replace::Shared(name));
        }
    }

    /// The example projects, simplest first: a click opens one (asking before unsaved
    /// changes are dropped).
    pub(super) fn example_list(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Example projects")).strong());
        ui.weak(tr("Each example builds on the one before and shows more of the features."));
        if let Some(key) = example_rows(ui) {
            self.open_example(ui.ctx(), key);
        }
    }

    /// Opens an example project (asking before unsaved changes are dropped).
    fn open_example(&mut self, ctx: &egui::Context, key: &'static str) {
        self.pending_example = Some(key);
        self.backstage = None;
        self.run(ctx, Cmd::OpenExample);
    }

    /// Does what a click on the welcome page asked.
    pub(super) fn start_asked(&mut self, ctx: &egui::Context, ask: StartAsk) {
        match ask {
            StartAsk::Run(cmd) => self.run(ctx, cmd),
            StartAsk::Open(path) => self.request_replace(ctx, Replace::Path(path)),
            StartAsk::AllRecent => self.backstage = Some(crate::ribbon::Page::Open),
            StartAsk::Chapter(n) => self.help_chapter(n),
            StartAsk::Example(key) => self.open_example(ctx, key),
        }
    }
}

#[cfg(test)]
mod tests;
