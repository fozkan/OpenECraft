//! The Generate cables dialog (roadmap F09.7): the settings of a run with a preview of the cables
//! it makes. The run itself is the command `generate_lines` of the plugin `routing`.

use crate::session::Session;
use egui::RichText;
use openecraft_core::cablegen::{self, Options, Outcome, Scope};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The connections the dialog offers to look at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    #[default]
    Project,
    Page,
    /// The devices selected on the page.
    Selection,
}

#[derive(Default)]
pub struct CableGen {
    pub show: bool,
    pub range: Range,
    pub per_function: bool,
    pub no_lines: bool,
    /// What a run would do, with the project, the analysis and the settings it is of.
    preview: Option<((u64, u64, Options), Outcome)>,
}

/// What a click in the dialog asks for.
#[derive(Default)]
pub struct CableGenOut {
    /// A command of the plugin `routing` and its arguments: one undo step.
    pub command: Option<(&'static str, Value)>,
    pub close: bool,
}

/// The tags of the devices among `selection` on the page shown.
pub fn selected_devices(session: &Session, selection: &BTreeSet<u64>) -> BTreeSet<String> {
    let symbols = session.prj.pages.get(session.page).into_iter().flat_map(|pg| &pg.symbols);
    symbols.filter(|s| selection.contains(&s.id) && !s.tag.is_empty()).map(|s| s.tag.clone()).collect()
}

impl CableGen {
    /// The settings chosen, for the devices `selected`.
    pub fn options(&self, session: &Session, selected: &BTreeSet<String>) -> Options {
        let scope = match self.range {
            Range::Project => Scope::Project,
            Range::Page => Scope::Pages(session.prj.pages.get(session.page).map(|pg| pg.id).into_iter().collect()),
            Range::Selection => Scope::Devices(selected.clone()),
        };
        Options { scope, per_function: self.per_function, draw: !self.no_lines }
    }

    /// The arguments of `generate_lines` for these settings.
    pub fn args(&self, session: &Session, selected: &BTreeSet<String>) -> Value {
        let mut args = json!({ "per_function": self.per_function, "draw": !self.no_lines });
        match self.range {
            Range::Project => {}
            Range::Page => args["pages"] = session.prj.pages.get(session.page).map(openecraft_core::structure::page_full_name).unwrap_or_default().into(),
            Range::Selection => args["devices"] = selected.iter().cloned().collect::<Vec<_>>().join(",").into(),
        }
        args
    }

    /// Brings the preview up to date; `None` while the project is analysed.
    fn preview(&mut self, session: &Session, selected: &BTreeSet<String>) -> Option<&Outcome> {
        // The connections of an older analysis can name what is gone.
        if !session.analysis_current() {
            return None;
        }
        let state = (session.prj.generation(), session.analysis.id, self.options(session, selected));
        if self.preview.as_ref().is_none_or(|(of, _)| *of != state) {
            let out = cablegen::generate(&mut session.prj.clone(), &session.analysis.connections, &state.2);
            self.preview = Some((state, out));
        }
        self.preview.as_ref().map(|(_, out)| out)
    }

    /// The contents of the dialog; `can`: the commands are there.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, selected: &BTreeSet<String>, can: bool) -> CableGenOut {
        let mut out = CableGenOut::default();
        ui.label(tr("Makes cables for the connections that have none. A further run replaces the cables made here; cables made by hand stay."));
        ui.add_space(4.0);
        ui.radio_value(&mut self.range, Range::Project, tr("Connections between locations, whole project"));
        ui.radio_value(&mut self.range, Range::Page, tr("Connections between locations, current page"));
        ui.add_enabled_ui(!selected.is_empty() || self.range == Range::Selection, |ui| {
            ui.radio_value(&mut self.range, Range::Selection, tr("All connections of the selected devices"));
        });
        ui.add_space(4.0);
        ui.checkbox(&mut self.per_function, tr("A cable for each symbol of a device")).on_hover_text(tr("E.g. one for the motor and one for its brake; otherwise one cable per pair of devices"));
        let mut lines = !self.no_lines;
        ui.checkbox(&mut lines, tr("Draw cable definition lines"));
        self.no_lines = !lines;
        ui.separator();
        let mut work = false;
        match self.preview(session, selected) {
            None => {
                ui.weak(tr("The project is being analysed…"));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            Some(run) => {
                work = !run.removed.is_empty() || run.cables.iter().any(|c| c.changed);
                preview_table(ui, run);
            }
        }
        ui.separator();
        let generated = session.prj.cables.iter().filter(|c| c.generated).count();
        ui.horizontal_wrapped(|ui| {
            let off = tr("The plugin of this command is switched off");
            if ui.add_enabled(can && work, egui::Button::new(tr("Generate cables"))).on_disabled_hover_text(if can { tr("Nothing to generate") } else { off }).clicked() {
                out.command = Some(("generate_lines", self.args(session, selected)));
            }
            if ui.add_enabled(can && generated > 0, egui::Button::new(tr("Delete generated cables"))).on_hover_text(tr("With their definition lines, in the whole project")).clicked() {
                out.command = Some(("delete_generated_cables", json!({})));
            }
            if ui.add_enabled(can && generated > 0, egui::Button::new(tr("Keep as manual cables"))).on_hover_text(tr("Later runs leave the cables generated so far alone")).clicked() {
                out.command = Some(("keep_generated_cables", json!({})));
            }
            out.close = ui.button(tr("Close")).clicked();
        });
        out
    }
}

fn preview_table(ui: &mut egui::Ui, run: &Outcome) {
    if run.cables.is_empty() && run.removed.is_empty() && run.held == 0 {
        ui.label(tr("No connection without a cable here. Connections between locations need a location (+) in the tags of both devices."));
    }
    if !run.cables.is_empty() {
        egui::ScrollArea::both().max_height(260.0).show(ui, |ui| {
            openecraft_ui::ui_kit::table("cablegen").num_columns(6).show(ui, |ui| {
                openecraft_ui::ui_kit::table_header(ui, &[tr("Cable"), tr("From"), tr("To"), tr("Cores"), tr("Cross-section"), ""]);
                for c in &run.cables {
                    ui.monospace(&c.tag);
                    ui.monospace(&c.from);
                    ui.monospace(&c.to);
                    ui.label(c.cores.iter().map(|(core, _)| core.as_str()).collect::<Vec<_>>().join(" "));
                    // No connection gives one: it stays open, never a made-up value.
                    ui.label(if c.cross_section.is_empty() { "–" } else { &c.cross_section });
                    ui.label(RichText::new(if c.new { tr("new cable") } else if c.changed { tr("cable changes") } else { tr("cable stays as it is") }).weak());
                    ui.end_row();
                }
            });
        });
    }
    if !run.removed.is_empty() {
        ui.label(tr_fmt!("Removed: {}", run.removed.join(", ")));
    }
    if !run.released.is_empty() {
        ui.label(tr_fmt!("Unchanged, on released pages: {}", run.released.join(", ")));
    }
    if run.held > 0 {
        ui.label(tr_fmt!("Connections left without a cable, as they end on released pages: {}", run.held));
    }
}

#[cfg(test)]
mod tests;
