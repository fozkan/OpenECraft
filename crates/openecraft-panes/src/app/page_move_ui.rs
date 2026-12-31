//! Moving pages of the Pages pane to another structure: the menu of the functions and locations, and the window that
//! shows what the move does before it is made by the command `move_pages`.

use super::*;
use openecraft_core::ops::PageMove;
use openecraft_core::structure::{self, Aspect};

/// The new identifier per aspect.
pub type Target = Vec<(Aspect, String)>;

/// The identifiers of an aspect with their descriptions: the defined ones in their order, then those only pages have.
fn identifiers(prj: &Project, aspect: Aspect) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = prj.structures.entries().filter(|e| e.aspect == aspect).map(|e| (e.identifier.clone(), e.description.clone())).collect();
    let mut seen: std::collections::BTreeSet<String> = out.iter().map(|(id, _)| id.clone()).collect();
    for pg in &prj.pages {
        let id = structure::Dt::of_page(pg).get(aspect).to_string();
        if !id.is_empty() && seen.insert(id.clone()) {
            out.push((id, String::new()));
        }
    }
    out
}

/// The entries of *Move to structure*; gives where the pages are to go, nothing yet for *New…*.
pub fn structure_menu(ui: &mut egui::Ui, prj: &Project) -> Option<Target> {
    let mut chosen = None;
    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
        for aspect in [Aspect::Function, Aspect::Location] {
            for (id, description) in identifiers(prj, aspect) {
                if ui.button(format!("{}  {description}", aspect.format(&id)).trim_end()).clicked() {
                    chosen = Some(vec![(aspect, id)]);
                }
            }
            ui.separator();
        }
    });
    if ui.button(tr("New…")).clicked() {
        chosen = Some(Vec::new());
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// The window of a move that is not made yet.
pub struct PageMoveUi {
    /// The ids of the pages.
    pages: Vec<u64>,
    /// The identifier per aspect and whether the pages get it.
    to: Vec<(Aspect, bool, String)>,
    devices: bool,
    renumber: bool,
}

impl PageMoveUi {
    pub fn new(pages: Vec<u64>, target: &Target) -> PageMoveUi {
        let given = |a: Aspect| target.iter().find(|(t, _)| *t == a).map(|(_, id)| id.clone());
        let shown = Aspect::ALL.into_iter().filter(|a| matches!(a, Aspect::Function | Aspect::Location) || given(*a).is_some());
        PageMoveUi { pages, to: shown.map(|a| (a, given(a).is_some(), given(a).unwrap_or_default())).collect(), devices: true, renumber: true }
    }

    /// The move as entered; an identifier that cannot be one gives the reason.
    fn asked(&self, prj: &Project) -> Result<PageMove, String> {
        let pages = prj.pages.iter().enumerate().filter(|(_, pg)| self.pages.contains(&pg.id)).map(|(i, _)| i).collect();
        let to = self.to.iter().filter(|t| t.1).map(|(a, _, id)| Ok((*a, structure::check_identifier_in(&prj.structures.notation, *a, id)?)));
        Ok(PageMove { pages, to: to.collect::<Result<_, String>>()?, devices: self.devices, renumber: self.renumber })
    }

    /// The arguments of the command `move_pages`.
    pub fn args(&self) -> serde_json::Value {
        let mut args = serde_json::json!({ "ids": self.pages, "devices": self.devices, "renumber": self.renumber });
        for (aspect, _, id) in self.to.iter().filter(|t| t.1) {
            args[aspect.key()] = id.trim().into();
        }
        args
    }

    /// The contents of the window; true when the move is to be made.
    pub fn ui(&mut self, ui: &mut egui::Ui, prj: &Project) -> bool {
        ui.set_max_width(420.0);
        let names = |pages: &[usize]| pages.iter().map(|&i| structure::page_full_name(&prj.pages[i])).collect::<Vec<_>>().join(", ");
        let pages: Vec<usize> = prj.pages.iter().enumerate().filter(|(_, pg)| self.pages.contains(&pg.id)).map(|(i, _)| i).collect();
        egui::ScrollArea::vertical().id_salt("moved_pages").max_height(80.0).show(ui, |ui| ui.add(egui::Label::new(names(&pages)).wrap()));
        egui::Grid::new("page_move_to").num_columns(2).show(ui, |ui| {
            for (aspect, on, id) in &mut self.to {
                ui.checkbox(on, format!("{}  {}", aspect.title(), aspect.prefix()));
                ui.horizontal(|ui| {
                    if ui.add(egui::TextEdit::singleline(id).hint_text(tr("(none)")).desired_width(140.0)).changed() {
                        *on = true;
                    }
                    let r = icons::button(ui, Icon::ChevronDown, tr("Identifiers of the structure management"));
                    egui::Popup::menu(&r).show(|ui| {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            for (known, description) in identifiers(prj, *aspect) {
                                if ui.button(format!("{}  {description}", aspect.format(&known)).trim_end()).clicked() {
                                    (*on, *id) = (true, known);
                                    ui.close();
                                }
                            }
                        });
                    });
                });
                ui.end_row();
            }
        });
        ui.checkbox(&mut self.devices, tr("Move the devices on these pages into the new structure"))
            .on_hover_text(tr("Renames the devices (all their functions, also on other pages)"));
        let asked = self.asked(prj);
        let ready = match &asked {
            Err(e) => {
                ui.colored_label(crate::style::error(), e);
                false
            }
            Ok(m) => {
                let clashes = m.clashes(prj);
                if !clashes.is_empty() {
                    egui::ScrollArea::vertical().id_salt("used_numbers").max_height(80.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(tr_fmt!("Page numbers already used there: {}", names(&clashes))).color(crate::style::warning())).wrap());
                    });
                    ui.checkbox(&mut self.renumber, tr("Give these pages the next free numbers"));
                }
                (clashes.is_empty() || self.renumber) && !m.moving(prj).is_empty()
            }
        };
        ui.add_enabled(ready, egui::Button::new(tr("Move"))).clicked()
    }
}

#[cfg(test)]
mod tests;
