//! Moving pages and sections in the Pages navigator by drag and drop: where a drop
//! lands (between pages, onto a section, between sections, below the list for the
//! top level), the marker in the list, the label under the pointer that tells the
//! name the page or section gets, opening a collapsed section the drag is held over
//! and scrolling at the edges of the list.

use super::*;
use openecraft_core::page_tree::{self, Level};
use openecraft_core::sections;
use openecraft_core::structure::{Aspect, Dt};

/// What is dragged in the page list (the drag payload).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dragged {
    Page(usize),
    Section(u64),
}

/// Where a drop puts the dragged row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DropAt {
    /// A page into a section (0: top level) before one of its pages (`None`: after them).
    Page { section: u64, before: Option<usize> },
    /// A section into a section (0: top level) before one of its subsections (`None`:
    /// after them).
    Section { parent: u64, before: Option<u64> },
    /// Pages into a group of the page tree: they get the identifiers of its page `like` at these `aspects`.
    Group { like: usize, aspects: [bool; Aspect::ALL.len()] },
}

/// The levels of the page tree down to its group `designation`, `like` a page in it; none where the tree groups by the
/// whole designation and for the pages without one.
fn levels_to(prj: &Project, levels: &[Level], like: usize, designation: &str) -> Option<Vec<Level>> {
    let (mut above, mut at) = (Vec::new(), String::new());
    for level in levels {
        let id = level.of(prj.pages.get(like)?);
        if id.is_empty() {
            continue;
        }
        at.push_str(&level.format(&id));
        above.push(*level);
        if at == designation {
            return Some(above);
        }
    }
    None
}

/// The aspects the group `designation` of the page tree stands for, `like` a page in it: those of the levels down to it,
/// all where the tree groups by the whole designation and for the pages without one.
fn group_aspects(prj: &Project, like: usize, designation: &str) -> [bool; Aspect::ALL.len()] {
    let levels = page_tree::levels(&prj.structures);
    match levels_to(prj, &levels, like, designation) {
        Some(above) => Aspect::ALL.map(|a| above.contains(&Level::Aspect(a))),
        None => Aspect::ALL.map(|a| levels.is_empty() || levels.contains(&Level::Aspect(a))),
    }
}

/// The identifier or code the group `designation` of the page tree stands for, `like` a page in it: the one of its own
/// level; where the tree groups by the whole designation, none if that has several.
pub fn group_identifier(prj: &Project, like: usize, designation: &str) -> Option<(Level, String)> {
    let page = prj.pages.get(like)?;
    let levels = page_tree::levels(&prj.structures);
    let level = if levels.is_empty() {
        Level::all().into_iter().find(|l| !l.of(page).is_empty() && l.format(&l.of(page)) == designation)?
    } else {
        levels_to(prj, &levels, like, designation)?.pop()?
    };
    Some((level, level.of(page)))
}

/// The identifiers of [`DropAt::Group`].
pub fn group_target(prj: &Project, like: usize, aspects: [bool; Aspect::ALL.len()]) -> page_move_ui::Target {
    let dt = Dt::of_page(&prj.pages[like]);
    Aspect::ALL.into_iter().zip(aspects).filter(|(_, on)| *on).map(|(a, _)| (a, dt.get(a).to_string())).collect()
}

/// How the list shows the drop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    /// An insertion line at this height, from `left` to the right edge.
    Line { y: f32, left: f32 },
    /// The section header the drop goes into.
    Into(egui::Rect),
}

/// Part of a row the pointer is over.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone {
    Above,
    Into,
    Below,
}

/// The zone of a row from `top` to `bottom` at height `y`: halves for a page row;
/// with `into` the middle half of the row means into it (a section header).
pub fn zone(top: f32, bottom: f32, y: f32, into: bool) -> Zone {
    let t = (y - top) / (bottom - top).max(1.0);
    match (into, t) {
        (true, t) if t < 0.25 => Zone::Above,
        (true, t) if t > 0.75 => Zone::Below,
        (true, _) => Zone::Into,
        (false, t) if t < 0.5 => Zone::Above,
        (false, _) => Zone::Below,
    }
}

/// The page after `page` in its section, if any.
pub fn next_in_section(prj: &Project, page: usize) -> Option<usize> {
    (page + 1 < prj.pages.len() && sections::of_page(prj, page + 1) == sections::of_page(prj, page)).then_some(page + 1)
}

/// The section after `id` among its siblings, if any.
pub fn next_sibling(prj: &Project, id: u64) -> Option<u64> {
    let parent = sections::get(prj, id).map_or(0, |s| s.parent);
    let siblings = sections::children(prj, parent);
    let k = siblings.iter().position(|&c| c == id)?;
    siblings.get(k + 1).copied()
}

pub fn parent(prj: &Project, id: u64) -> u64 {
    sections::get(prj, id).map_or(0, |s| if sections::get(prj, s.parent).is_some() { s.parent } else { 0 })
}

/// Whether the drop leaves everything where it is.
pub fn unchanged(prj: &Project, dragged: Dragged, drop: DropAt) -> bool {
    match (dragged, drop) {
        (Dragged::Page(p), DropAt::Page { section, before }) => sections::of_page(prj, p) == section && (before == Some(p) || before == next_in_section(prj, p)),
        // Told for all pages dragged by `App::describe_drop`.
        (Dragged::Page(_), DropAt::Group { .. }) => false,
        (Dragged::Section(id), DropAt::Section { parent: to, before }) => parent(prj, id) == to && (before == Some(id) || before == next_sibling(prj, id)),
        _ => true,
    }
}

/// Collects the drop target while the rows of the page list are drawn.
pub struct Probe {
    /// Rows can be dragged.
    pub enabled: bool,
    /// The list is grouped by structure: pages go onto its groups only.
    pub by_tree: bool,
    pub dragged: Option<Dragged>,
    pub pointer: Option<egui::Pos2>,
    /// The section header under the pointer (its id and the header's widget id).
    pub over_section: Option<(u64, egui::Id)>,
    pub target: Option<(DropAt, Mark)>,
    /// The dragged section and the sections below it.
    pub blocked: Vec<u64>,
    /// The pointer is over a row the drag cannot go to.
    pub refused: bool,
    /// Bottom and left edge of the rows drawn so far.
    pub bottom: f32,
    pub left: f32,
}

impl Probe {
    /// A probe for a list whose rows are not dragged.
    pub fn off() -> Probe {
        Probe { enabled: false, by_tree: false, dragged: None, pointer: None, over_section: None, target: None, blocked: Vec::new(), refused: false, bottom: f32::NEG_INFINITY, left: f32::INFINITY }
    }

    /// A probe for the rows of `ui` (the inside of the list's scroll area).
    pub fn new(ui: &egui::Ui, prj: &Project) -> Probe {
        let dragged = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).map(|d| *d);
        let pointer = ui.ctx().pointer_latest_pos().filter(|p| ui.clip_rect().contains(*p));
        let blocked = match dragged {
            Some(Dragged::Section(id)) => sections::subtree(prj, id),
            _ => Vec::new(),
        };
        Probe { enabled: true, dragged, pointer: pointer.filter(|_| dragged.is_some()), blocked, ..Probe::off() }
    }

    pub fn over(&mut self, rect: egui::Rect) -> Option<f32> {
        self.bottom = self.bottom.max(rect.bottom());
        self.left = self.left.min(rect.left());
        self.pointer.map(|p| p.y).filter(|y| (rect.top()..rect.bottom()).contains(y))
    }

    /// A page row: a dragged page goes before or after it.
    pub fn page(&mut self, prj: &Project, rect: egui::Rect, i: usize) {
        let Some(y) = self.over(rect) else { return };
        if self.by_tree || !matches!(self.dragged, Some(Dragged::Page(_))) {
            return;
        }
        let section = sections::of_page(prj, i);
        self.target = Some(match zone(rect.top(), rect.bottom(), y, false) {
            Zone::Above => (DropAt::Page { section, before: Some(i) }, Mark::Line { y: rect.top(), left: rect.left() }),
            _ => (DropAt::Page { section, before: next_in_section(prj, i) }, Mark::Line { y: rect.bottom(), left: rect.left() }),
        });
    }

    /// A section header (`block_bottom`: the bottom of its open body): a dragged page
    /// goes into it, a dragged section into it or before or after it.
    pub fn section(&mut self, prj: &Project, header: &egui::Response, block_bottom: f32, id: u64) {
        self.section_at(prj, header.rect, block_bottom, id);
        if self.over_section.is_some_and(|(s, _)| s == id) {
            self.over_section = Some((id, header.id));
        }
    }

    pub fn section_at(&mut self, prj: &Project, header: egui::Rect, block_bottom: f32, id: u64) {
        self.bottom = self.bottom.max(block_bottom);
        let Some(y) = self.over(header).filter(|_| !self.by_tree) else { return };
        self.over_section = Some((id, egui::Id::NULL));
        match self.dragged {
            Some(Dragged::Page(_)) => self.target = Some((DropAt::Page { section: id, before: None }, Mark::Into(header))),
            Some(Dragged::Section(_)) => {
                let zone = zone(header.top(), header.bottom(), y, true);
                // Into itself or before / after a section below it.
                if self.blocked.contains(&id) && (zone == Zone::Into || self.blocked.contains(&parent(prj, id))) {
                    self.refused = true;
                    return;
                }
                let p = parent(prj, id);
                self.target = Some(match zone {
                    Zone::Above => (DropAt::Section { parent: p, before: Some(id) }, Mark::Line { y: header.top(), left: header.left() }),
                    Zone::Below => (DropAt::Section { parent: p, before: next_sibling(prj, id) }, Mark::Line { y: block_bottom, left: header.left() }),
                    Zone::Into => (DropAt::Section { parent: id, before: None }, Mark::Into(header)),
                });
            }
            None => {}
        }
    }

    /// The header of the group `designation` of the page tree with the page `like` in it: dragged pages go into it.
    pub fn group(&mut self, prj: &Project, header: egui::Rect, like: usize, designation: &str) {
        if self.over(header).is_some() && self.by_tree && matches!(self.dragged, Some(Dragged::Page(_))) {
            self.target = Some((DropAt::Group { like, aspects: group_aspects(prj, like, designation) }, Mark::Into(header)));
        }
    }

    /// The space below the rows (`strip`: the top-level row shown while dragging):
    /// the end of the top level.
    pub fn below(&mut self, strip: Option<egui::Rect>) {
        let Some(y) = self.pointer.map(|p| p.y) else { return };
        if self.target.is_some() || self.refused || y < self.bottom {
            return;
        }
        let mark = strip.map_or(Mark::Line { y: self.bottom, left: self.left }, Mark::Into);
        self.target = match self.dragged {
            Some(Dragged::Page(_)) => Some((DropAt::Page { section: 0, before: None }, mark)),
            Some(Dragged::Section(_)) => Some((DropAt::Section { parent: 0, before: None }, mark)),
            None => None,
        };
    }

    /// Scrolls the list while a drag is held near its top or bottom edge.
    pub fn scroll_at_edges(ui: &egui::Ui) {
        if !egui::DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx()) {
            return;
        }
        let (clip, Some(p)) = (ui.clip_rect(), ui.ctx().pointer_latest_pos()) else { return };
        if !clip.x_range().contains(p.x) {
            return;
        }
        const EDGE: f32 = 24.0;
        let dy = if (clip.top() - EDGE..clip.top() + EDGE).contains(&p.y) {
            8.0
        } else if (clip.bottom() - EDGE..clip.bottom() + EDGE).contains(&p.y) {
            -8.0
        } else {
            return;
        };
        ui.scroll_with_delta_animation(egui::vec2(0.0, dy), egui::style::ScrollAnimation::none());
        ui.ctx().request_repaint();
    }
}

/// What a drop does, for the label at the pointer: `Ok(None)` for no change, `Err` for
/// a drag that cannot be dropped.
pub type Outcome = Result<Option<String>, String>;

/// What a description of a drop depends on: the project of the list, what is dragged,
/// where in the list it is dropped and the window of another project under the pointer.
pub type DropKey = (u32, Dragged, Option<DropAt>, openecraft_shell::projects::PageDrop);

/// The drag of the page list between frames: the last target and its description,
/// and the section the drag is held over.
#[derive(Default)]
pub struct DragState {
    pub described: Option<(DropKey, Outcome)>,
    pub hold: Option<(u64, f64)>,
    /// Where the pointer was last seen on the screen: a page released outside the window
    /// is copied into the project of the window under it.
    pub screen: Option<egui::Pos2>,
}

/// After this time over a collapsed section it opens.
pub const HOLD_OPEN: f64 = 0.6;
