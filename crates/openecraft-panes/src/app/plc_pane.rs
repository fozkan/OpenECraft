//! The PLC pane (roadmap 2.41 PR 6, `docs/roadmap/plans/2-41-views.md`): the PLC cards with their
//! channels in address order from the view chosen ([`PaneViews`]), which [`Session::view`] builds once per
//! analysis. The view is asked again only when the analysis changed ([`PlcPane::update`]), so an
//! idle frame evaluates no row.

use super::navigator::free_entry;
use openecraft_ui::row_menu::{self, Offered};
use super::pane_views::{self, PaneViews};
use super::remote_ui::kept;
use super::*;
use crate::editor::PlacePayload;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_view::{PlcPoint, ViewParams};
use std::sync::Arc;

/// The cards with their channels, in their order.
type Cards = Vec<(String, Vec<PlcPoint>)>;

/// The PLC pane: the channels of the view by card.
#[derive(Default)]
pub struct PlcPane {
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`PlcPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The state the view was last asked for ([`stamp`]), also when it could not be had: the error
    /// holds until something changes.
    asked: Option<(u64, u64)>,
    /// The cards below the heading of their group.
    kept: Vec<(String, Cards)>,
    error: Option<String>,
}

/// What a click in the pane of the PLC cards or the strips asks for.
#[derive(Default)]
pub struct PlacesOut {
    /// A placed one: the page and its symbol.
    pub jump: Option<(usize, u64)>,
    /// A free one, placed with the next click into the page.
    pub place: Option<PlacePayload>,
}

/// The analysis of the moment; while there is only the empty one (ID 0: the project is opened, or
/// built again after pages or devices changed) also the generation of the project.
fn stamp(session: &Session) -> (u64, u64) {
    let id = session.analysis.id;
    (id, if id == 0 { session.prj.generation() } else { 0 })
}

impl PlcPane {
    /// Whether the channels are those of the analysis of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked == Some(stamp(session))
    }

    /// The cards shown with their channels, in their order.
    pub fn cards(&self) -> impl Iterator<Item = &(String, Vec<PlcPoint>)> {
        self.kept.iter().flat_map(|g| &g.1)
    }

    /// Brings the channels up to date, if the pane was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::PlcPoint);
        if self.def == def && self.is_current(session) {
            return;
        }
        self.def = def;
        self.asked = Some(stamp(session));
        (self.kept, self.error) = match session.view(plugins, &self.def.name, &ViewParams::default()) {
            Ok((tree, rows)) => {
                let cards = |at: Vec<usize>| by_tag(at.into_iter().filter_map(|i| rows.rows[i].plc_point().cloned()), PlcPoint::card);
                (pane_views::groups(&self.def, &tree, &["channel.card"]).into_iter().map(|(heading, at)| (heading, cards(at))).collect(), rows.error.clone())
            }
            Err(e) => (Vec::new(), Some(e)),
        };
    }

    /// The cards, each open with its channels: a click on a placed one leads to it, a free one is
    /// dragged into the page or placed by a click.
    /// `sections`: what working sections keep off the project, with the reason.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, sections: &[Arc<ReadOnly>]) -> PlacesOut {
        let mut out = PlacesOut::default();
        self.shown = true;
        if !self.is_current(session) {
            // The channels follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        egui::ScrollArea::vertical().id_salt("plc_nav").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.label(e.as_str());
            } else if self.kept.is_empty() {
                ui.weak(tr("No PLC cards in the project."));
            }
            for (n, (heading, cards)) in self.kept.iter().enumerate() {
                pane_views::headed(ui, n, heading, |ui| {
                    for (card, points) in cards {
                        openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(card_title(card, points)).monospace()), ("plc_card", card), |ui| {
                            kept_device(ui, sections, card);
                            let shut = kept(sections, |l| l.symbols(card));
                            for point in points {
                                let menu = row_menu::begin(ui, ("point", card, point.title()));
                                match point {
                                    PlcPoint::Placed(p) => {
                                        if ui.selectable_label(false, point.title()).on_hover_text(&p.location).offered(tr("Show")).clicked() {
                                            out.jump = point.place();
                                        }
                                    }
                                    PlcPoint::Free(u) => {
                                        let payload = PlacePayload { symbol: u.symbol, tag: u.tag.clone(), label: u.label.clone(), pins: u.pins.clone() };
                                        if free_entry(ui, ("plc_free", &u.tag, &u.label), payload.clone(), point.title(), shut) {
                                            out.place = Some(payload);
                                        }
                                    }
                                }
                                menu.end(ui);
                            }
                        });
                    }
                });
            }
        });
        out
    }
}

/// Why the device `tag` of a navigator is read only, on top of what it lists.
pub(super) fn kept_device(ui: &mut egui::Ui, sections: &[Arc<ReadOnly>], tag: &str) {
    if let Some(why) = kept(sections, |l| l.device(tag).or_else(|| l.symbols(tag))) {
        ui.label(RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
    }
}

/// The title of a card: how many of its channels are placed and free.
fn card_title(card: &str, points: &[PlcPoint]) -> String {
    let placed = points.iter().filter(|p| p.place().is_some()).count();
    match points.len() - placed {
        0 => format!("{card}  ({placed})"),
        free => tr_fmt!("{}  ({} placed, {} free)", card, placed, free),
    }
}

/// The rows of a view by the tag of their device, in the order each device comes first.
pub(super) fn by_tag<T>(rows: impl Iterator<Item = T>, tag: impl Fn(&T) -> &str) -> Vec<(String, Vec<T>)> {
    let mut out: Vec<(String, Vec<T>)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for row in rows {
        let i = *at.entry(tag(&row).to_string()).or_insert_with_key(|t| {
            out.push((t.clone(), Vec::new()));
            out.len() - 1
        });
        out[i].1.push(row);
    }
    out
}

#[cfg(test)]
mod tests;
