//! What inactive model options keep on a page as the editor shows it beside the page (roadmap 2.23): drawn by the
//! rules of the page, never a part of [`super::draw_page`], so that no print and no export holds it.

use super::{Draw, Opts};
use crate::index::Index;
use crate::model::{ImageItem, Project};
use crate::netlist::Netlist;

/// The switched-off items of one page.
pub struct SwitchedOff {
    /// A project with the page alone, the items in its lists.
    prj: Project,
}

impl SwitchedOff {
    /// Those of the page `page_i`; none when all of it is in effect.
    pub fn of(prj: &Project, page_i: usize) -> Option<SwitchedOff> {
        let page = prj.pages.get(page_i).filter(|pg| !pg.switched_off_items().is_empty())?;
        let mut alone = page.switched_off_alone();
        // They shorten the tags of what lies in them; drawn once more, they are below those of the page.
        alone.structure_boxes.clone_from(&page.structure_boxes);
        alone.regions.clone_from(&page.regions);
        let mut out = prj.without_pages();
        out.pages.push(alone);
        Some(SwitchedOff { prj: out })
    }

    /// The project that holds them on its only page, to look for the item at a point.
    pub fn project(&self) -> &Project {
        &self.prj
    }

    /// Whether `id`, found on that page, is one of them, not a box or region that shortens the tags.
    pub fn holds(&self, id: u64) -> bool {
        let page = &self.prj.pages[0];
        !page.structure_boxes.iter().any(|b| b.id == id) && !page.regions.iter().any(|r| r.id == id)
    }

    pub fn images(&self) -> &[ImageItem] {
        self.prj.pages[0].graphics().images()
    }

    /// Draws them as they would be drawn in effect, without what comes from other pages: cross references and
    /// the colours and numbers of the potentials.
    pub fn draw(&self, d: &mut dyn Draw) {
        let none = Netlist::default();
        let opts = Opts { screen: true, hide_cross_references: true, plain_wires: true, ..Opts::default() };
        super::draw_sheet(d, &self.prj, &Index::default(), (&none, &none), 0, &opts, &[]);
    }
}

#[cfg(test)]
mod tests;
