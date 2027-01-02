//! The Strips / plugs pane (roadmap 2.41 PR 6, `docs/roadmap/plans/2-41-views.md`): the terminal
//! strips and the plugs, as a tree or as a list of the sides of their pins, from the views chosen ([`PaneViews`]) of [`Session::view`].
//! The views are asked again only when the project or its analysis changed
//! ([`StripsPane::update`]), so an idle frame evaluates no row.

use super::navigator::free_entry;
use openecraft_ui::row_menu::{self, Offered};
use super::plc_pane::{by_tag, kept_device, PlacesOut};
use super::pane_views::{self, PaneViews};
use super::plug_sides_ui::SidesList;
use super::remote_ui::kept as why_kept;
use super::*;
use crate::editor::PlacePayload;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::forms::{ReportColumn, ReportRoot, ViewDef};
use openecraft_core::strips;
use openecraft_view::{PlugContact, StripTerminal, ViewParams};
use std::sync::Arc;

/// The groups of a view by heading, each with its strips or plugs by tag and what these list.
type Groups<T> = Vec<(String, Vec<(String, Vec<T>)>)>;

/// The strips and the plugs.
#[derive(Default)]
struct Kept {
    strips: Groups<StripTerminal>,
    plugs: Groups<PlugContact>,
}

/// The Strips / plugs pane: the terminals and pins of the views.
#[derive(Default)]
pub struct StripsPane {
    /// The views of the strips and the plugs last asked for.
    defs: [ViewDef; 2],
    /// Drawn since the last [`StripsPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The generation of the project and the analysis the views were last asked for, also when
    /// they could not be had: the error holds until something changes.
    asked: Option<(u64, u64)>,
    kept: Kept,
    error: Option<String>,
    /// The plugs are listed with a line for each side of a pin, not as a tree.
    pub as_list: bool,
    pub sides: SidesList,
}

/// What a click in the pane asks for.
#[derive(Default)]
pub struct StripsOut {
    pub places: PlacesOut,
    /// The dialog of a new terminal strip.
    pub new_strip: bool,
    /// The strip that gets a spare terminal.
    pub spare: Option<String>,
    /// The view of the list of plugs with other columns.
    pub columns: Option<(ViewDef, Vec<ReportColumn>)>,
    /// The strip the dialog Generate terminals opens for.
    pub generate: Option<String>,
}

impl StripsPane {
    /// Whether the strips and plugs are those of the project and the analysis of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked == Some((session.prj.generation(), session.analysis.id))
    }

    /// Brings the strips and plugs up to date, if the pane was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        self.sides.update(session, plugins, views);
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let defs = [ReportRoot::StripTerminal, ReportRoot::PlugContact].map(|root| views.shown(plugins, &session.prj, root));
        if self.defs == defs && self.is_current(session) {
            return;
        }
        self.defs = defs;
        self.asked = Some((session.prj.generation(), session.analysis.id));
        (self.kept, self.error) = match kept(session, plugins, &self.defs) {
            Ok(kept) => kept,
            Err(e) => (Kept::default(), Some(e)),
        };
    }

    /// The strips (terminals in rail order, spares) and the plugs (pins, unused pins of the plug
    /// parts): a click on a placed one leads to it, the others are dragged into the page or placed
    /// by a click. `can_add`: strips and spare terminals can be added. `sections`: what working sections keep off the
    /// project, with the reason.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, can_add: bool, sections: &[Arc<ReadOnly>]) -> StripsOut {
        let mut out = StripsOut::default();
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Terminal strips")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    out.new_strip = ui.add_enabled_ui(can_add, |ui| icons::button(ui, Icon::Plus, tr("New terminal strip…"))).inner.clicked();
                });
            });
        });
        self.shown = true;
        if !self.is_current(session) {
            // The strips and plugs follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        let places = &mut out.places;
        egui::ScrollArea::vertical().id_salt("strips_nav").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.label(e.as_str());
            } else if self.kept.strips.is_empty() {
                ui.weak(tr("(no entries)"));
            }
            for (n, (heading, strips)) in self.kept.strips.iter().enumerate() {
                pane_views::headed(ui, n, heading, |ui| {
                    for (tag, terminals) in strips {
                        let header = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(format!("{tag}  ({})", terminals.len())).monospace()), ("strip_nav", tag), |ui| {
                            kept_device(ui, sections, tag);
                            let shut = why_kept(sections, |l| l.symbols(tag));
                            for t in terminals {
                                let menu = row_menu::begin(ui, ("terminal", tag, &t.label, t.place));
                                if t.spare {
                                    let (stored, symbol) = t.stored.unwrap_or((0, "term"));
                                    let payload = PlacePayload { symbol, tag: tag.clone(), label: t.label.clone(), pins: Vec::new(), stored };
                                    if free_entry(ui, ("strip_free", tag, &t.label), payload.clone(), t.title(), shut) {
                                        places.place = Some(payload);
                                    }
                                    if stored != 0 && shut.is_none() && icons::button(ui, Icon::Delete, tr("Delete terminal")).clicked() {
                                        places.delete = Some(stored);
                                    }
                                } else if t.place.is_none() {
                                    ui.weak(t.title());
                                } else if ui.selectable_label(false, t.title()).offered(tr("Show")).clicked() {
                                    places.jump = t.place;
                                }
                                menu.end(ui);
                            }
                        });
                        header.header_response.context_menu(|ui| {
                            let shut = why_kept(sections, |l| l.spares(&session.prj, tag));
                            if ui.add_enabled(can_add && shut.is_none(), egui::Button::new(tr("Add a spare terminal"))).on_disabled_hover_text(shut.unwrap_or_default()).clicked() {
                                out.spare = Some(tag.clone());
                                ui.close();
                            }
                            if ui.add_enabled(can_add, egui::Button::new(tr("Generate terminals…"))).clicked() {
                                out.generate = Some(tag.clone());
                                ui.close();
                            }
                        });
                    }
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Plugs")).strong());
                ui.checkbox(&mut self.as_list, tr("Show as list"));
            });
            if self.as_list {
                let listed = self.sides.ui(ui, session, sections);
                out.columns = listed.columns;
                places.jump = places.jump.or(listed.places.jump);
                places.place = places.place.take().or(listed.places.place);
                return;
            }
            if self.kept.plugs.is_empty() {
                ui.weak(tr("(no entries)"));
            }
            for (n, (heading, plugs)) in self.kept.plugs.iter().enumerate() {
                pane_views::headed(ui, self.kept.strips.len() + n, heading, |ui| {
                    for (plug, pins) in plugs {
                        openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(format!("{plug}  ({})", pins.len())).monospace()), ("plug_nav", plug), |ui| {
                            kept_device(ui, sections, plug);
                            let shut = why_kept(sections, |l| l.symbols(plug));
                            for p in pins {
                                let menu = row_menu::begin(ui, ("pin", plug, &p.label, p.place));
                                if p.place.is_none() {
                                    let payload = PlacePayload { symbol: p.symbol, tag: plug.clone(), label: p.label.clone(), pins: Vec::new(), stored: 0 };
                                    if free_entry(ui, ("plug_free", plug, &p.label), payload.clone(), p.title(), shut) {
                                        places.place = Some(payload);
                                    }
                                } else if ui.selectable_label(false, p.title()).offered(tr("Show")).clicked() {
                                    places.jump = p.place;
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

/// The strips and plugs of the views. A strip without a terminal has no row in the view, but
/// takes spare terminals, and a plug is defined before it has a pin: they are listed empty
/// ([`with_empty`]). With them the first message of a format that failed.
fn kept(session: &mut Session, plugins: &Plugins, [of_strips, of_plugs]: &[ViewDef; 2]) -> Result<(Kept, Option<String>), String> {
    let (tree, rows) = session.view(plugins, &of_strips.name, &ViewParams::default())?;
    let groups = pane_views::groups(of_strips, &tree, &["strip.tag"]);
    let mut strips: Groups<_> = groups.into_iter().map(|(heading, at)| (heading, by_tag(at.into_iter().filter_map(|i| rows.rows[i].strip_terminal().cloned()), |t: &StripTerminal| &t.strip))).collect();
    let failed = rows.error.clone();
    let (tree, rows) = session.view(plugins, &of_plugs.name, &ViewParams::default())?;
    let groups = pane_views::groups(of_plugs, &tree, &["plug.tag"]);
    let mut plugs: Groups<_> = groups.into_iter().map(|(heading, at)| (heading, by_tag(at.into_iter().filter_map(|i| rows.rows[i].plug_contact().cloned()), |p: &PlugContact| &p.plug))).collect();
    let failed = failed.or_else(|| rows.error.clone());
    if of_strips.filter.trim().is_empty() {
        with_empty(&mut strips, strips::strip_tags(&session.prj));
    }
    if of_plugs.filter.trim().is_empty() {
        with_empty(&mut plugs, openecraft_core::plugs::plug_tags(&session.prj));
    }
    Ok((Kept { strips, plugs }, failed))
}

/// Lists those of `tags` the groups lack without entries, at their places among the tags of the
/// shipped order, else after the groups; not for a view with a filter, which cannot tell whether it
/// keeps them.
fn with_empty<T>(groups: &mut Groups<T>, tags: Vec<String>) {
    let listed: std::collections::HashSet<String> = groups.iter().flat_map(|g| &g.1).map(|s| s.0.clone()).collect();
    if groups.last().is_none_or(|g| !g.0.is_empty()) {
        groups.push((String::new(), Vec::new()));
    }
    let last = &mut groups.last_mut().expect("pushed above").1;
    for (i, tag) in tags.into_iter().enumerate().filter(|(_, tag)| !listed.contains(tag)) {
        last.insert(i.min(last.len()), (tag, Vec::new()));
    }
    groups.retain(|g| !g.1.is_empty());
}

#[cfg(test)]
mod tests;
