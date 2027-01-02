//! The dialog that adapts pages while they are pasted (roadmap F02.4): structure, names,
//! descriptions and device tags of the copies beside those of the source.

use super::*;
use openecraft_core::structure::{Aspect, Dt, PAGE_ASPECTS};
use openecraft_core::transfer::{self, Adapt, Folders, PageAdapt, Preview};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What the dialog changes of one page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub structure: Dt,
    pub codes: BTreeMap<String, String>,
    /// Empty: the name the copy gets by itself.
    pub name: String,
    pub description: String,
}

/// Where the copies go: to position `at` of the project `prj`, which is in the state `generation`.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub prj: &'a Project,
    pub generation: u64,
    pub at: usize,
}

/// What the preview was made of, and why the copy would fail.
struct Made {
    generation: u64,
    at: usize,
    adapt: Adapt,
    error: Option<String>,
}

/// The open dialog: the pages to paste as they were copied and the changes so far.
pub struct AdaptPages {
    pub source: Project,
    pub chosen: Vec<usize>,
    /// The folder of the source, for the links of reference drawings.
    folder: Option<PathBuf>,
    /// The pages are of another project, also when both have the same folder or none.
    foreign: bool,
    pub rows: Vec<Row>,
    /// Tags given by hand: source tag and tag of the copy.
    pub tags: BTreeMap<String, String>,
    pub overwrite: bool,
    pub automatic_names: bool,
    /// Aspects shown: those of the target and those a page of the source has.
    aspects: Vec<Aspect>,
    made: Option<Made>,
    /// The last preview that could be made: it stays while a text is typed that cannot be used yet.
    preview: Preview,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Insert,
    Cancel,
}

impl AdaptPages {
    /// The dialog starts without the structure aspects `target` does not use.
    pub fn new(source: Project, chosen: Vec<usize>, folder: Option<PathBuf>, target: &Project) -> AdaptPages {
        let fitting = Adapt::fitting(&source, &chosen, target);
        let aspects = target.structures.page_aspects();
        let mut state = AdaptPages { source, chosen, folder, foreign: false, rows: Vec::new(), tags: BTreeMap::new(), overwrite: false, automatic_names: false, aspects, made: None, preview: Preview::default() };
        state.reset();
        for (row, fit) in state.rows.iter_mut().zip(fitting.pages) {
            row.structure = fit.structure.unwrap_or_else(|| row.structure.clone());
        }
        state
    }

    /// The same dialog for pages known to be of another project, whatever its folder.
    pub fn of_another_project(self) -> AdaptPages {
        AdaptPages { foreign: true, ..self }
    }

    /// Everything as in the source again, also the aspects the target does not use.
    pub fn reset(&mut self) {
        let row = |&i: &usize| {
            let page = &self.source.pages[i];
            Row { structure: Dt::of_page(page), codes: page.designation.clone(), name: String::new(), description: page.description.clone() }
        };
        self.rows = self.chosen.iter().map(row).collect();
        self.aspects = Aspect::ALL.into_iter().filter(|a| self.aspects.contains(a) || self.rows.iter().any(|r| !r.structure.get(*a).is_empty())).collect();
        self.tags.clear();
        (self.overwrite, self.automatic_names) = (false, false);
    }

    /// The changes against the source.
    pub fn adapt(&self) -> Adapt {
        let page = |(row, &i): (&Row, &usize)| {
            let page = &self.source.pages[i];
            let name = row.name.trim();
            PageAdapt {
                structure: (row.structure != Dt::of_page(page)).then(|| row.structure.clone()),
                designation: (row.codes != page.designation).then(|| row.codes.clone()),
                name: (!name.is_empty()).then(|| name.to_string()),
                description: (row.description != page.description).then(|| row.description.clone()),
            }
        };
        let tags = self.tags.iter().filter(|(_, new)| !new.trim().is_empty()).map(|(old, new)| (old.clone(), new.trim().to_string())).collect();
        Adapt { pages: self.rows.iter().zip(&self.chosen).map(page).collect(), tags, overwrite: self.overwrite, automatic_names: self.automatic_names }
    }

    /// The folders as [`transfer::copy_pages_adapted`] takes them; none within one project.
    pub fn folders<'a>(&'a self, here: Option<&'a Path>) -> Option<Folders<'a>> {
        (self.foreign || self.folder.as_deref() != here).then_some(Folders { from: self.folder.as_deref(), to: here })
    }

    /// Makes the preview of the changes, once for each state of them and of the project; `here` finds the folder of the
    /// project, which reads the disk.
    pub fn plan(&mut self, target: Target, here: impl FnOnce() -> Option<PathBuf>) {
        if self.is_current(target) {
            return;
        }
        let (adapt, here) = (self.adapt(), here());
        let error = match transfer::preview(&self.source, &self.chosen, target.prj, target.at, self.folders(here.as_deref()), &adapt) {
            Ok(preview) => {
                self.preview = preview;
                None
            }
            Err(e) => Some(e),
        };
        self.made = Some(Made { generation: target.generation, at: target.at, adapt, error });
    }

    /// Whether the preview is that of the changes in the project as it is now.
    pub fn is_current(&self, target: Target) -> bool {
        self.made.as_ref().is_some_and(|m| (m.generation, m.at) == (target.generation, target.at) && m.adapt == self.adapt())
    }

    /// Why the copy would fail, as last planned.
    pub fn error(&self) -> Option<&str> {
        self.made.as_ref()?.error.as_deref()
    }

    pub fn preview(&self) -> &Preview {
        &self.preview
    }

    /// The contents of the dialog.
    pub fn ui(&mut self, ui: &mut egui::Ui, target: Target, here: impl FnOnce() -> Option<PathBuf>) -> Option<Action> {
        self.plan(target, here);
        ui.label(RichText::new(tr("The devices of a page move along with its structure. An empty name takes the free name shown.")).weak());
        ui.add_space(4.0);
        egui::ScrollArea::both().id_salt("adapt_pages").max_height(260.0).show(ui, |ui| {
            egui::Grid::new("adapt_pages").striped(true).show(ui, |ui| self.pages_ui(ui));
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.automatic_names, tr("Automatic page names")).on_hover_text(tr("The copies get the next number after the highest one of their structure or section"));
            ui.checkbox(&mut self.overwrite, tr("Replace pages of the same name")).on_hover_text(tr("A copy replaces the page of the same name in its place; the devices drawn on that page keep their tags"));
        });
        self.tags_ui(ui);
        if let Some(e) = self.error() {
            ui.colored_label(crate::style::error(), e);
        }
        ui.separator();
        let mut action = None;
        ui.horizontal(|ui| {
            let n = self.rows.len();
            let title = if n == 1 { tr("Insert 1 page").to_string() } else { tr_fmt!("Insert {} pages", n) };
            if ui.add_enabled(self.error().is_none(), egui::Button::new(title)).clicked() {
                action = Some(Action::Insert);
            }
            if ui.button(tr("Structure of the source")).on_hover_text(tr("Structures, names, descriptions and tags as in the source again")).clicked() {
                self.reset();
            }
            if ui.button(tr("Cancel")).clicked() {
                action = Some(Action::Cancel);
            }
        });
        action
    }

    /// The rows of the pages, with one for all of them at the top.
    fn pages_ui(&mut self, ui: &mut egui::Ui) {
        ui.strong(tr("Source"));
        for a in &self.aspects {
            ui.strong(a.prefix()).on_hover_text(a.title());
        }
        for k in PAGE_ASPECTS {
            ui.strong(k.prefix).on_hover_text(k.title());
        }
        ui.strong(tr("Page name"));
        ui.strong(tr("Description"));
        ui.strong(tr("Inserted as"));
        ui.end_row();
        if self.rows.len() > 1 {
            ui.label(tr("All pages"));
            for &a in &self.aspects {
                if let Some(text) = common_cell(ui, 90.0, self.rows.iter().map(|r| r.structure.get(a))) {
                    self.rows.iter_mut().for_each(|r| *r.structure.get_mut(a) = text.clone());
                }
            }
            for k in PAGE_ASPECTS {
                if let Some(text) = common_cell(ui, 60.0, self.rows.iter().map(|r| code(r, k.key))) {
                    self.rows.iter_mut().for_each(|r| set_code(r, k.key, &text));
                }
            }
            ui.end_row();
        }
        for (n, row) in self.rows.iter_mut().enumerate() {
            ui.monospace(self.source.page_full_name(&self.source.pages[self.chosen[n]]));
            for a in &self.aspects {
                cell(ui, row.structure.get_mut(*a), 90.0, "");
            }
            for k in PAGE_ASPECTS {
                let mut text = code(row, k.key).to_string();
                if cell(ui, &mut text, 60.0, "") {
                    set_code(row, k.key, &text);
                }
            }
            let made = self.preview.pages.get(n);
            cell(ui, &mut row.name, 60.0, made.map_or("", |p| p.name.as_str()));
            cell(ui, &mut row.description, 180.0, "");
            if let Some(p) = made {
                ui.horizontal(|ui| {
                    ui.monospace(&p.to);
                    if p.replaces.is_some() {
                        ui.colored_label(crate::style::warning(), tr("Replaces the page"));
                    }
                });
            }
            ui.end_row();
        }
    }

    fn tags_ui(&mut self, ui: &mut egui::Ui) {
        if self.preview.tags.is_empty() {
            return;
        }
        let changed = self.preview.tags.iter().filter(|(a, b)| a != b).count();
        egui::CollapsingHeader::new(tr_fmt!("Device tags ({} of {} change)", changed, self.preview.tags.len())).id_salt("adapt_tags").show(ui, |ui| {
            let height = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical().id_salt("adapt_tags").max_height(200.0).show_rows(ui, height, self.preview.tags.len(), |ui, shown| {
                for (old, new) in &self.preview.tags[shown] {
                    ui.horizontal(|ui| {
                        let mut text = self.tags.get(old).cloned().unwrap_or_default();
                        if cell(ui, &mut text, 220.0, new) {
                            if text.is_empty() {
                                self.tags.remove(old);
                            } else {
                                self.tags.insert(old.clone(), text);
                            }
                        }
                        ui.monospace(old);
                    });
                }
            });
        });
    }
}

/// A text of the table; true when it was changed.
fn cell(ui: &mut egui::Ui, text: &mut String, width: f32, hint: &str) -> bool {
    ui.add(egui::TextEdit::singleline(text).desired_width(width).hint_text(hint.to_string())).changed()
}

/// The text all pages share, empty when they differ; the new text of all of them once it is changed.
fn common_cell<'a>(ui: &mut egui::Ui, width: f32, mut texts: impl Iterator<Item = &'a str>) -> Option<String> {
    let first = texts.next().unwrap_or_default();
    let same = texts.all(|t| t == first);
    let mut text = if same { first.to_string() } else { String::new() };
    cell(ui, &mut text, width, if same { "" } else { tr("different") }).then_some(text)
}

fn code<'a>(row: &'a Row, key: &str) -> &'a str {
    row.codes.get(key).map_or("", String::as_str)
}

fn set_code(row: &mut Row, key: &str, code: &str) {
    match code.is_empty() {
        true => row.codes.remove(key),
        false => row.codes.insert(key.into(), code.into()),
    };
}

#[cfg(test)]
mod tests;
