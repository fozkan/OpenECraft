//! The Cables pane (roadmap 2.41 PR 5, `docs/roadmap/plans/2-41-views.md`): the cables of the
//! view chosen ([`PaneViews`]), from [`Session::view`], each with its cores and their wires as the
//! connections of the analysis read them ([`openecraft_core::render::cable_wires`]). The view is asked again
//! only when the project changed ([`CablesPane::update`]), so an idle frame evaluates no row.

use super::pane_views::{self, PaneViews};
use super::*;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::properties::Object;
use openecraft_core::{ops, structure};
use openecraft_view::ViewParams;

/// The Cables pane: the cables of the view.
#[derive(Default)]
pub struct CablesPane {
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`CablesPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The generation of the project and the language the view was last asked for, also when it could
    /// not be had: the error holds until the project changes.
    asked: Option<(u64, openecraft_i18n::Lang)>,
    /// The tags of the cables shown, below the heading of their group.
    kept: Option<Vec<(String, Vec<String>)>>,
    /// The wires of each cable, and the project and the analysis they are of.
    wires: openecraft_view::CableWires,
    wires_of: Option<(u64, u64)>,
    error: Option<String>,
}

/// What a click in the pane asks for.
#[derive(Default)]
pub struct CablesOut {
    /// A new cable in the structure of the page shown.
    pub new_cable: bool,
    /// The Cables tool.
    pub show_cables: bool,
    /// A wire or a cable definition: the page and its id.
    pub jump: Option<(usize, u64)>,
    /// The cable whose definition is drawn next.
    pub draw: Option<String>,
    /// The id of the cable to rename.
    pub rename: Option<u64>,
    /// A core moved: the cable, the index of the core and whether up.
    pub moved: Option<(String, usize, bool)>,
}

/// What the pane may offer: whether the commands are there, and the cable the next definition
/// line takes.
pub struct CablesCan<'a> {
    pub add: bool,
    pub rename: bool,
    pub target: &'a str,
}

impl CablesPane {
    /// Whether the cables are those of the project of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked == Some((session.prj.generation(), openecraft_i18n::lang()))
    }

    /// The tags of the cables shown, in their order.
    pub fn tags(&self) -> impl Iterator<Item = &String> {
        self.kept.iter().flatten().flat_map(|g| &g.1)
    }

    /// Brings the cables up to date, if the pane was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::Cable);
        if self.def == def && self.is_current(session) {
            return;
        }
        self.def = def;
        self.asked = Some((session.prj.generation(), openecraft_i18n::lang()));
        match session.view(plugins, &self.def.name, &ViewParams::default()) {
            Ok((tree, rows)) => {
                let tag = |i: usize| if let Object::Cable(t) = &rows.rows[i].object { Some(t.clone()) } else { None };
                self.kept = Some(pane_views::groups(&self.def, &tree, &[]).into_iter().map(|(heading, at)| (heading, at.into_iter().filter_map(tag).collect())).collect());
                self.error = rows.error.clone();
            }
            Err(e) => {
                self.kept = None;
                self.error = Some(e);
            }
        }
    }

    /// The toolbar and the cables, each open with its cores.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, can: &CablesCan) -> CablesOut {
        let mut out = CablesOut::default();
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled_ui(can.add, |ui| icons::text_button(ui, Icon::Plus, tr("New cable"))).inner.on_hover_text(tr("In the structure of the current page")).on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                    out.new_cable = true;
                }
                if ui.button(tr("Cables…")).clicked() {
                    out.show_cables = true;
                }
            });
        });
        self.shown = true;
        if !self.is_current(session) {
            // The cables follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        if let Some(e) = &self.error {
            ui.label(e.as_str());
        }
        let prj = &session.prj;
        // The cable definition lines (cable, page, id), gathered once a cable is open.
        let defs: std::cell::OnceCell<Vec<(&str, usize, u64)>> = std::cell::OnceCell::new();
        // The cables by tag, the first of a tag as `Project::cable` finds it.
        let by_tag: std::collections::HashMap<&str, _> = prj.cables.iter().rev().map(|c| (c.tag.as_str(), c)).collect();
        // The wires of each cable, as the core rows give them.
        let state = Some((prj.generation(), session.analysis.id));
        if self.wires_of != state {
            (self.wires, self.wires_of) = (openecraft_core::render::cable_wires(prj, &session.analysis.connections), state);
        }
        let wires = &self.wires;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (n, (heading, tags)) in self.kept.iter().flatten().enumerate() {
                pane_views::headed(ui, n, heading, |ui| {
                    for c in tags.iter().filter_map(|t| by_tag.get(t.as_str()).copied()) {
                        let used: Vec<(String, usize, u64)> = wires.get(&c.tag).into_iter().flatten().map(|(pi, id, core)| (core.clone(), *pi, *id)).collect();
                        let total = c.core_list().len();
                        let head = format!("{}   {}/{}  {}", c.tag, used.len(), total, c.cable_type);
                        let target = can.target == c.tag;
                        let header = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(head).monospace().strong()), ("cable", &c.tag), |ui| {
                            if ui.selectable_label(target, tr("Draw cable definition")).on_hover_text(tr("Draw a line across the wires that are cores of this cable")).clicked() {
                                out.draw = Some(c.tag.clone());
                            }
                            let pages = &prj.pages;
                            let mut link = |ui: &mut egui::Ui, (core, pi, wid): &(String, usize, u64)| {
                                if ui.link(tr_fmt!("{}  ›  page {}", core, structure::page_full_name(&pages[*pi]))).clicked() {
                                    out.jump = Some((*pi, *wid));
                                }
                            };
                            // The cores in their order, which the next wires take; each with its wires.
                            let list = c.core_list();
                            let rows = core_wires(&list, &used);
                            for (i, core) in list.iter().enumerate() {
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled_ui(ops::core_step(&list, i, true).is_some(), |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                                        out.moved = Some((c.tag.clone(), i, true));
                                    }
                                    if ui.add_enabled_ui(ops::core_step(&list, i, false).is_some(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                                        out.moved = Some((c.tag.clone(), i, false));
                                    }
                                    if !used.iter().any(|u| &u.0 == core) {
                                        ui.weak(tr_fmt!("{}  (free)", core));
                                    } else if rows[i].is_empty() {
                                        // A designation the cable has again: its wires are listed at the first one.
                                        ui.weak(core.as_str());
                                    }
                                    rows[i].iter().for_each(|w| link(ui, w));
                                });
                            }
                            // Wires with a core the cable does not have come after them.
                            let mut other: Vec<_> = used.iter().filter(|u| !list.contains(&u.0)).collect();
                            other.sort_by(|a, b| natural_cmp(&a.0, &b.0));
                            other.into_iter().for_each(|w| link(ui, w));
                            let defs = defs.get_or_init(|| pages.iter().enumerate().flat_map(|(pi, pg)| pg.cable_defs.iter().map(move |d| (d.cable.as_str(), pi, d.id))).collect());
                            for (_, pi, id) in defs.iter().filter(|d| d.0 == c.tag) {
                                let page = structure::page_full_name(&pages[*pi]);
                                if ui.link(tr_fmt!("Cable definition on page {}", page)).clicked() {
                                    out.jump = Some((*pi, *id));
                                }
                            }
                        });
                        header.header_response.context_menu(|ui| {
                            if ui.add_enabled(can.rename, egui::Button::new(tr("Rename cable…"))).clicked() {
                                out.rename = Some(c.id);
                                ui.close();
                            }
                            if ui.button(tr("Draw cable definition")).clicked() {
                                out.draw = Some(c.tag.clone());
                            }
                        });
                    }
                });
            }
            if prj.cables.is_empty() {
                ui.weak(tr("No cables yet. Draw a cable definition across wires or add a cable."));
            }
        });
        out
    }
}

/// The wires (core, page, wire id) the pane lists at each core of `list`: a designation the cable
/// has more than once lists its wires at its first core only.
pub fn core_wires<'a>(list: &[String], used: &'a [(String, usize, u64)]) -> Vec<Vec<&'a (String, usize, u64)>> {
    list.iter()
        .enumerate()
        .map(|(i, core)| if list[..i].contains(core) { Vec::new() } else { used.iter().filter(|u| u.0 == *core).collect() })
        .collect()
}

#[cfg(test)]
mod tests;
