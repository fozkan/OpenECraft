//! The Unplaced pane (roadmap 2.41 PR 7, `docs/roadmap/plans/2-41-views.md`): the free PLC channels,
//! functions of the parts and defined potentials of the view chosen ([`PaneViews`]), from
//! [`Session::view`]; the insert center lists all rows of the shipped view `unplaced`
//! ([`UnplacedPane::entries`]). The view is
//! asked again only when the project, the parts database or the language changed
//! ([`UnplacedPane::update`]), so an idle frame evaluates no row.

use super::plc_pane::{by_tag, PlacesOut};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use super::pane_views::{self, PaneViews};
use super::remote_ui::kept;
use super::*;
use crate::editor::PlacePayload;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::parts::PartsDb;
use openecraft_core::unplaced::Unplaced;
use openecraft_view::{UnplacedKind, ViewParams};
use std::sync::Arc;

/// The shipped view: what the pane shows until another is chosen, and the insert center always.
pub const VIEW: &str = "unplaced";

/// The entries of each device by its tag.
type Devices<T> = Vec<(String, Vec<T>)>;

/// What is not placed, by kind in the order of the view, then by device.
type Rows = Vec<(UnplacedKind, Unplaced)>;

/// The Unplaced pane: the rows of the view.
#[derive(Default)]
pub struct UnplacedPane {
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`UnplacedPane::update`], here or in the insert center: what is hidden
    /// asks for nothing.
    shown: bool,
    /// The generation of the project and the language the view was last asked for, also when it
    /// could not be had.
    asked: Option<(u64, openecraft_i18n::Lang)>,
    /// The rows of the shipped view.
    kept: Rows,
    /// The rows of another view chosen, below the heading of their group.
    chosen: Option<Vec<(String, Rows)>>,
    /// Why the view could not be had, and the analysis of then: switching the plugin of the view on
    /// makes a new one, and the view is asked for again.
    error: Option<(String, u64)>,
    /// The first message of a format of the view chosen that failed.
    failed: Option<String>,
}

/// What a click or a drag of the entry places.
pub fn payload(u: &Unplaced) -> PlacePayload {
    PlacePayload { symbol: u.symbol, tag: u.tag.clone(), label: u.label.clone(), pins: u.pins.clone(), stored: u.id }
}

impl UnplacedPane {
    /// Whether the rows are those of the project, the parts database and the language of the moment.
    pub fn is_current(&self, session: &Session, db: &PartsDb) -> bool {
        let asked = self.asked == Some((session.prj.generation(), openecraft_i18n::lang()));
        asked && self.error.as_ref().map_or_else(|| [VIEW, &self.def.name].iter().all(|v| session.view_parts(v) == Some(db)), |(_, analysis)| *analysis == session.analysis.id)
    }

    /// Asks for the rows, which follow in the next frame ([`UnplacedPane::update`]) when they are not current.
    pub fn show(&mut self, ctx: &egui::Context, session: &Session, db: &PartsDb) {
        self.shown = true;
        if !self.is_current(session, db) {
            ctx.request_repaint();
        }
    }

    /// Brings the rows up to date, if they were shown since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews, db: &PartsDb) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::Unplaced);
        if self.def == def && self.is_current(session, db) {
            return;
        }
        self.def = def;
        self.asked = Some((session.prj.generation(), openecraft_i18n::lang()));
        let params = ViewParams { parts: Some(db), ..Default::default() };
        let item = |r: &openecraft_view::Row| r.unplaced().map(|u| (u.kind, u.item.clone()));
        let analysis = session.analysis.id;
        (self.error, self.failed) = (None, None);
        self.kept = match session.view(plugins, VIEW, &params) {
            Ok((_, rows)) => rows.rows.iter().filter_map(item).collect(),
            Err(e) => {
                self.error = Some((e, analysis));
                Vec::new()
            }
        };
        self.chosen = (self.def.name != VIEW).then(|| match session.view(plugins, &self.def.name, &params) {
            Ok((tree, rows)) => {
                self.failed = rows.error.clone();
                let groups = pane_views::groups(&self.def, &tree, &["unplaced.kind", "unplaced.device"]);
                groups.into_iter().map(|(heading, at)| (heading, at.into_iter().filter_map(|i| item(&rows.rows[i])).collect())).collect()
            }
            Err(e) => {
                self.error = Some((e, analysis));
                Vec::new()
            }
        });
    }

    fn of(rows: &Rows, kind: UnplacedKind) -> impl Iterator<Item = &Unplaced> {
        rows.iter().filter(move |u| u.0 == kind).map(|u| &u.1)
    }

    /// The rows as the insert center lists them: functions kept with their data, functions of the parts, PLC channels, potentials.
    pub fn entries(&self) -> impl Iterator<Item = &Unplaced> {
        [UnplacedKind::Stored, UnplacedKind::Function, UnplacedKind::PlcChannel, UnplacedKind::Potential].into_iter().flat_map(|kind| Self::of(&self.kept, kind))
    }

    /// The groups of the pane: functions kept with their data, PLC channels, functions, potentials, each by device.
    fn groups(rows: &Rows) -> [(&'static str, Devices<&Unplaced>); 4] {
        [(tr("Kept with their data"), UnplacedKind::Stored), (tr("PLC channels"), UnplacedKind::PlcChannel), (tr("Functions of the parts"), UnplacedKind::Function), (tr("Defined potentials"), UnplacedKind::Potential)]
            .map(|(title, kind)| (title, by_tag(Self::of(rows, kind), |u| &u.tag)))
    }

    /// The groups with their entries: each is dragged into the page or placed by a click, unless `sections` (what working
    /// sections keep off the project) place nothing of its device.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, db: &PartsDb, sections: &[Arc<ReadOnly>]) -> PlacesOut {
        let mut out = PlacesOut::default();
        self.show(ui.ctx(), session, db);
        ui.weak(tr("Drag an entry into the page, or click it and then click into the page."));
        egui::ScrollArea::vertical().id_salt("unplaced").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = self.error.as_ref().map(|e| &e.0).or(self.failed.as_ref()) {
                ui.label(e.as_str());
            }
            // The groups of the shipped view, or those below the headings of the one chosen.
            let shipped = std::iter::once(("", &self.kept)).filter(|_| self.chosen.is_none());
            for (n, (heading, rows)) in shipped.chain(self.chosen.iter().flatten().map(|g| (g.0.as_str(), &g.1))).enumerate() {
                pane_views::headed(ui, n, heading, |ui| {
                    for (title, devices) in Self::groups(rows) {
                        let count: usize = devices.iter().map(|d| d.1.len()).sum();
                        openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(tr_fmt!("{} ({})", title, count)).strong()).default_open(true), title, |ui| {
                            for (tag, items) in &devices {
                                let mut entries = |ui: &mut egui::Ui| {
                                    let shut = kept(sections, |l| l.symbols(tag));
                                    if shut.is_none() && items.len() > 1 && !tag.is_empty() && ui.small_button(tr("Place all in sequence")).on_hover_text(tr("Each click into the page places the next one; Esc ends it")).clicked() {
                                        out.place_all = items.iter().map(|u| payload(u)).collect();
                                    }
                                    for u in items {
                                        if let Some(why) = shut {
                                            ui.weak(format!("🔒 {}", u.title)).on_hover_text(why);
                                            continue;
                                        }
                                        let menu = row_menu::begin(ui, ("unplaced row", &u.tag, &u.title, u.id));
                                        let payload = payload(u);
                                        let mut entry = |ui: &mut egui::Ui| {
                                            let r = drag_source(ui, ui.make_persistent_id(("unplaced", &u.tag, &u.title, u.id)), payload.clone(), |ui| ui.link(&u.title).on_hover_text(tr("Click, or drag it into the page")));
                                            if r.offered(tr("Place")).clicked() {
                                                out.place = Some(payload.clone());
                                            }
                                        };
                                        if u.id == 0 {
                                            entry(ui);
                                        } else {
                                            ui.horizontal(|ui| {
                                                entry(ui);
                                                if icons::button(ui, Icon::Delete, tr("Delete function with its data")).clicked() {
                                                    out.delete = Some(u.id);
                                                }
                                            });
                                        }
                                        menu.end(ui);
                                    }
                                };
                                // Potentials are of no device: no level of its own without a name.
                                if tag.is_empty() {
                                    entries(ui);
                                } else {
                                    openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(format!("{tag}  ({})", items.len())).monospace()), (title, tag), entries);
                                }
                            }
                            if devices.is_empty() {
                                ui.weak(tr("(no entries)"));
                            }
                        });
                    }
                });
            }
        });
        out
    }
}

#[cfg(test)]
mod tests;
