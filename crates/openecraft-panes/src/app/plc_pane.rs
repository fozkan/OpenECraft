//! The PLC pane (roadmap 2.41 PR 6, `docs/roadmap/plans/2-41-views.md`; F10.9): the PLC cards with
//! their channels in address order from the view chosen ([`PaneViews`]), which [`Session::view`] builds
//! once per analysis, by station and rack in the shipped view. The view is asked again only when the
//! analysis or the filter changed ([`PlcPane::update`]), so an idle frame evaluates no row.

use super::navigator::free_entry;
use openecraft_ui::row_menu::{self, Offered};
use super::pane_views::{self, PaneViews};
use super::remote_ui::kept;
use super::*;
use crate::editor::PlacePayload;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef};
use openecraft_view::{PlcPoint, TreeNode, ViewParams, ViewRows};
use std::sync::Arc;

/// The cards with their channels, in their order.
type Cards = Vec<(String, Vec<PlcPoint>)>;

/// A group of the view (a station, a rack): its heading, the groups below it, then its cards.
#[derive(Debug, Default, PartialEq)]
pub struct Group {
    pub heading: String,
    pub groups: Vec<Group>,
    pub cards: Cards,
}

/// The PLC pane: the filter and the channels of the view by card.
#[derive(Default)]
pub struct PlcPane {
    pub filter: String,
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`PlcPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The state ([`stamp`]) and the filter the view was last asked for, also when it could not be
    /// had: the error holds until something changes.
    asked: Option<((u64, u64), String)>,
    /// The groups with their cards.
    kept: Group,
    error: Option<String>,
}

/// What a click in the pane of the PLC cards or the strips asks for.
#[derive(Default)]
pub struct PlacesOut {
    /// A placed one: the page and its symbol.
    pub jump: Option<(usize, u64)>,
    /// A free one, placed with the next click into the page.
    pub place: Option<PlacePayload>,
    /// Free ones, each placed with one of the next clicks.
    pub place_all: Vec<PlacePayload>,
    /// An unplaced function to delete, by its id.
    pub delete: Option<u64>,
}

/// The analysis of the moment; while there is only the empty one (ID 0: the project is opened, or
/// built again after pages or devices changed) also the generation of the project.
fn stamp(session: &Session) -> (u64, u64) {
    let id = session.analysis.id;
    (id, if id == 0 { session.prj.generation() } else { 0 })
}

impl PlcPane {
    /// Whether the channels are those of the analysis and the filter of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked.as_ref().is_some_and(|(at, filter)| *at == stamp(session) && *filter == self.filter)
    }

    /// The cards shown with their channels, in their order.
    pub fn cards(&self) -> impl Iterator<Item = &(String, Vec<PlcPoint>)> {
        fn all<'a>(g: &'a Group, out: &mut Vec<&'a (String, Vec<PlcPoint>)>) {
            g.groups.iter().for_each(|g| all(g, out));
            out.extend(&g.cards);
        }
        let mut out = Vec::new();
        all(&self.kept, &mut out);
        out.into_iter()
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
        self.asked = Some((stamp(session), self.filter.clone()));
        let params = ViewParams { inputs: pane_views::inputs(&self.def, &self.filter), ..Default::default() };
        (self.kept, self.error) = match session.view(plugins, &self.def.name, &params) {
            Ok((tree, rows)) => (plc_groups(&self.def, &tree, rows), rows.error.clone()),
            Err(e) => (Group::default(), Some(e)),
        };
    }

    /// The cards, each open with its channels: a click on a placed one leads to it, a free one is
    /// dragged into the page or placed by a click.
    /// `sections`: what working sections keep off the project, with the reason.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, sections: &[Arc<ReadOnly>]) -> PlacesOut {
        let mut out = PlacesOut::default();
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            let w = ui.available_width().max(80.0);
            ui.add_enabled(pane_views::takes_filter(&self.def), egui::TextEdit::singleline(&mut self.filter).hint_text(tr("Filter channels…")).desired_width(w));
        });
        self.shown = true;
        if !self.is_current(session) {
            // The channels follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        egui::ScrollArea::vertical().id_salt("plc_nav").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.label(e.as_str());
            } else if self.kept.groups.is_empty() && self.kept.cards.is_empty() {
                ui.weak(tr("No PLC cards in the project."));
            }
            draw(ui, &self.kept, sections, &mut out);
        });
        out
    }
}

/// The groups below `g` and its cards, each open with its channels: a click on a placed one leads to
/// it, a free one is dragged into the page or placed by a click.
fn draw(ui: &mut egui::Ui, g: &Group, sections: &[Arc<ReadOnly>], out: &mut PlacesOut) {
    for (n, sub) in g.groups.iter().enumerate() {
        pane_views::headed(ui, n, &sub.heading, |ui| draw(ui, sub, sections, out));
    }
    for (card, points) in &g.cards {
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
                        let payload = PlacePayload { symbol: u.symbol, tag: u.tag.clone(), label: u.label.clone(), pins: u.pins.clone(), stored: 0 };
                        if free_entry(ui, ("plc_free", &u.tag, &u.label), payload.clone(), point.title(), shut) {
                            out.place = Some(payload);
                        }
                    }
                    PlcPoint::Card(_) => {}
                }
                menu.end(ui);
            }
        });
    }
}

/// The rows of the view `tree` of PLC channels as groups with their cards: a level by card gives
/// the cards of a group, any other level a group, a station or a rack without a name one of its
/// own heading. A lone group of cards without a key, as all are in a project without stations,
/// gives no group. A card without channels keeps its row as a card without them.
fn plc_groups(def: &ViewDef, tree: &TreeNode, rows: &ViewRows) -> Group {
    fn below(node: &TreeNode, out: &mut Vec<usize>) {
        out.extend(&node.rows);
        node.children.iter().for_each(|c| below(c, out));
    }
    let mut at = tree.rows.clone();
    let mut groups: Vec<(bool, Group)> = Vec::new();
    for c in &tree.children {
        let format = match c.level().and_then(|l| def.levels.get(l)).map(|l| &l.by) {
            Some(LevelKey::Format(f)) => f.trim(),
            _ => "",
        };
        if format == "channel.card" {
            below(c, &mut at);
            continue;
        }
        let none = c.id().is_empty();
        let heading = match format {
            "channel.station" if none => tr("No station").to_string(),
            "channel.rack" if none => tr("No rack").to_string(),
            "channel.rack" => tr_fmt!("Rack {}", c.title).to_string(),
            _ => c.title.clone(),
        };
        groups.push((none, Group { heading, ..plc_groups(def, c, rows) }));
    }
    at.sort_unstable();
    let mut cards = by_tag(at.into_iter().filter_map(|i| rows.rows[i].plc_point().cloned()), PlcPoint::card);
    cards.iter_mut().for_each(|c| c.1.retain(|p| !matches!(p, PlcPoint::Card(_))));
    match groups.as_slice() {
        [(true, _)] if cards.is_empty() => groups.pop().map(|g| g.1).unwrap_or_default(),
        _ => Group { heading: String::new(), groups: groups.into_iter().map(|g| g.1).collect(), cards },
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
