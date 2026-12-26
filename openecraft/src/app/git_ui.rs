use super::*;
pub(crate) use openecraft_panes::app::git_ui::*;

impl App {
    /// File › Open project › Clone git repository: the dialog, and the project of the clone once it is there. The Git pane
    /// then offers what its repository lacks on this computer.
    pub(super) fn git_clone_window(&mut self, ctx: &egui::Context) {
        let opened = |app: &App| !app.closed && app.session.file_name.as_deref().map(std::path::Path::new) == app.git_clone.opening.as_deref();
        if self.git_clone.opening.is_some() && opened(self) {
            self.git_clone.opening = None;
            self.show_pane(Pane::Tool(ToolPane::Git));
        }
        if !self.git_clone.open {
            return;
        }
        if self.git_clone.runner.is_none() {
            self.git_clone.runner = Some(crate::jobs::runner(ctx));
        }
        let (window, esc) = self.dialogs.window(ctx, tr("Clone git repository"), "git_clone", None);
        let mut open = !esc;
        let mut project = None;
        window.open(&mut open).resizable(false).show(ctx, |ui| project = self.git_clone.ui(ui));
        // While it runs there is Cancel, which tells what became of it.
        self.git_clone.open = project.is_none() && (open || self.git_clone.busy());
        if let Some((project, text)) = project {
            self.notify_ok(ctx, text);
            self.request_replace(ctx, Replace::Path(project.display().to_string()));
        }
    }
}

#[cfg(test)]
mod tests;
