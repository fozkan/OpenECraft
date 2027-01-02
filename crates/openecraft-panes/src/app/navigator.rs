//! The navigator tabs: pages, devices, connections, cables, layers, check, review,
//! unplaced functions, strips / plugs and PLC (each a docked pane).

use super::*;
use openecraft_ui::row_menu::Offered;
use openecraft_api::Plugins;
use openecraft_core::structure;

/// What a row of the page list asks for.
pub enum PageAction {
    None,
    Goto(usize),
    /// Shows the switched-off page of this id in a window.
    SwitchedOff(u64),
    Properties(usize),
    Lock(openecraft_core::collab::Target, bool),
    Table,
    Section(sections_ui::SectionAction),
    /// A page command on this page (new page after it, delete, renumber).
    Run(usize, crate::commands::Cmd),
    /// Copies the page into another open project.
    CopyTo(usize, u32),
    /// Asks how the page, with those marked beside it, goes to another structure.
    Structure(usize, page_move_ui::Target),
    /// Renames the identifier or code a group of the page tree stands for, in the structure management.
    Rename(openecraft_core::page_tree::Level, String),
    /// Lists only these pages.
    ListOnly(Vec<usize>),
    /// Shows these pages as small pictures.
    Preview(Vec<usize>),
    /// Ctrl+click (`false`) or Shift+click (`true`) on a page: marks it with others.
    Mark(usize, bool),
}

impl PageAction {
    pub fn or(self, other: PageAction) -> PageAction {
        match self {
            PageAction::None => other,
            a => a,
        }
    }
}

/// An entry no symbol stands for yet, dragged into the page or (true) clicked; `why` it may be placed nowhere.
pub fn free_entry(ui: &mut egui::Ui, id: (&str, &str, &str), payload: crate::editor::PlacePayload, text: String, why: Option<&str>) -> bool {
    if let Some(why) = why {
        ui.weak(format!("🔒 {text}")).on_hover_text(why);
        return false;
    }
    drag_source(ui, ui.make_persistent_id(id), payload, |ui| ui.selectable_label(false, RichText::new(text).weak()).on_hover_text(tr("Click, or drag it into the page"))).offered(tr("Place")).clicked()
}

/// The pages marked in the page list (Ctrl+click, Shift+click), by their places: copied
/// and duplicated together. They hold for one state of the page list, its `stamp` (the
/// project and the order of its pages, [`PageMarks::stamp`]), and are forgotten when it
/// changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageMarks {
    marked: std::collections::BTreeSet<usize>,
    stamp: u64,
}

impl PageMarks {
    /// The state of the page list the marks hold for: the project (`project`, its open
    /// window and file) and its pages in their order.
    pub fn stamp(project: impl std::hash::Hash, prj: &Project) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        project.hash(&mut h);
        prj.pages.len().hash(&mut h);
        for pg in &prj.pages {
            (pg.id, &pg.name, &pg.description, pg.section).hash(&mut h);
        }
        h.finish()
    }

    /// Forgets the marks when the page list is no longer in the state `stamp`.
    pub fn follow(&mut self, stamp: u64) {
        if self.stamp != stamp {
            self.marked.clear();
            self.stamp = stamp;
        }
    }

    /// A click on page `i`, `current` shown, the rows shown in the order `rows`: Ctrl
    /// marks or unmarks it (the current page is marked with the first), Shift marks the
    /// rows from the current page's to it, a plain click forgets the marks.
    pub fn click(&mut self, i: usize, current: usize, stamp: u64, rows: &[usize], ctrl: bool, shift: bool) {
        self.follow(stamp);
        if shift {
            let at = |p: usize| rows.iter().position(|&r| r == p);
            self.marked = match (at(current), at(i)) {
                (Some(a), Some(b)) => rows[a.min(b)..=a.max(b)].iter().copied().collect(),
                _ => [i].into(),
            };
        } else if ctrl {
            if self.marked.is_empty() {
                self.marked.insert(current);
            }
            if !self.marked.remove(&i) {
                self.marked.insert(i);
            }
        } else {
            self.marked.clear();
        }
    }

    /// Whether page `i` is marked (after [`PageMarks::follow`]).
    pub fn is_marked(&self, i: usize) -> bool {
        self.marked.contains(&i)
    }

    /// Marks page `i` alone in the state `stamp`.
    pub fn mark_only(&mut self, i: usize, stamp: u64) {
        *self = PageMarks { marked: [i].into(), stamp };
    }

    /// The pages marked.
    pub fn marked(&self) -> impl Iterator<Item = usize> + '_ {
        self.marked.iter().copied()
    }

    /// The pages the menu of page `i` is about: those marked when it is one of them, else it alone.
    fn with(&self, i: usize) -> Vec<usize> {
        if self.is_marked(i) { self.marked().collect() } else { vec![i] }
    }

    /// The pages chosen in the state `stamp` of `count` pages: those marked, else the page
    /// `current`.
    pub fn chosen(&self, current: usize, count: usize, stamp: u64) -> Vec<usize> {
        let marked: Vec<usize> = self.marked.iter().copied().filter(|&i| self.stamp == stamp && i < count).collect();
        match (marked.is_empty(), current < count) {
            (false, _) => marked,
            (true, true) => vec![current],
            (true, false) => Vec::new(),
        }
    }
}

/// The icon of a page in the page list: a schematic page drawn, the others as a character.
pub fn page_icon(kind: PageKind) -> egui::Atom<'static> {
    if kind == PageKind::Schematic {
        egui::Atom::paint(egui::Vec2::splat(16.0), |ui, args| icons::paint(ui.painter(), args.rect, Icon::SchematicPage, args.fallback_text_color))
    } else {
        egui::Atom::from(openecraft_view::page_icon(kind))
    }
}

#[cfg(test)]
thread_local! {
    /// How many titles the rows of the Pages pane read from the `leaf` of a view on this thread.
    static TITLED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The view of the pages as the pane draws it.
pub struct PageView {
    pub(super) def: openecraft_core::forms::ViewDef,
    pub(super) tree: openecraft_view::TreeNode,
    /// The index of the page of each row.
    pub(super) pages: Vec<usize>,
    /// The first message of a format that failed.
    pub(super) error: Option<String>,
}

/// How the Pages pane lists the pages of a view.
#[derive(Clone, Copy)]
pub struct PageList {
    /// Below the groups of the page tree, which hold the structure: the pages are named without it.
    by_tree: bool,
    /// All pages in their order, in groups that come from the project: those of switched-off options
    /// have their place among them.
    all: bool,
    /// Pages and sections are dragged to move them: only all of them, by section.
    pub(super) drag: bool,
}

impl PageList {
    pub(super) fn of(def: &openecraft_core::forms::ViewDef) -> PageList {
        use openecraft_core::forms::LevelKey;
        let by_tree = def.levels.iter().any(|l| l.by == LevelKey::PageTree);
        let all = def.filter.trim().is_empty() && def.sorts.is_empty() && !def.levels.iter().any(|l| matches!(l.by, LevelKey::Format(_)));
        PageList { by_tree, all, drag: all && !by_tree && def.levels.first().is_some_and(|l| l.by == LevelKey::Section) }
    }
}

impl PageView {
    /// The first page of a group, here or below.
    fn first(&self, g: &openecraft_view::TreeNode) -> Option<usize> {
        g.rows.iter().map(|&r| self.pages[r]).chain(g.children.iter().filter_map(|c| self.first(c))).min()
    }

    /// The pages of a group, here and below.
    fn under(&self, g: &openecraft_view::TreeNode) -> Vec<usize> {
        g.rows.iter().map(|&r| self.pages[r]).chain(g.children.iter().flat_map(|c| self.under(c))).collect()
    }

    /// The entries of the menu of a group that show its pages apart.
    pub(super) fn group_menu(&self, ui: &mut egui::Ui, g: &openecraft_view::TreeNode) -> PageAction {
        apart_menu(ui, || self.under(g))
    }

    /// Whether the page `page` is in a group, here or below.
    fn holds(&self, g: &openecraft_view::TreeNode, page: usize) -> bool {
        g.rows.iter().any(|&r| self.pages[r] == page) || g.children.iter().any(|c| self.holds(c, page))
    }
}

/// What the Pages pane reads of the window.
pub struct PagesEnv<'a> {
    /// The work area chosen.
    pub area: Option<structure::WorkArea>,
    /// The ids of the pages the page filter keeps; none: all pages.
    pub filter: Option<std::sync::Arc<std::collections::BTreeSet<u64>>>,
    /// The page shown is scrolled into view.
    pub scroll: bool,
    /// The locks and the working sections the pages show.
    pub limits: remote_ui::PageLimits<'a>,
    /// The project is only viewed here.
    pub view_only: bool,
    /// The other open projects a page can be copied into.
    pub copy_targets: Vec<(u32, String)>,
    /// Pages were copied, to be pasted.
    pub can_paste: bool,
    pub hide_switched_off: bool,
    /// The state of the page list ([`PageMarks::stamp`]).
    pub stamp: u64,
}

/// What the Pages pane asks of the window.
pub struct PagesOut {
    pub action: PageAction,
    /// Where a dragged page or section is, to be shown with the painter of the list and dropped.
    pub probe: page_dnd::Probe,
    pub painter: egui::Painter,
    /// The view of the list with other columns ([`pane_views::set_columns`]).
    pub columns: Option<(openecraft_core::forms::ViewDef, Vec<openecraft_core::forms::ReportColumn>)>,
    /// Why a cell of the list was not changed.
    pub error: Option<String>,
}

/// The rows of the Pages pane.
pub(super) struct PageTree<'a> {
    pub(super) prj: &'a Project,
    plugins: &'a Plugins,
    /// The page shown.
    page: usize,
    marks: &'a PageMarks,
    off: &'a switched_off_ui::PageRows,
    env: &'a PagesEnv<'a>,
    /// The pages of the rows drawn so far.
    shown: std::cell::RefCell<Vec<usize>>,
}

/// The Pages pane: the pages of the view `def`, marked with `marks`, those of switched-off options among them.
pub fn pages_pane(session: &mut Session, plugins: &Plugins, def: openecraft_core::forms::ViewDef, marks: &mut PageMarks, off: &mut switched_off_ui::PageRows, env: &PagesEnv<'_>, ui: &mut egui::Ui) -> PagesOut {
    let list = PageList::of(&def);
    let view = page_view(session, plugins, def, env);
    let prj = &session.prj;
    off.follow(prj, prj.generation(), list.by_tree);
    let tree = PageTree { prj, plugins, page: session.page, marks, off, env, shown: Default::default() };
    let out = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let mut action = PageAction::None;
        // Rows are dragged to move pages and sections; in the list by structure pages onto its groups.
        let mut probe = if list.drag || list.by_tree { page_dnd::Probe { by_tree: list.by_tree, ..page_dnd::Probe::new(ui, prj) } } else { page_dnd::Probe::off() };
        page_dnd::Probe::scroll_at_edges(ui);
        match &view {
            Ok(view) => {
                if let Some(e) = &view.error {
                    ui.weak(e.as_str());
                }
                action = tree.page_node(ui, view, &view.tree, &mut probe);
            }
            Err(e) => {
                ui.weak(e.as_str());
            }
        }
        if !list.drag {
            // Nothing goes below the rows of this list.
        } else if !prj.sections.is_empty() {
            // While dragging: the row for the top level, after the sections.
            let strip = probe.dragged.is_some().then(|| {
                ui.add_space(4.0);
                let r = ui.add(egui::Label::new(RichText::new(tr("(top level)")).weak()).selectable(false));
                r.rect.expand2(egui::vec2(0.0, 2.0)).with_max_x(ui.clip_rect().right() - 2.0)
            });
            probe.below(strip);
        } else {
            probe.below(None);
        }
        PagesOut { action, probe, painter: ui.painter().clone(), columns: None, error: None }
    });
    let out = out.inner;
    let rows = tree.shown.into_inner();
    followed(marks, &out.action, session.page, env.stamp, &rows);
    out
}

/// The marks after `action` in the page list, the page `current` shown, its rows in the order `rows`.
pub(super) fn followed(marks: &mut PageMarks, action: &PageAction, current: usize, stamp: u64, rows: &[usize]) {
    match *action {
        PageAction::Goto(_) => *marks = Default::default(),
        PageAction::Mark(i, shift) => marks.click(i, current, stamp, rows, !shift, shift),
        // A page right-clicked outside the marked ones is the page the command acts on.
        PageAction::Run(i, _) | PageAction::Structure(i, _) if !marks.is_marked(i) => *marks = Default::default(),
        _ => {}
    }
}

/// The view `def` of the pages, the page open shown whatever the work area and the page filter.
pub(super) fn page_view(session: &mut Session, plugins: &Plugins, def: openecraft_core::forms::ViewDef, env: &PagesEnv<'_>) -> Result<PageView, String> {
    let prj = &session.prj;
    let at: std::collections::HashMap<u64, usize> = prj.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let current = prj.pages.get(session.page).map(|p| openecraft_core::properties::Object::Page(p.id));
    let params = openecraft_view::ViewParams { area: env.area.as_ref(), pages: env.filter.as_deref(), current, ..Default::default() };
    let (tree, rows) = session.view(plugins, &def.name, &params)?;
    let pages = rows.rows.iter().map(|r| if let openecraft_core::properties::Object::Page(id) = r.object { at[&id] } else { usize::MAX }).collect();
    let error = rows.error.clone();
    Ok(PageView { def, tree, pages, error })
}

impl PageTree<'_> {
    /// The pages and groups of a node of the view of the pages, the groups that stand among the
    /// pages (the panel layout) at their place.
    pub(super) fn page_node(&self, ui: &mut egui::Ui, view: &PageView, node: &openecraft_view::TreeNode, probe: &mut page_dnd::Probe) -> PageAction {
        let mut action = PageAction::None;
        let mut children = node.children.iter().peekable();
        let all = PageList::of(&view.def).all;
        for (n, &row) in node.rows.iter().enumerate() {
            while let Some(c) = children.next_if(|c| c.among == Some(n)) {
                action = action.or(self.page_group(ui, view, c, probe));
            }
            let page = view.pages[row];
            action = action.or(switched_off_ui::switched_off_rows(self.prj, self.env.hide_switched_off, if all && self.env.filter.is_none() { self.off.before(page) } else { &[] }, ui));
            action = action.or(self.page_row(ui, view, page, probe));
            action = action.or(switched_off_ui::switched_off_rows(self.prj, self.env.hide_switched_off, if all && self.env.filter.is_none() { self.off.after(page) } else { &[] }, ui));
        }
        for c in children {
            action = action.or(self.page_group(ui, view, c, probe));
        }
        action
    }

    /// A group of the view of the pages: a group of the page tree, a section, the panel layout or
    /// the pages of an enclosure.
    fn page_group(&self, ui: &mut egui::Ui, view: &PageView, g: &openecraft_view::TreeNode, probe: &mut page_dnd::Probe) -> PageAction {
        use openecraft_core::forms::LevelKey;
        let prj = self.prj;
        match g.level().and_then(|l| view.def.levels.get(l)).map(|l| &l.by) {
            Some(LevelKey::Section) => self.section_node(ui, view, g, probe),
            Some(LevelKey::PanelLayout) => {
                let here = |g: &openecraft_view::TreeNode| self.env.scroll && view.holds(g, self.page);
                let first = view.first(g).and_then(|i| prj.pages.get(i)).map_or(0, |p| p.id);
                let group = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(&g.title).default_open(true).open(here(g).then_some(true)), ("panel_pages", first), |ui| {
                    let mut action = PageAction::None;
                    for panel in &g.children {
                        let enclosure: u64 = panel.id().parse().unwrap_or_default();
                        let header = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(&panel.title).default_open(true).open(here(panel).then_some(true)), ("panel_pages", first, enclosure), |ui| self.page_node(ui, view, panel, probe));
                        probe.over(header.header_response.rect);
                        header.header_response.context_menu(|ui| action = std::mem::replace(&mut action, PageAction::None).or(view.group_menu(ui, panel)));
                        action = action.or(header.body_returned.unwrap_or(PageAction::None));
                    }
                    action
                });
                probe.over(group.header_response.rect);
                let mut action = group.body_returned.unwrap_or(PageAction::None);
                group.header_response.context_menu(|ui| action = std::mem::replace(&mut action, PageAction::None).or(view.group_menu(ui, g)));
                action
            }
            by => {
                let mut action = PageAction::None;
                let header = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(&g.title).default_open(true), ("ptree", g.id()), |ui| {
                    action = self.page_node(ui, view, g, probe);
                });
                let like = view.first(g);
                if let Some(like) = like {
                    probe.group(prj, header.header_response.rect, like, g.id());
                }
                header.header_response.context_menu(|ui| {
                    action = std::mem::replace(&mut action, PageAction::None).or(view.group_menu(ui, g));
                    let named = like.filter(|_| matches!(by, Some(LevelKey::PageTree)));
                    let Some((level, id)) = named.and_then(|like| page_dnd::group_identifier(prj, like, g.id())) else { return };
                    let why = structure_bulk_ui::refusal(self.plugins, "rename_structure", self.env.view_only);
                    let button = ui.add_enabled(why.is_none(), egui::Button::new(tr("Rename in the whole project")));
                    if button.on_disabled_hover_text(why.unwrap_or_default()).clicked() {
                        action = PageAction::Rename(level, id);
                        ui.close();
                    }
                });
                action
            }
        }
    }

    /// One page of the page list; it is dragged to move it between pages or onto a
    /// section.
    fn page_row(&self, ui: &mut egui::Ui, view: &PageView, i: usize, probe: &mut page_dnd::Probe) -> PageAction {
        let pg = &self.prj.pages[i];
        let mut text = egui::text::LayoutJob::default();
        let dragged = probe.dragged == Some(page_dnd::Dragged::Page(i));
        let color = if dragged { ui.visuals().weak_text_color() } else { ui.visuals().text_color() };
        let style = egui::TextFormat { color, ..Default::default() };
        let titled = !view.def.leaf.trim().is_empty();
        let row = egui::Rect::from_min_size(ui.next_widget_position(), egui::vec2(ui.available_width(), ui.spacing().interact_size.y));
        let title = if titled && !ui.is_rect_visible(row) {
            // A format may go through all pages: read only for the rows on screen.
            String::new()
        } else if titled {
            #[cfg(test)]
            TITLED.with(|n| n.set(n.get() + 1));
            openecraft_view::object_title(self.prj, &view.def, &openecraft_core::properties::Object::Page(pg.id), false)
        } else {
            let name = if PageList::of(&view.def).by_tree { pg.name.clone() } else { self.prj.page_full_name(pg) };
            format!("{name}   {}", pg.description)
        };
        text.append(&title, 0.0, style.clone());
        if let Some((mark, color)) = remote_ui::page_lock_mark(&self.env.limits, pg.id) {
            text.append(&mark, 8.0, egui::TextFormat { color, ..style });
        }
        self.shown.borrow_mut().push(i);
        let marked = i == self.page || self.marks.is_marked(i);
        let button = egui::Button::selectable(marked, (page_icon(pg.kind), text));
        // One line whatever the title, so that a row keeps its height when it comes on screen.
        let mut r = ui.add(if titled { button.truncate() } else { button });
        if probe.enabled {
            r = r.interact(egui::Sense::drag());
            r.dnd_set_drag_payload(page_dnd::Dragged::Page(i));
            probe.page(self.prj, r.rect, i);
        }
        if i == self.page && self.env.scroll {
            r.scroll_to_me(None);
        }
        let mut action = PageAction::None;
        if let Some(why) = r.hovered().then(|| self.env.limits.read_only(pg.id)).flatten() {
            r = r.on_hover_text(why);
        }
        if r.clicked() {
            let m = ui.input(|input| input.modifiers);
            action = if m.shift || m.command { PageAction::Mark(i, m.shift) } else { PageAction::Goto(i) };
        }
        r.context_menu(|ui| action = std::mem::replace(&mut action, PageAction::None).or(page_menu(ui, self.prj, self.env, self.marks, i)));
        if r.double_clicked() {
            action = PageAction::Properties(i);
        }
        action
    }
}

/// The entries of a menu that show `pages` apart: as the only rows of the list, or as small pictures.
fn apart_menu(ui: &mut egui::Ui, pages: impl Fn() -> Vec<usize>) -> PageAction {
    let mut action = PageAction::None;
    if ui.button(tr("List only these pages")).clicked() {
        action = PageAction::ListOnly(pages());
        ui.close();
    }
    if ui.button(tr("Preview these pages")).clicked() {
        action = PageAction::Preview(pages());
        ui.close();
    }
    action
}

/// The menu of the page `i` in the page list, with `marks`; what was chosen.
pub(super) fn page_menu(ui: &mut egui::Ui, prj: &Project, env: &PagesEnv<'_>, marks: &PageMarks, i: usize) -> PageAction {
    let pg = &prj.pages[i];
    let mut action = PageAction::None;
    if ui.button(tr("Page properties…")).clicked() {
        action = PageAction::Properties(i);
        ui.close();
    }
    if ui.button(tr("Open in a new page tab")).clicked() {
        action = PageAction::Goto(i);
        ui.close();
    }
    if ui.button(tr("Edit in table…")).clicked() {
        action = PageAction::Table;
        ui.close();
    }
    action = action.or(apart_menu(ui, || marks.with(i)));
    ui.separator();
    use crate::commands::{def, Cmd};
    let copies = openecraft_core::transfer::copies(pg.kind);
    let commands = [
        (Cmd::NewSchematicPage, true),
        (Cmd::RenumberPages, true),
        (Cmd::DuplicatePage, copies),
        (Cmd::CopyPages, copies),
        (Cmd::PastePages, env.can_paste),
        (Cmd::PastePagesAdapted, env.can_paste),
        (Cmd::DeletePage, prj.pages.len() > 1 && !pg.locked && !env.limits.keeps(pg.id)),
    ];
    for (cmd, enabled) in commands {
        if ui.add_enabled(enabled, egui::Button::new(tr(def(cmd).title))).clicked() {
            action = PageAction::Run(i, cmd);
            ui.close();
        }
    }
    // Pages of the panel layout and of buildings stay in their project.
    let targets: &[_] = if copies { &env.copy_targets } else { &[] };
    if !targets.is_empty() {
        ui.menu_button(tr("Copy to project"), |ui| {
            for (n, label) in targets {
                if ui.button(label).clicked() {
                    action = PageAction::CopyTo(i, *n);
                    ui.close();
                }
            }
        });
    }
    ui.add_enabled_ui(!pg.locked && env.limits.read_only(pg.id).is_none(), |ui| {
        ui.menu_button(tr("Move to structure"), |ui| {
            if let Some(to) = page_move_ui::structure_menu(ui, prj) {
                action = PageAction::Structure(i, to);
            }
        });
    });
    if !prj.sections.is_empty() {
        ui.menu_button(tr("Move to section"), |ui| {
            let current = openecraft_core::sections::of_page(prj, i);
            for (id, title) in sections_ui::section_choices(prj) {
                if ui.add_enabled(id != current, egui::Button::new(title)).clicked() {
                    action = PageAction::Section(sections_ui::SectionAction::MovePage(i, id));
                    ui.close();
                }
            }
        });
    }
    if env.limits.shared.is_some() {
        ui.separator();
        if let Some((t, release)) = remote_ui::page_lock_menu(env.limits.shared, ui, pg.id) {
            action = PageAction::Lock(t, release);
        }
    }
    action
}

#[cfg(test)]
mod tests;
