use super::*;
pub(crate) use openecraft_panes::app::config_ui::*;

impl App {
    /// Does what the pane of the configurator asked the window for.
    pub(super) fn configurator_asked(&mut self, ctx: &egui::Context, out: ConfigOut) {
        self.tell(ctx, out.told);
        if out.generated {
            self.editor.selection.clear();
        }
        if out.configured {
            let all = openecraft_core::ops::all_ids(&self.session.prj.pages[self.session.page]);
            self.editor.selection.retain(|id| all.contains(id));
            ctx.request_repaint();
        }
        if let Some((page, item)) = out.goto {
            if let Some(at) = self.session.prj.pages.iter().position(|p| p.id == page) {
                self.goto(at, item);
            }
        }
    }
}

#[cfg(test)]
mod tests;
