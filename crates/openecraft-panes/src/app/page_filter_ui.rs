//! The page filter (roadmap F02.1): a working section (roadmap 2.39) that limits the page list and the commands
//! *Previous page* and *Next page* to its pages. The page open is always listed. Every project window has a
//! filter of its own; the last choice is kept for the next start. In a project without a section of the name all
//! pages are shown.

use super::working_sections_ui::Made;
use crate::session::Session;
use openecraft_core::model::Project;
use openecraft_core::working_sections::{all, find, members};
use openecraft_i18n::{lang, tr};
use std::collections::BTreeSet;
use std::sync::Arc;

type Ids = Arc<BTreeSet<u64>>;

/// The pages the filter keeps, made by a job beside the window when the project or the filter changed.
pub struct PageFilter {
    /// The name of the section chosen; empty: no filter.
    section: String,
    made: Made<Ids>,
}

impl PageFilter {
    /// The filter by the section `section`, not evaluated yet.
    pub fn new(section: String) -> PageFilter {
        PageFilter { section, made: Made::default() }
    }

    /// Drops the pages of the project shown before another one comes in its place; the choice stays.
    pub fn forget(&mut self) {
        self.made = Made::default();
    }

    /// Has the pages made again when the project or the section changed.
    pub fn follow(&mut self, session: &Session, ctx: &egui::Context) {
        self.follow_project(&session.prj, session.prj.generation(), ctx);
    }

    /// [`Self::follow`] for the project `prj` in the state `generation`.
    pub fn follow_project(&mut self, prj: &Project, generation: u64, ctx: &egui::Context) {
        let Ok(def) = find(prj, &self.section) else { return self.forget() };
        let of = (generation, lang(), def.clone());
        self.made.refresh(of, prj, ctx, ctx.input(|i| i.time), |prj, def| Ok(Arc::new(members(prj, def)?.pages(prj).into_iter().map(|i| prj.pages[i].id).collect())));
    }

    /// The ids of the pages to list; none: all of them (no filter, not evaluated yet, or one that fails).
    pub fn kept(&self) -> Option<Ids> {
        self.made.result()?.as_ref().ok().cloned()
    }

    /// Why the filter cannot be evaluated.
    fn error(&self) -> Option<&str> {
        self.made.result()?.as_ref().err().map(String::as_str)
    }

    /// The page after (or before) `page` that the filter keeps.
    pub fn next(&self, prj: &Project, page: usize, forward: bool) -> Option<usize> {
        let kept = self.kept();
        let shown = |i: &usize| kept.as_ref().is_none_or(|k| k.contains(&prj.pages[*i].id));
        if forward { (page + 1..prj.pages.len()).find(shown) } else { (0..page.min(prj.pages.len())).rev().find(shown) }
    }
}

/// The choice of the filter beside a list of pages, when it was made; `tip` tells what it does there. Nothing is shown
/// in a project without working sections.
pub fn filter_choice(ui: &mut egui::Ui, prj: &Project, filter: &PageFilter, tip: &str) -> Option<String> {
    all(prj).next()?;
    let mut to = filter.section.clone();
    super::files::section_combo(ui, prj, &mut to).on_hover_text(tip);
    if let Some(e) = filter.error() {
        ui.colored_label(crate::style::error(), tr("Filter fails")).on_hover_text(e);
    }
    (to != filter.section).then_some(to)
}

#[cfg(test)]
mod tests;
