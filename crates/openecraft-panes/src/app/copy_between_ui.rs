//! The window that copies pages between two projects (roadmap F02.4): the pages of the source on one side, those of the
//! target on the other. The pages chosen go on to the dialog that adapts them ([`super::adapt_ui`]), which copies them.

use super::page_filter_ui::{filter_choice, PageFilter};
use super::*;
use openecraft_core::transfer;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Where the pages come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The open project of this number.
    Open(u32),
    /// The project file read for the window.
    File,
}

/// A project file read beside the open projects.
pub struct FileSource {
    pub name: String,
    /// The folder of the file, for the links of reference drawings.
    pub folder: Option<PathBuf>,
    pub prj: Project,
}

/// An open project as the window shows it: its number, name, pages and the page shown in its window.
pub struct OpenProject<'a> {
    pub id: u32,
    pub name: String,
    pub prj: &'a Project,
    pub generation: u64,
    pub page: usize,
}

/// The open window.
pub struct CopyBetween {
    source: Option<Source>,
    target: u32,
    file: Option<FileSource>,
    filter: PageFilter,
    text: String,
    /// Ids of the pages ticked; one the filter hides is not copied.
    pub ticked: BTreeSet<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Choose a project file as the source.
    File,
    Copy,
    Close,
}

impl CopyBetween {
    pub fn new(source: Option<u32>, target: u32) -> CopyBetween {
        CopyBetween { source: source.map(Source::Open), target, file: None, filter: PageFilter::new(String::new()), text: String::new(), ticked: BTreeSet::new() }
    }

    pub fn source(&self) -> Option<Source> {
        self.source
    }

    pub fn target(&self) -> u32 {
        self.target
    }

    pub fn file(&self) -> Option<&FileSource> {
        self.file.as_ref()
    }

    /// Takes the pages of the project file `file`.
    pub fn set_file(&mut self, file: FileSource) {
        self.file = Some(file);
        self.set_source(Some(Source::File));
    }

    /// Whether the open project `project` is one of the two.
    pub fn uses(&self, project: u32) -> bool {
        self.target == project || self.source == Some(Source::Open(project))
    }

    /// Another source: nothing is filtered or ticked yet.
    fn set_source(&mut self, source: Option<Source>) {
        self.source = source;
        self.filter = PageFilter::new(String::new());
        self.text.clear();
        self.ticked.clear();
    }

    /// The pages of the source `prj` to copy: those ticked and listed.
    pub fn chosen(&self, prj: &Project) -> Vec<usize> {
        listed(prj, &self.filter, &self.text).into_iter().filter(|&i| transfer::copies(prj.pages[i].kind) && self.ticked.contains(&prj.pages[i].id)).collect()
    }

    /// The contents of the window; `open` are the open projects.
    pub fn ui(&mut self, ui: &mut egui::Ui, open: &[OpenProject]) -> Option<Action> {
        let Some(target) = open.iter().find(|o| o.id == self.target) else { return Some(Action::Close) };
        if matches!(self.source, Some(Source::Open(n)) if open.iter().all(|o| o.id != n)) {
            self.set_source(None);
        }
        let (mut action, mut chosen) = (None, 0);
        ui.columns(2, |sides| {
            chosen = self.source_ui(&mut sides[0], open, &mut action);
            self.target_ui(&mut sides[1], open, target);
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.add_enabled(chosen > 0, egui::Button::new(tr("Copy selected…"))).clicked() {
                action = Some(Action::Copy);
            }
            // A file is only read: nothing is copied into it.
            let other = match self.source {
                Some(Source::Open(n)) => Some(n),
                _ => None,
            };
            if ui.add_enabled(other.is_some(), egui::Button::new(tr("Exchange source and target"))).clicked() {
                if let Some(n) = other {
                    self.set_source(Some(Source::Open(self.target)));
                    self.target = n;
                }
            }
            if ui.button(tr("Close")).clicked() {
                action = Some(Action::Close);
            }
        });
        action
    }

    /// The side of the source; the number of pages to copy.
    fn source_ui(&mut self, ui: &mut egui::Ui, open: &[OpenProject], action: &mut Option<Action>) -> usize {
        ui.strong(tr("Source"));
        let mut source = self.source;
        ui.horizontal(|ui| {
            let name = match source {
                Some(Source::Open(n)) => open.iter().find(|o| o.id == n).map(|o| o.name.clone()),
                Some(Source::File) => self.file.as_ref().map(|f| f.name.clone()),
                None => None,
            };
            egui::ComboBox::from_id_salt("copy_source").selected_text(name.unwrap_or_else(|| tr("(none)").to_string())).show_ui(ui, |ui| {
                for o in open.iter().filter(|o| o.id != self.target) {
                    ui.selectable_value(&mut source, Some(Source::Open(o.id)), o.name.clone());
                }
                if let Some(f) = &self.file {
                    ui.selectable_value(&mut source, Some(Source::File), f.name.clone());
                }
            });
            if ui.button(tr("Project file…")).clicked() {
                *action = Some(Action::File);
            }
        });
        if source != self.source {
            self.set_source(source);
        }
        let prj = match self.source {
            Some(Source::Open(n)) => open.iter().find(|o| o.id == n).map(|o| (o.prj, o.generation)),
            Some(Source::File) => self.file.as_ref().map(|f| (&f.prj, 0)),
            None => None,
        };
        let Some((prj, generation)) = prj else {
            ui.weak(tr("Choose an open project or a project file to copy pages from."));
            return 0;
        };
        self.filter.follow_project(prj, generation, ui.ctx());
        let mut section = None;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.text).hint_text(tr("Filter")).desired_width(140.0));
            section = filter_choice(ui, prj, &self.filter, tr("Lists only the pages of a working section"));
        });
        if let Some(name) = section {
            self.filter = PageFilter::new(name);
            ui.ctx().request_repaint();
        }
        let shown = listed(prj, &self.filter, &self.text);
        let can = |i: usize| transfer::copies(prj.pages[i].kind);
        ui.horizontal(|ui| {
            if ui.button(tr("Select all")).clicked() {
                self.ticked.extend(shown.iter().filter(|i| can(**i)).map(|&i| prj.pages[i].id));
            }
            if ui.button(tr("Select none")).clicked() {
                self.ticked.clear();
            }
        });
        page_rows(ui, "copy_source_pages", shown.len(), |ui, n| {
            let page = &prj.pages[shown[n]];
            let mut on = self.ticked.contains(&page.id);
            let row = ui.add_enabled(can(shown[n]), egui::Checkbox::new(&mut on, title(prj, page)));
            if row.on_disabled_hover_text(tr("Pages of the panel layout and of buildings stay in their project")).changed() {
                if on {
                    self.ticked.insert(page.id);
                } else {
                    self.ticked.remove(&page.id);
                }
            }
        });
        let chosen = shown.iter().filter(|i| can(**i) && self.ticked.contains(&prj.pages[**i].id)).count();
        ui.weak(tr_fmt!("{} of {} items chosen", chosen, shown.len()));
        chosen
    }

    fn target_ui(&mut self, ui: &mut egui::Ui, open: &[OpenProject], target: &OpenProject) {
        ui.strong(tr("Target"));
        egui::ComboBox::from_id_salt("copy_target").selected_text(target.name.clone()).show_ui(ui, |ui| {
            for o in open.iter().filter(|o| self.source != Some(Source::Open(o.id))) {
                ui.selectable_value(&mut self.target, o.id, o.name.clone());
            }
        });
        let pages = &target.prj.pages;
        if let Some(page) = pages.get(target.page) {
            ui.weak(tr_fmt!("The copies are inserted after page {}", target.prj.page_full_name(page)));
        }
        page_rows(ui, "copy_target_pages", pages.len(), |ui, n| {
            let text = RichText::new(title(target.prj, &pages[n]));
            ui.label(if n == target.page { text.strong() } else { text });
        });
    }
}

/// The places of the pages of `prj` that the filter keeps and whose name or description holds `text`.
fn listed(prj: &Project, filter: &PageFilter, text: &str) -> Vec<usize> {
    let (kept, text) = (filter.kept(), text.trim().to_lowercase());
    let matches = |page: &Page| kept.as_ref().is_none_or(|k| k.contains(&page.id)) && (text.is_empty() || title(prj, page).to_lowercase().contains(&text));
    (0..prj.pages.len()).filter(|&i| matches(&prj.pages[i])).collect()
}

fn title(prj: &Project, page: &Page) -> String {
    format!("{} {}", prj.page_full_name(page), page.description)
}

/// A list of `count` rows, each one line high.
fn page_rows(ui: &mut egui::Ui, id: &str, count: usize, mut row: impl FnMut(&mut egui::Ui, usize)) {
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, true]).max_height(320.0).show_rows(ui, height, count, |ui, rows| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        for n in rows {
            ui.horizontal(|ui| row(ui, n));
        }
    });
}

#[cfg(test)]
mod tests;
