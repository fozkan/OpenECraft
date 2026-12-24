//! The Connections pane (roadmap 2.41 PR 5, `docs/roadmap/plans/2-41-views.md`): the numbering
//! units of the view chosen ([`PaneViews`]), from [`Session::view`], which builds them once per
//! analysis. The view is asked again only when the analysis or the filter changed
//! ([`ConnectionsPane::update`]), so an idle frame evaluates no row; only the lines on screen are
//! drawn.

use super::pane_views::{self, PaneViews};
use super::*;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_view::{ViewParams, WireUnit};

/// A line of the pane.
enum Line {
    /// The heading of a group of the view.
    Group(String),
    Unit(WireUnit),
}

/// What the lines were made for.
#[derive(Clone, Debug, PartialEq)]
struct Stamp {
    analysis: u64,
    filter: String,
}

/// The Connections pane: the filter and the numbering units it keeps.
#[derive(Default)]
pub struct ConnectionsPane {
    pub filter: String,
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`ConnectionsPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// What the view was last asked for, also when it could not be had: the error holds until
    /// something changes.
    asked: Option<Stamp>,
    kept: Option<Vec<Line>>,
    error: Option<String>,
}

/// What a click in the pane asks for.
#[derive(Default)]
pub struct ConnectionsOut {
    /// A wire: the page and its id.
    pub jump: Option<(usize, u64)>,
    /// The wires of a unit, to select those on the page shown.
    pub select: Option<Vec<(usize, u64)>>,
    /// The wire in whose middle a connection definition point is placed.
    pub define: Option<(usize, u64)>,
}

impl ConnectionsPane {
    fn stamp(&self, session: &Session) -> Stamp {
        Stamp { analysis: session.analysis.id, filter: self.filter.clone() }
    }

    /// Whether the units are those of the analysis and the filter of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked.as_ref().is_some_and(|s| *s == self.stamp(session))
    }

    /// The units shown, in their order.
    pub fn units(&self) -> impl Iterator<Item = &WireUnit> {
        self.kept.iter().flatten().filter_map(|l| if let Line::Unit(u) = l { Some(u) } else { None })
    }

    /// Brings the units up to date, if the pane was drawn since the last call; before the panes
    /// are drawn, while the index is in the session.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::WireUnit);
        if self.def == def && self.is_current(session) {
            return;
        }
        self.def = def;
        self.asked = Some(self.stamp(session));
        let params = ViewParams { inputs: pane_views::inputs(&self.def, &self.filter), ..Default::default() };
        match session.view(plugins, &self.def.name, &params) {
            Ok((tree, rows)) => {
                let mut lines = Vec::new();
                for (heading, at) in pane_views::groups(&self.def, &tree, &[]) {
                    lines.extend((!heading.is_empty()).then_some(Line::Group(heading)));
                    lines.extend(at.into_iter().filter_map(|i| rows.rows[i].unit().cloned().map(Line::Unit)));
                }
                self.kept = Some(lines);
                self.error = rows.error.clone();
            }
            Err(e) => {
                self.kept = None;
                self.error = Some(e);
            }
        }
    }

    /// The filter and the lines on screen; `can_define`: the command that places a connection
    /// definition point is there.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, can_define: bool) -> ConnectionsOut {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            let w = ui.available_width().max(80.0);
            ui.add_enabled(pane_views::takes_filter(&self.def), egui::TextEdit::singleline(&mut self.filter).hint_text(tr("Filter connections…")).desired_width(w));
        });
        self.shown = true;
        if !self.is_current(session) {
            // The units follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        let mut out = ConnectionsOut::default();
        if let Some(e) = &self.error {
            ui.label(e.as_str());
        }
        ui.weak(tr_fmt!("{} connections", self.units().count()));
        let lines = self.kept.as_deref().unwrap_or(&[]);
        let row_h = ui.spacing().interact_size.y.max(20.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, lines.len(), |ui, range| {
            for line in &lines[range] {
                let unit = match line {
                    Line::Unit(unit) => unit,
                    Line::Group(title) => {
                        ui.add_sized([ui.available_width(), row_h], egui::Label::new(RichText::new(title).strong()).truncate().halign(egui::Align::Min));
                        continue;
                    }
                };
                let first = unit.wires[0];
                let r = ui.add(egui::Button::selectable(false, RichText::new(unit.title()).monospace()).truncate());
                if r.clicked() {
                    out.jump = Some(first);
                }
                r.context_menu(|ui| {
                    if ui.button(tr("Show")).clicked() {
                        out.jump = Some(first);
                    }
                    if ui.button(tr("Select wires on this page")).clicked() {
                        out.select = Some(unit.wires.clone());
                    }
                    if ui.add_enabled(can_define, egui::Button::new(tr("Place connection definition point"))).on_hover_text(tr("In the middle of the first wire")).on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                        out.define = Some(first);
                    }
                });
            }
        });
        out
    }
}

#[cfg(test)]
mod tests;
