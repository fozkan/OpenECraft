//! The content of switched-off options in the editor (roadmap 2.23): the faint item clicked, the places of the
//! switched-off pages in the page list and the window that shows one of them. A switched-off page has no place
//! among the pages of the project, so the page worked in never is one: a command cannot reach it.

use super::navigator::{page_icon, PageAction};
use openecraft_ui::row_menu::{self, Offered};
use crate::editor::Editor;
use egui::RichText;
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::routing3d::Routing;
use openecraft_core::structure;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::HashMap;

#[derive(Default)]
pub struct SwitchedOffUi {
    /// The item clicked and where: the window offers to switch its option on.
    pub offer: Option<(u64, egui::Pos2)>,
    /// The page shown in a window.
    pub page: Option<OffPage>,
    pub rows: PageRows,
}

/// A switched-off page in the page list.
#[derive(Clone, Debug, PartialEq)]
pub struct PageRow {
    pub id: u64,
    pub kind: PageKind,
    /// Its name as the list groups the pages: alone by structure, else in full.
    pub name: String,
    pub description: String,
}

/// The switched-off pages by the page of the project they stand beside.
#[derive(Default)]
pub struct PageRows {
    /// The state of the project (`Prj::generation`) and the list (by structure) they are for.
    key: Option<(u64, bool)>,
    before: HashMap<usize, Vec<PageRow>>,
    after: HashMap<usize, Vec<PageRow>>,
}

impl PageRows {
    pub fn follow(&mut self, prj: &Project, generation: u64, by_structure: bool) {
        if self.key == Some((generation, by_structure)) {
            return;
        }
        *self = PageRows { key: Some((generation, by_structure)), ..Default::default() };
        // The groups of the list: a page stands among those of its own group.
        let group = |pg: &Page| (pg.kind.enclosure(), if by_structure { structure::page_structure(pg) } else { pg.section.to_string() });
        for (at, pg) in prj.switched_off_places() {
            let mine = group(pg);
            let same = |i: &usize| group(&prj.pages[*i]) == mine;
            let row = PageRow {
                id: pg.id,
                kind: pg.kind,
                name: if by_structure { pg.name.clone() } else { structure::page_full_name(pg) },
                description: pg.description.clone(),
            };
            let (list, page) = match ((0..at).rev().find(same), (at..prj.pages.len()).find(same)) {
                (Some(i), _) => (&mut self.after, i),
                (None, Some(i)) => (&mut self.before, i),
                // The only page of its group.
                (None, None) if at > 0 => (&mut self.after, at - 1),
                (None, None) => (&mut self.before, 0),
            };
            list.entry(page).or_default().push(row);
        }
    }

    /// Those shown before page `i`.
    pub fn before(&self, i: usize) -> &[PageRow] {
        self.before.get(&i).map_or(&[], Vec::as_slice)
    }

    /// Those shown after page `i`.
    pub fn after(&self, i: usize) -> &[PageRow] {
        self.after.get(&i).map_or(&[], Vec::as_slice)
    }
}

/// The switched-off pages beside a page of the page list, faint (none to `hide` them); a click opens one.
pub fn switched_off_rows(prj: &Project, hide: bool, rows: &[PageRow], ui: &mut egui::Ui) -> PageAction {
    let mut action = PageAction::None;
    for row in rows.iter().filter(|_| !hide) {
        let menu = row_menu::begin(ui, ("switched off", row.id));
        let text = RichText::new(format!("{}   {}", row.name, row.description)).weak().italics();
        let r = ui.push_id(("switched_off", row.id), |ui| ui.add(egui::Button::selectable(false, (page_icon(row.kind), text)))).inner;
        let r = match prj.switched_off_by(row.id) {
            Some(o) => r.on_hover_text(tr_fmt!("Page {} belongs to option {}, which is switched off.", row.name, o.name)),
            None => r,
        };
        if r.offered(tr("Open")).clicked() {
            action = PageAction::SwitchedOff(row.id);
        }
        menu.end(ui);
    }
    action
}

/// The analysis of the page `alone`, without searching the 3D routing: the page shows no routes, and the search would
/// hold up the window after every edit.
fn analysis_of(alone: &Project) -> Analysis {
    QueryDb::default().analyse_kept(alone, &Routing::default())
}

/// A switched-off page shown read-only: a copy in a project of its own.
pub struct OffPage {
    pub id: u64,
    generation: u64,
    prj: Project,
    analysis: Analysis,
    editor: Editor,
}

impl OffPage {
    /// The page `id` of `prj`, drawn as `settings` draws the pages; none when it is not switched off.
    pub fn open(prj: &Project, generation: u64, id: u64, settings: &Editor) -> Option<OffPage> {
        let alone = prj.switched_off_page_alone(id)?;
        let mut editor = settings.for_second_page();
        editor.read_only = true;
        editor.keys_active = false;
        Some(OffPage { id, generation, analysis: analysis_of(&alone), prj: alone, editor })
    }

    /// Takes the page as `prj` has it now, once an edit is `done`; false when it is no longer switched off.
    pub fn follow(&mut self, prj: &Project, generation: u64, done: bool) -> bool {
        if self.generation == generation || !done {
            return true;
        }
        let Some(alone) = prj.switched_off_page_alone(self.id) else { return false };
        self.analysis = analysis_of(&alone);
        self.prj = alone;
        self.generation = generation;
        true
    }

    pub fn page(&self) -> &Page {
        &self.prj.pages[0]
    }

    /// Draws the page, with the graphics card as `settings` does; what the view would write is dropped.
    pub fn ui(&mut self, ui: &mut egui::Ui, faint: bool, settings: &Editor) {
        self.editor.share_graphics_card(settings);
        self.editor.show_switched_off = faint;
        self.editor.read_only_reason = tr("The page belongs to a switched-off option – read only").to_string();
        self.editor.ui(ui, &mut CopyOnWrite::with_copy(&self.prj, None), 0, &self.analysis.index, &self.analysis);
    }
}

#[cfg(test)]
mod tests;
