//! Similar cabinets of the project as templates, among the properties of an enclosure (roadmap F16.4).

use super::{PanelUi, View};
use openecraft_core::model::Project;
use openecraft_core::panel::similar::{self, Open, Similar};
use openecraft_core::panel::Enclosure;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// A cabinet as it was compared: by its ID and its name, as an older file may have cabinets without an ID.
#[derive(Clone, Debug, Default, PartialEq)]
struct Cabinet {
    id: u64,
    name: String,
}

impl Cabinet {
    fn of(e: &Enclosure) -> Cabinet {
        Cabinet { id: e.id, name: e.name.clone() }
    }

    fn is(&self, e: &Enclosure) -> bool {
        self.id == e.id && self.name == e.name
    }
}

/// What was found last for the cabinet `of`, and what its last take-over left to do.
#[derive(Debug, Default)]
pub(super) struct Templates {
    of: Cabinet,
    /// None before the first search.
    found: Option<Vec<(Cabinet, Similar)>>,
    open: Vec<Open>,
}

impl PanelUi {
    pub(super) fn similar_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize) {
        let e = &prj.layout.enclosures[ei];
        if !similar::is_cabinet(e) {
            return;
        }
        if !self.templates.of.is(e) {
            self.templates = Templates { of: Cabinet::of(e), ..Default::default() };
        }
        let templates = &mut self.templates;
        let place = |c: &Cabinet| prj.layout.enclosures.iter().position(|e| c.is(e));
        let (mut find, mut take, mut select) = (false, None, None);
        egui::CollapsingHeader::new(tr("Similar enclosures")).id_salt("similar").show(ui, |ui| {
            let hint = tr("Compares the size of the cabinets and the number, size, place and parts of their items");
            find = ui.button(tr("Find similar enclosures")).on_hover_text(hint).clicked();
            // A cabinet renamed or deleted since, or another project: the list is out of date.
            if templates.found.iter().flatten().any(|(c, _)| place(c).is_none()) {
                templates.found = None;
            }
            if templates.found.as_ref().is_some_and(|found| found.is_empty()) {
                ui.label(tr("No other cabinet in the project"));
            }
            for (c, s) in templates.found.iter().flatten() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr_fmt!("{}: {} %, {} of {} items alike", c.name, s.percent, s.pairs, s.items));
                    let hint = tr("Adds the mounting planes, the area of the mounting plate and the settings of items that this enclosure lacks; no item is added, and what it states itself stays");
                    if ui.button(tr("Take over")).on_hover_text(hint).clicked() {
                        take = place(c);
                    }
                });
            }
            if !templates.open.is_empty() {
                ui.label(tr("To be set by hand:"));
            }
            for o in &templates.open {
                if o.items.is_empty() {
                    ui.label(&o.reason);
                } else if o.items.iter().any(|id| e.item(*id).is_some()) && ui.link(&o.reason).on_hover_text(tr("Selects the items")).clicked() {
                    select = Some(o.items.clone());
                }
            }
        });
        if find {
            match similar::rank(prj, ei) {
                Ok(found) => {
                    templates.found = Some(found.into_iter().map(|s| (Cabinet::of(&prj.layout.enclosures[s.enclosure]), s)).collect());
                    templates.open.clear();
                }
                Err(e) => self.status = e,
            }
        }
        if let Some(from) = take {
            self.take_over(prj, ei, from);
        }
        if let Some(ids) = select {
            self.select_items(&prj.layout.enclosures[ei], &ids);
        }
    }

    fn take_over(&mut self, prj: &mut Project, ei: usize, from: usize) {
        match similar::take_over(prj, ei, from) {
            Ok(done) => {
                self.status = if done.is_empty() {
                    tr("Nothing was taken over").into()
                } else {
                    tr_fmt!("Taken over: {} mounting plates and planes, {} items changed", done.planes.len() + usize::from(done.plate), done.items.len())
                };
                self.templates.open = done.open;
            }
            Err(e) => self.status = e,
        }
    }

    /// Selects those of `ids` that are still there; the front view goes to the face of the first where none is shown.
    fn select_items(&mut self, e: &Enclosure, ids: &[u64]) {
        self.deselect();
        let there = || ids.iter().filter_map(move |id| e.item(*id));
        if self.view == View::Front && there().all(|i| i.face != self.face) {
            if let Some(first) = there().next() {
                self.front_face(first.face, false);
            }
        }
        self.selection = there().map(|i| i.id).collect::<BTreeSet<u64>>();
    }
}

#[cfg(test)]
mod tests;
