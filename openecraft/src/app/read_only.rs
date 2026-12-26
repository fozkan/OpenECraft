//! What of the project in front may not be edited, shown before an edit is refused: a page another user has locked, and
//! what working sections keep off it (roadmap 2.39: the section of the branch shown, those branches hold, the rights of
//! the user on the project server).

use super::App;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::SymbolInst;
use openecraft_panes::app::properties_panel::function_held;
use openecraft_panes::app::remote_ui::PageLimits;
use std::sync::Arc;

impl App {
    /// The limits of the project in front; those of the project server are about the shared project alone.
    pub(super) fn limits(&self) -> impl Iterator<Item = Arc<ReadOnly>> {
        [Some(self.session.read_only()), self.front_shared().and_then(|_| self.remote.read_only())].into_iter().flatten()
    }

    /// Why nothing may be drawn on page `page` because of working sections.
    pub(super) fn page_outside(&self, page: usize) -> Option<String> {
        let id = self.session.prj.pages.get(page)?.id;
        self.limits().find_map(|l| l.page(id).map(String::from))
    }

    /// Nothing may be drawn on the page with the id `id` because of working sections.
    pub(super) fn is_page_outside(&self, id: u64) -> bool {
        self.limits().any(|l| l.page(id).is_some())
    }

    /// Why page `page` is read only here: another user has locked it, or working sections keep it.
    pub(super) fn page_read_only(&self, page: usize) -> Option<String> {
        self.page_limits().read_only(self.session.prj.pages.get(page)?.id)
    }

    /// What of the pages may not be edited, for the panes that show it.
    pub(super) fn page_limits(&self) -> PageLimits<'_> {
        PageLimits { shared: self.front_shared(), sections: self.limits().collect() }
    }

    /// Page `page` may not be deleted: another user has locked it, or working sections keep something on it.
    pub(super) fn page_kept(&self, page: usize) -> bool {
        let Some(id) = self.session.prj.pages.get(page).map(|p| p.id) else { return false };
        self.page_limits().keeps(id)
    }

    /// Why nothing of the item `id` of the current page may change because of working sections. The label and the text of a
    /// further placement are edited in its function, which may be on a page that is open.
    fn item_outside(&self, id: u64) -> Option<String> {
        let page = self.session.prj.pages.get(self.session.page)?;
        if page.symbols.iter().any(|s| s.id == id && s.is_placement() && self.function_held(s).is_none()) {
            return None;
        }
        self.limits().find_map(|l| l.item(page, id).map(String::from))
    }

    /// Why the label and the text of the symbol `s` of the current page cannot be edited here.
    pub(super) fn function_held(&self, s: &SymbolInst) -> Option<String> {
        function_held(&self.session.prj, &self.page_limits(), self.session.page, s)
    }

    /// Working sections keep the data of the device `tag`.
    pub(super) fn device_outside(&self, tag: &str) -> bool {
        self.limits().any(|l| l.device(tag).is_some())
    }

    /// Working sections keep the name of the device `tag`.
    pub(super) fn name_outside(&self, tag: &str) -> bool {
        self.limits().any(|l| l.keeps_name(tag))
    }

    /// What working sections keep of the selected items (none: of the page): the reason, and whether nothing of them may
    /// change.
    pub(super) fn selection_outside(&self) -> Option<(String, bool)> {
        let sel = &self.editor.selection;
        if let Some(why) = self.page_outside(self.session.page) {
            return Some((why, sel.iter().all(|id| self.item_outside(*id).is_some())));
        }
        let page = self.session.prj.pages.get(self.session.page)?;
        let mut symbols = page.symbols.iter().filter(|s| sel.contains(&s.id));
        symbols.find_map(|s| self.limits().find_map(|l| l.data_of(s).map(String::from))).map(|why| (why, false))
    }

    /// Working sections keep the cable with the id `id`.
    pub(super) fn cable_outside(&self, id: u64) -> bool {
        self.session.prj.cables.iter().find(|c| c.id == id).is_some_and(|c| self.limits().any(|l| l.cable(&c.tag).is_some()))
    }
}

#[cfg(test)]
mod tests;
