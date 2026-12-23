use super::navigator::{page_icon, PageAction};
use super::projects_ui::{commands_on, plugin_off, Step};
use super::App;
use egui::RichText;
use openecraft_i18n::{tr, tr_fmt};
pub(crate) use openecraft_panes::app::switched_off_ui::*;

impl App {
    /// The switched-off pages beside page `i` of the page list, faint; a click opens one.
    pub(super) fn switched_off_rows(&self, ui: &mut egui::Ui, rows: &[PageRow]) -> PageAction {
        let mut action = PageAction::None;
        for row in rows.iter().filter(|_| !self.shell.hide_switched_off) {
            let text = RichText::new(format!("{}   {}", row.name, row.description)).weak().italics();
            let r = ui.push_id(("switched_off", row.id), |ui| ui.add(egui::Button::selectable(false, (page_icon(row.kind), text)))).inner;
            let r = match self.session.prj.switched_off_by(row.id) {
                Some(o) => r.on_hover_text(tr_fmt!("Page {} belongs to option {}, which is switched off.", row.name, o.name)),
                None => r,
            };
            if r.clicked() {
                action = PageAction::SwitchedOff(row.id);
            }
        }
        action
    }

    /// Shows the switched-off page `id` in a window; the page worked in stays.
    pub(super) fn open_switched_off_page(&mut self, id: u64) {
        let prj = &self.session.prj;
        self.switched_off_ui.page = OffPage::open(prj, prj.generation(), id, &self.editor);
    }

    pub(super) fn switched_off_windows(&mut self, ctx: &egui::Context) {
        self.switched_off_offer(ctx);
        self.switched_off_page_window(ctx);
    }

    /// The option of the faint item clicked, with the button that switches it on.
    fn switched_off_offer(&mut self, ctx: &egui::Context) {
        let Some((id, at)) = self.switched_off_ui.offer else { return };
        let Some((option, by_hand)) = self.option_off(id) else {
            self.switched_off_ui.offer = None;
            return;
        };
        let (window, esc) = self.dialogs.window(ctx, tr("Switched-off option"), "switched_off_option", Some(at));
        let (mut open, mut on) = (!esc, false);
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            let tag = self.session.prj.switched_off().filter(|item| item.id() == id).flat_map(|item| item.symbols()).map(|s| s.tag.as_str()).find(|t| !t.is_empty());
            ui.label(match tag {
                Some(tag) => tr_fmt!("{} belongs to option {}, which is switched off.", tag, option),
                None => tr_fmt!("The object belongs to option {}, which is switched off.", option),
            });
            on = self.switch_on_button(ui, by_hand);
        });
        if on {
            self.run_projects_step(ctx, Step::SetActive(option, true));
        }
        if !open || on {
            self.switched_off_ui.offer = None;
        }
    }

    fn switched_off_page_window(&mut self, ctx: &egui::Context) {
        let Some(mut view) = self.switched_off_ui.page.take() else { return };
        let done = !self.session.has_open_ops();
        if !view.follow(&self.session.prj, self.session.prj.generation(), done) {
            return;
        }
        let Some((option, by_hand)) = self.option_off(view.id) else { return };
        let name = openecraft_core::structure::page_full_name(view.page());
        let (window, esc) = self.dialogs.window(ctx, tr_fmt!("Page {}", name), "switched_off_page", None);
        let (mut open, mut on) = (!esc, false);
        window.open(&mut open).default_size([840.0, 620.0]).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr_fmt!("Page {} belongs to option {}, which is switched off.", name, option));
                on = self.switch_on_button(ui, by_hand);
            });
            view.ui(ui, !self.shell.hide_switched_off);
        });
        if on {
            self.run_projects_step(ctx, Step::SetActive(option, true));
            if let Some(i) = self.session.prj.pages.iter().position(|p| p.id == view.id) {
                self.goto_page(i, 0);
                return;
            }
        }
        if open {
            self.switched_off_ui.page = Some(view);
        }
    }

    /// The name of the inactive option of the item or page `id` and whether it is switched by hand.
    fn option_off(&self, id: u64) -> Option<(String, bool)> {
        self.session.prj.switched_off_by(id).map(|o| (o.name.clone(), o.condition.trim().is_empty()))
    }

    fn switch_on_button(&self, ui: &mut egui::Ui, by_hand: bool) -> bool {
        let on = commands_on(&self.plugins);
        let why = match () {
            () if !on => plugin_off(),
            () if !by_hand => tr("Follows its condition: use Apply conditions"),
            () => tr("You may only view this project."),
        };
        ui.add_enabled(on && by_hand && !self.view_only(), egui::Button::new(tr("Switch the option on"))).on_disabled_hover_text(why).clicked()
    }
}

#[cfg(test)]
mod tests;
