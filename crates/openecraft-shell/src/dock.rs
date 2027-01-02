//! Docking panes of the editor: the page, the navigators, the Insert center, the
//! properties, the panel layout, the wiring assistant and every tool (reports, cables,
//! revisions, parts, …) are panes of a tile tree that the user rearranges by dragging
//! tabs (side by side, stacked, as tabs of one another). Each workspace has its own
//! tree; the trees are saved by the app and in workspaces. Tools open as floating
//! windows unless the user docked them (`Placement`). No UI code:
//! `app/dock_ui.rs` draws the panes.

use crate::workspaces::Workspace;
use openecraft_i18n::tr_const;
use egui_tiles::{Container, Linear, LinearDir, Tile, TileId, Tiles, Tree};
use serde::{Deserialize, Serialize};

/// Storage key of the panel arrangement.
pub const STORAGE_KEY: &str = "dock";

/// Tabs of the navigator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LeftTab {
    Pages,
    Devices,
    Connections,
    Cables,
    Layers,
    /// The messages of the project check.
    Check,
    Review,
    /// Functions of the project data not placed yet.
    Unplaced,
    /// PLC cards with their channels.
    Plc,
    /// Terminal strips and plugs with their terminals and pins.
    Strips,
    /// The wire harnesses with their connectors, wires, protections, fixings and parts.
    Harnesses,
}

impl LeftTab {
    pub const ALL: [LeftTab; 11] = [
        LeftTab::Pages,
        LeftTab::Devices,
        LeftTab::Connections,
        LeftTab::Cables,
        LeftTab::Layers,
        LeftTab::Check,
        LeftTab::Review,
        LeftTab::Unplaced,
        LeftTab::Plc,
        LeftTab::Strips,
        LeftTab::Harnesses,
    ];

    /// Name in saved workspaces.
    pub fn key(self) -> &'static str {
        match self {
            LeftTab::Pages => "pages",
            LeftTab::Devices => "devices",
            LeftTab::Connections => "connections",
            LeftTab::Cables => "cables",
            LeftTab::Layers => "layers",
            LeftTab::Check => "check",
            LeftTab::Review => "review",
            LeftTab::Unplaced => "unplaced",
            LeftTab::Plc => "plc",
            LeftTab::Strips => "strips",
            LeftTab::Harnesses => "harnesses",
        }
    }

    pub fn from_key(key: &str) -> Option<LeftTab> {
        LeftTab::ALL.into_iter().find(|t| t.key() == key)
    }
}

/// The tools of the editor that are panes (they were windows before).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolPane {
    /// The welcome page: new and recent projects, the examples, the tutorial and what is
    /// new; shown at the start (Settings › On startup) and when no project is open.
    Start,
    Help,
    Reports,
    MonitoredParts,
    /// Small pictures of the pages selected in the page list (roadmap F02.1).
    PagePreview,
    Tables,
    /// The bill of materials to look at and to edit.
    BillOfMaterials,
    Find,
    Cables,
    Potentials,
    ConnectionClasses,
    TerminalStrips,
    Plugs,
    PlcOverview,
    PlcHardware,
    Macros,
    Harnesses,
    FieldWiring,
    Buildings,
    /// The machining of the enclosures: machines, operations, times and programs.
    Machining,
    Revisions,
    /// The audit of the history of the project folder: who changed what, per object, page and
    /// revision (roadmap 4.12).
    History,
    Compare,
    /// What importing a file of another system into the open project would change.
    ImportPreview,
    /// The conflicts of the replay of the operation journal on opening a project folder.
    ReplayConflicts,
    /// The messages of the program since it was started (roadmap F15.5).
    SessionLog,
    ChangeRequests,
    /// The branches of the project folder (roadmap 3.12).
    Branches,
    /// The git repository of the project folder (roadmap 3.29).
    Git,
    Preplanning,
    SingleLine,
    Process,
    Electrical,
    Inspection,
    Integration,
    Languages,
    Configurator,
    ProjectTemplate,
    Projects,
    Structure,
    PageProperties,
    PropertyDatabase,
    SymbolEditor,
    /// Bulk replace symbols: the placements of a symbol throughout the project drawn with another one.
    BulkReplace,
    Forms,
    /// The library items of the project with their hashes and revisions.
    LibraryItems,
    /// The ordered standards of the project and the standard of every library item (roadmap 3.6).
    Standards,
    /// The one editor of the scheme kinds (#1126).
    Schemes,
    ReportBlocks,
    /// The report designer: report definitions of the project (roadmap 3.20).
    ReportDesigner,
    /// The working sections of the project and a designer for them (roadmap 2.39).
    WorkingSections,
    Parts,
    DataPortal,
    ProjectServer,
    Vault,
    Plugins,
    PluginCommands,
    /// The tables of the panes of the plugins (`openecraft_api::PluginPane`).
    PluginPanes,
    Assistant,
    /// The devices of the running simulation and the scenarios of the project.
    Simulation,
    /// The timing diagram of the running simulation.
    Timing,
    /// The program of the PLC of the simulation and its variables.
    PlcProgram,
    /// Lighting: the data of the room or luminaire picked in the lighting view.
    Lighting,
    /// Lighting: the rooms with the values asked for and reached.
    LightingResults,
    /// Lighting: the daylight of the rooms over the year of weather of the plot.
    LightingYear,
}

impl ToolPane {
    /// Every tool; the tests of the editor go through them too.
    pub const ALL: &[ToolPane] = &[
        ToolPane::Start,
        ToolPane::Help,
        ToolPane::Reports,
        ToolPane::MonitoredParts,
        ToolPane::PagePreview,
        ToolPane::Tables,
        ToolPane::BillOfMaterials,
        ToolPane::Find,
        ToolPane::Cables,
        ToolPane::Potentials,
        ToolPane::ConnectionClasses,
        ToolPane::TerminalStrips,
        ToolPane::Plugs,
        ToolPane::PlcOverview,
        ToolPane::PlcHardware,
        ToolPane::Macros,
        ToolPane::Harnesses,
        ToolPane::FieldWiring,
        ToolPane::Buildings,
        ToolPane::Machining,
        ToolPane::Revisions,
        ToolPane::History,
        ToolPane::Compare,
        ToolPane::ImportPreview,
        ToolPane::ReplayConflicts,
        ToolPane::SessionLog,
        ToolPane::ChangeRequests,
        ToolPane::Branches,
        ToolPane::Git,
        ToolPane::Preplanning,
        ToolPane::SingleLine,
        ToolPane::Process,
        ToolPane::Electrical,
        ToolPane::Inspection,
        ToolPane::Integration,
        ToolPane::Languages,
        ToolPane::Configurator,
        ToolPane::ProjectTemplate,
        ToolPane::Projects,
        ToolPane::Structure,
        ToolPane::PageProperties,
        ToolPane::PropertyDatabase,
        ToolPane::SymbolEditor,
        ToolPane::BulkReplace,
        ToolPane::Forms,
        ToolPane::LibraryItems,
        ToolPane::Standards,
        ToolPane::Schemes,
        ToolPane::ReportBlocks,
        ToolPane::ReportDesigner,
        ToolPane::WorkingSections,
        ToolPane::Parts,
        ToolPane::DataPortal,
        ToolPane::ProjectServer,
        ToolPane::Vault,
        ToolPane::Plugins,
        ToolPane::PluginCommands,
        ToolPane::PluginPanes,
        ToolPane::Assistant,
        ToolPane::Simulation,
        ToolPane::Timing,
        ToolPane::PlcProgram,
        ToolPane::Lighting,
        ToolPane::LightingResults,
        ToolPane::LightingYear,
    ];

    /// Narrow tools open beside the navigators and the properties; the others are wide
    /// and open as tabs beside the page.
    pub fn is_side(self) -> bool {
        matches!(self, ToolPane::Find | ToolPane::ProjectServer | ToolPane::Vault | ToolPane::Plugins | ToolPane::Assistant | ToolPane::Simulation | ToolPane::PlcProgram | ToolPane::Lighting | ToolPane::PageProperties)
    }

    /// Full-page editors with their own toolbars and properties (`SymbolEditor`, `Forms`,
    /// `ReportDesigner`): they open docked beside the page.
    pub fn is_full_page_editor(self) -> bool {
        matches!(self, ToolPane::SymbolEditor | ToolPane::Forms | ToolPane::ReportDesigner)
    }

    /// Tools open as floating windows, so that it is clear what a button opened; the
    /// welcome page (a document beside the page), reports, edit in table, the data
    /// portal, full-page editors (symbol editor, title-block / form editor, report
    /// designer), the find results, the AI assistant (beside the page it works on) and
    /// the page properties (a tab beside the properties, following the chosen page) open
    /// docked.
    pub fn floats(self) -> bool {
        !self.is_full_page_editor()
            && !matches!(
                self,
                ToolPane::Start
                    | ToolPane::Reports
                    | ToolPane::Tables
                    | ToolPane::DataPortal
                    | ToolPane::Find
                    | ToolPane::Assistant
                    | ToolPane::PageProperties
            )
    }

    /// Size of the tool's window when it opens.
    pub fn window_size(self) -> [f32; 2] {
        use ToolPane as T;
        match self {
            // The table of the entries with its last column.
            T::MonitoredParts => [880.0, 560.0],
            T::Reports | T::Tables | T::BillOfMaterials | T::PlcHardware | T::Harnesses | T::FieldWiring | T::Buildings | T::Machining | T::Compare | T::ImportPreview | T::ReplayConflicts | T::Preplanning | T::SingleLine | T::Process | T::Electrical | T::Inspection | T::Integration | T::Projects | T::SymbolEditor | T::BulkReplace | T::Forms | T::LibraryItems | T::Standards | T::Schemes | T::Parts | T::DataPortal | T::PagePreview => [960.0, 640.0],
            T::Help | T::Potentials | T::ConnectionClasses | T::Plugs | T::ProjectServer | T::Vault | T::Plugins | T::Assistant | T::Simulation | T::PlcProgram | T::Lighting => [480.0, 560.0],
            T::PageProperties => [480.0, 640.0],
            _ => [720.0, 500.0],
        }
    }
}

/// What a pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pane {
    /// The page being edited.
    Page,
    Navigator(LeftTab),
    /// The Insert center (symbols, macros, devices, unplaced functions).
    Library,
    Properties,
    Tool(ToolPane),
    /// Panel layout: enclosures, devices to place and placed devices.
    LayoutSpaces,
    /// Panel layout: the front view or the 3D view.
    LayoutView,
    /// Panel layout: the properties of the selection.
    LayoutProperties,
    /// Wiring and mounting assistant: the list of steps.
    WiringChecklist,
    /// Wiring and mounting assistant: the 3D view with the current step.
    WiringWorkbench,
    /// Lighting: the rooms of a level with the calculated light as a map.
    LightingView,
    /// The page of the project `n` (not the first one) in a window of its own; closing the
    /// window closes the project (`crate::projects`).
    Project(u32),
    /// A second page of the project, number `n` (from 1), beside the page or in a window
    /// of its own, with its own page, zoom and selection (`crate::page_views`).
    PageView(u32),
}

/// Where a pane opens when it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Left,
    Center,
    Right,
    Bottom,
}

impl Pane {
    /// Every pane (View › Panes groups them: `menu_groups`).
    pub fn all() -> Vec<Pane> {
        let mut v = vec![Pane::Page];
        v.extend(LeftTab::ALL.map(Pane::Navigator));
        v.extend([Pane::Library, Pane::Properties]);
        v.extend([Pane::LayoutSpaces, Pane::LayoutView, Pane::LayoutProperties, Pane::WiringChecklist, Pane::WiringWorkbench, Pane::LightingView]);
        v.extend(ToolPane::ALL.iter().copied().map(Pane::Tool));
        v
    }

    pub fn area(self) -> Area {
        match self {
            Pane::Navigator(LeftTab::Check) => Area::Bottom,
            Pane::Navigator(_) | Pane::LayoutSpaces | Pane::WiringChecklist => Area::Left,
            Pane::Library | Pane::Properties | Pane::LayoutProperties => Area::Right,
            Pane::Tool(t) if t.is_side() => Area::Right,
            _ => Area::Center,
        }
    }

    /// The pane is a document (the page, the layout view, a wide tool): the last one of
    /// a workspace cannot be closed.
    pub fn is_document(self) -> bool {
        self.area() == Area::Center
    }

    /// The page and the navigators have no close button on their tab: the page is never
    /// closed, the navigators are hidden from View › Panes or the pane menu.
    pub fn has_close_button(self) -> bool {
        !matches!(self, Pane::Page | Pane::Navigator(_))
    }

    /// The pane opens as a window unless the user docked it.
    pub fn floats(self) -> bool {
        matches!(self, Pane::Tool(t) if t.floats())
    }

    /// A docked full-page editor that brings its own tools and properties.
    pub fn is_full_page_editor(self) -> bool {
        matches!(self, Pane::Tool(t) if t.is_full_page_editor())
    }

    /// Whether the left side panel (Pages / navigators) belongs to this document.
    /// Wide editors and full-width tables/catalogs (Symbol editor, Forms, Edit in table,
    /// Data portal) temporarily hide the left side panel while active.
    pub fn uses_left_panel(self) -> bool {
        !matches!(
            self,
            Pane::Tool(ToolPane::SymbolEditor | ToolPane::Forms | ToolPane::Tables | ToolPane::DataPortal)
        )
    }

    /// Whether the right side panel (Insert center, properties, layout properties, …)
    /// belongs to this document. Docked center documents that do not use it temporarily
    /// hide the right side panel while active.
    pub fn uses_right_panel(self) -> bool {
        matches!(
            self,
            Pane::Page | Pane::PageView(_) | Pane::Project(_) | Pane::LayoutView | Pane::LightingView | Pane::WiringWorkbench
        )
    }

    /// The page or a second page: a page of the project in front, edited there.
    pub fn is_page(self) -> bool {
        matches!(self, Pane::Page | Pane::PageView(_))
    }

    /// The edge a side pane hides to (`Hidden`): the edge of its area. Documents stay.
    pub fn edge(self) -> Option<Edge> {
        match self.area() {
            Area::Left => Some(Edge::Left),
            Area::Right => Some(Edge::Right),
            Area::Bottom => Some(Edge::Bottom),
            Area::Center => None,
        }
    }
}

/// An edge of the dock where hidden panes keep their tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Edge {
    Left,
    Right,
    Bottom,
}

/// Panes hidden to an edge of the dock (auto hide): out of the tree, a tab on the edge
/// they sat at shows them over the dock (`Peek`) until the pointer leaves them; docked
/// again they go back where they were.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hidden(Vec<HiddenPane>);

/// A pane hidden to an edge and where it was in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HiddenPane {
    pub pane: Pane,
    pub edge: Edge,
    /// Where it goes back; `None`: where it opens (`show`).
    #[serde(default)]
    pub place: Option<Place>,
}

/// Where a hidden pane was in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// A tab beside this pane.
    Tab(Pane),
    /// Tabs of its own beside the tabs of this pane, in this direction: after them (on
    /// their right, below them) or before them.
    Beside(Pane, LinearDir, bool),
}

/// The edge of the dock a pane sits at: the outermost row it is first or last in (or
/// last in a column), otherwise the edge of its area.
pub fn edge_at(tree: &Tree<Pane>, pane: Pane) -> Option<Edge> {
    let mut id = find(tree, pane)?;
    let mut path = Vec::new();
    while let Some(parent) = tree.tiles.parent_of(id) {
        if let Some(Tile::Container(Container::Linear(l))) = tree.tiles.get(parent) {
            if let Some(i) = l.children.iter().position(|c| *c == id) {
                path.push((l.dir, i, l.children.len()));
            }
        }
        id = parent;
    }
    for (dir, i, n) in path.into_iter().rev().filter(|(_, _, n)| *n > 1) {
        match dir {
            LinearDir::Horizontal if i == 0 => return Some(Edge::Left),
            LinearDir::Horizontal if i + 1 == n => return Some(Edge::Right),
            LinearDir::Vertical if i + 1 == n => return Some(Edge::Bottom),
            _ => {}
        }
    }
    pane.edge()
}

/// The first pane of a tile.
fn first_pane(tree: &Tree<Pane>, id: TileId) -> Option<Pane> {
    match tree.tiles.get(id)? {
        Tile::Pane(p) => Some(*p),
        Tile::Container(c) => c.children_vec().into_iter().find_map(|c| first_pane(tree, c)),
    }
}

/// Where a pane is: a tab beside another pane, else beside the tiles next to its tabs.
fn place_of(tree: &Tree<Pane>, pane: Pane) -> Option<Place> {
    let id = find(tree, pane)?;
    let tabs = tree.tiles.parent_of(id)?;
    if let Some(Tile::Container(c)) = tree.tiles.get(tabs) {
        let other = c.children_vec().into_iter().filter(|c| *c != id).find_map(|c| match tree.tiles.get(c) {
            Some(Tile::Pane(p)) => Some(*p),
            _ => None,
        });
        if let Some(p) = other {
            return Some(Place::Tab(p));
        }
    }
    let parent = tree.tiles.parent_of(tabs)?;
    let Some(Tile::Container(Container::Linear(l))) = tree.tiles.get(parent) else { return None };
    let i = l.children.iter().position(|c| *c == tabs)?;
    let before = i.checked_sub(1).and_then(|j| l.children.get(j)).and_then(|c| first_pane(tree, *c));
    match before {
        Some(p) => Some(Place::Beside(p, l.dir, true)),
        None => l.children.get(i + 1).and_then(|c| first_pane(tree, *c)).map(|p| Place::Beside(p, l.dir, false)),
    }
}

/// Puts the tile `new` beside `anchor`, after it (on its right or below) or before it.
fn insert_next_to(tree: &mut Tree<Pane>, anchor: TileId, new: TileId, dir: LinearDir, after: bool) {
    let parent = tree.tiles.parent_of(anchor);
    match parent.and_then(|g| tree.tiles.get_mut(g)) {
        Some(Tile::Container(Container::Linear(l))) if l.dir == dir => {
            let i = l.children.iter().position(|c| *c == anchor).unwrap_or(l.children.len());
            l.children.insert(if after { (i + 1).min(l.children.len()) } else { i }, new);
            // The two share the room of the anchor.
            let half = l.shares[anchor] / 2.0;
            l.shares.set_share(anchor, half);
            l.shares.set_share(new, half);
        }
        _ => {
            let children = if after { vec![anchor, new] } else { vec![new, anchor] };
            let linear = tree.tiles.insert_container(Linear::new(dir, children));
            match parent.and_then(|g| tree.tiles.get_mut(g)) {
                Some(Tile::Container(g)) => {
                    let _ = g.replace_child(anchor, linear);
                }
                _ => tree.root = Some(linear),
            }
        }
    }
}

impl Hidden {
    /// Takes a pane out of the tree to the edge it sits at; `false` for a document, a
    /// pane not in the tree or one that cannot be closed.
    pub fn hide(&mut self, tree: &mut Tree<Pane>, pane: Pane) -> bool {
        let (Some(edge), Some(id)) = (edge_at(tree, pane), find(tree, pane)) else { return false };
        if pane.is_document() || !can_close(tree, pane) {
            return false;
        }
        let place = place_of(tree, pane);
        tree.remove_recursively(id);
        self.remove(pane);
        self.0.push(HiddenPane { pane, edge, place });
        true
    }

    /// Puts a hidden pane back where it was, or where it opens (`show`) when that place
    /// is gone; `false` if it was not hidden.
    pub fn restore(&mut self, tree: &mut Tree<Pane>, pane: Pane) -> bool {
        let Some(at) = self.0.iter().position(|h| h.pane == pane) else { return false };
        let place = self.0.remove(at).place;
        if find(tree, pane).is_none() {
            match place {
                Some(Place::Tab(beside)) if add_beside(tree, beside, pane) => {}
                Some(Place::Beside(beside, dir, after)) if find(tree, beside).is_some() => {
                    let anchor = find(tree, beside).map(|id| match tree.tiles.parent_of(id) {
                        Some(t) if matches!(tree.tiles.get(t), Some(Tile::Container(Container::Tabs(_)))) => t,
                        _ => id,
                    });
                    if let Some(anchor) = anchor {
                        let id = tree.tiles.insert_pane(pane);
                        let new = tree.tiles.insert_tab_tile(vec![id]);
                        insert_next_to(tree, anchor, new, dir, after);
                    }
                }
                _ => {}
            }
        }
        show(tree, pane);
        true
    }

    /// Forgets a hidden pane (closed from View › Panes).
    pub fn remove(&mut self, pane: Pane) -> bool {
        let before = self.0.len();
        self.0.retain(|h| h.pane != pane);
        self.0.len() != before
    }

    pub fn contains(&self, pane: Pane) -> bool {
        self.0.iter().any(|h| h.pane == pane)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The hidden panes of an edge, in the order they were hidden.
    pub fn on(&self, edge: Edge) -> Vec<Pane> {
        self.0.iter().filter(|h| h.edge == edge).map(|h| h.pane).collect()
    }

    /// The edge a pane is hidden to.
    pub fn edge_of(&self, pane: Pane) -> Option<Edge> {
        self.0.iter().find(|h| h.pane == pane).map(|h| h.edge)
    }

    /// The pane hidden last.
    pub fn last(&self) -> Option<Pane> {
        self.0.last().map(|h| h.pane)
    }

    pub fn panes(&self) -> impl Iterator<Item = Pane> + '_ {
        self.0.iter().map(|h| h.pane)
    }

    /// Drops the panes that are in `tree` again (an arrangement restored).
    pub fn tidy(&mut self, tree: &Tree<Pane>) {
        self.0.retain(|h| find(tree, h.pane).is_none());
    }
}

/// The hidden pane shown over the dock. Hovering its edge tab shows it until the pointer
/// has left the tab and the pane for `Peek::DELAY` seconds; a click on the tab, a click
/// into the pane or a command (`open`) keeps it until a click elsewhere or Escape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Peek {
    pane: Option<Pane>,
    pinned: bool,
    away: Option<f64>,
    /// The tab clicked to hide its pane: hovering it shows the pane again only after
    /// the pointer left it.
    shut: Option<Pane>,
    /// A pane started to show: it goes above the windows once (`take_raise`).
    raise: bool,
}

/// What the pointer did in a frame, for `Peek::frame`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PeekInput {
    /// The hidden pane whose edge tab is hovered.
    pub tab: Option<Pane>,
    /// The hidden pane whose edge tab was clicked.
    pub clicked: Option<Pane>,
    /// The pointer is over the pane shown.
    pub inside: bool,
    /// A button was pressed (not on an edge tab).
    pub pressed: bool,
    /// The pane must stay (a menu is open, a button held since an earlier frame).
    pub busy: bool,
    /// Seconds.
    pub now: f64,
}

impl Peek {
    pub const DELAY: f64 = 0.4;

    pub fn pane(&self) -> Option<Pane> {
        self.pane
    }

    /// Shows a hidden pane until a click elsewhere or Escape.
    pub fn open(&mut self, pane: Pane) {
        *self = Peek { pane: Some(pane), pinned: true, away: None, shut: None, raise: true };
    }

    pub fn close(&mut self) {
        *self = Peek::default();
    }

    /// `true` once after a pane started to show (opened, hovered, clicked): it goes
    /// above the windows then, and windows opened from it later come above it.
    pub fn take_raise(&mut self) -> bool {
        std::mem::take(&mut self.raise)
    }

    /// Follows the pointer; `true` while the pane waits to hide (repaint to see it go).
    pub fn frame(&mut self, input: PeekInput) -> bool {
        if let Some(p) = input.clicked {
            if self.pane == Some(p) && self.pinned {
                self.close();
                self.shut = Some(p);
            } else {
                self.open(p);
            }
            return false;
        }
        if input.tab != self.shut {
            self.shut = None;
        }
        if let Some(p) = input.tab.filter(|p| self.shut != Some(*p)) {
            if self.pane != Some(p) {
                *self = Peek { pane: Some(p), pinned: false, away: None, shut: None, raise: true };
            }
            self.away = None;
            return false;
        }
        if self.pane.is_none() {
            return false;
        }
        if input.inside || input.busy {
            self.pinned |= input.inside && input.pressed;
            self.away = None;
            return false;
        }
        if input.pressed {
            self.close();
            return false;
        }
        if self.pinned {
            return false;
        }
        let since = *self.away.get_or_insert(input.now);
        if input.now - since >= Peek::DELAY {
            self.close();
            return false;
        }
        true
    }
}

/// The sections of View › Panes (title, panes): every pane is in one of them, so the menu
/// stays short; the tools are grouped like their ribbon tabs.
pub fn menu_groups() -> Vec<(&'static str, Vec<Pane>)> {
    use ToolPane as T;
    let tools = |t: &[ToolPane]| t.iter().map(|t| Pane::Tool(*t)).collect::<Vec<_>>();
    vec![
        (tr_const!("Navigators"), LeftTab::ALL.map(Pane::Navigator).to_vec()),
        (tr_const!("Page, Insert center and properties"), vec![Pane::Page, Pane::Library, Pane::Properties, Pane::Tool(T::PageProperties), Pane::Tool(T::PagePreview), Pane::Tool(T::Find)]),
        (tr_const!("Panel layout"), vec![Pane::LayoutSpaces, Pane::LayoutView, Pane::LayoutProperties, Pane::Tool(T::Buildings), Pane::Tool(T::Machining)]),
        (tr_const!("Wiring and mounting"), vec![Pane::WiringChecklist, Pane::WiringWorkbench]),
        (tr_const!("Lighting"), vec![Pane::LightingView, Pane::Tool(T::Lighting), Pane::Tool(T::LightingResults), Pane::Tool(T::LightingYear)]),
        (tr_const!("Devices"), tools(&[T::TerminalStrips, T::Plugs, T::PlcOverview, T::PlcHardware, T::Structure, T::WorkingSections, T::Preplanning, T::SingleLine])),
        (tr_const!("Connections"), tools(&[T::Cables, T::Potentials, T::ConnectionClasses, T::Harnesses, T::FieldWiring])),
        (
            tr_const!("Project data"),
            tools(&[T::Reports, T::MonitoredParts, T::BillOfMaterials, T::ReportBlocks, T::ReportDesigner, T::Tables, T::ImportPreview, T::Languages, T::Configurator, T::ProjectTemplate, T::Projects]),
        ),
        (tr_const!("Revisions"), tools(&[T::Revisions, T::History, T::Compare, T::ChangeRequests, T::Branches, T::Git])),
        (tr_const!("Tools"), tools(&[T::SessionLog, T::ReplayConflicts, T::Assistant, T::Electrical, T::Simulation, T::Timing, T::PlcProgram, T::Inspection, T::Process, T::Integration, T::ProjectServer, T::Vault])),
        (tr_const!("Master data"), tools(&[T::SymbolEditor, T::BulkReplace, T::Forms, T::LibraryItems, T::Standards, T::Schemes, T::Macros, T::Parts, T::DataPortal, T::PropertyDatabase])),
        (tr_const!("Plugins"), tools(&[T::PluginCommands, T::PluginPanes, T::Plugins])),
        (tr_const!("Help"), tools(&[T::Start, T::Help])),
    ]
}

/// Where panes open that are not in the workspace: as a window or docked. Panes follow
/// `Pane::floats` until the user floats or docks one (pane menu › Float, Dock).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placement {
    docked: Vec<Pane>,
    floated: Vec<Pane>,
}

impl Placement {
    pub fn floats(&self, pane: Pane) -> bool {
        if self.docked.contains(&pane) {
            false
        } else {
            self.floated.contains(&pane) || pane.floats()
        }
    }

    /// Remembers that the user floated (`true`) or docked a pane.
    pub fn set(&mut self, pane: Pane, floats: bool) {
        self.docked.retain(|p| *p != pane);
        self.floated.retain(|p| *p != pane);
        if floats != pane.floats() {
            if floats { &mut self.floated } else { &mut self.docked }.push(pane);
        }
    }
}

/// What a workspace keeps besides its tree: where its panes open, which of them float
/// as windows and the windows of its own with panes (`crate::pane_windows`). Floating
/// panes and windows belong to their workspace and are hidden in the others.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Side {
    pub placement: Placement,
    #[serde(skip)]
    pub floating: Vec<Pane>,
    pub windows: crate::pane_windows::PaneWindows,
    /// Panes hidden to an edge.
    pub hidden: Hidden,
}

/// The `Side` of every workspace not shown (workspace key → side).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sides(Vec<(String, Side)>);

impl Sides {
    /// Switching from workspace `from` to `to`: `current` (the side of `from`) is kept
    /// and becomes the side of `to`.
    pub fn switch(&mut self, from: Workspace, to: Workspace, current: &mut Side) {
        let old = std::mem::take(current);
        self.0.retain(|(k, _)| k != from.key());
        self.0.push((from.key().to_string(), old));
        if let Some(i) = self.0.iter().position(|(k, _)| k == to.key()) {
            *current = self.0.remove(i).1;
        }
    }

    /// The panes in the windows of the workspaces not shown.
    pub fn window_panes(&self) -> Vec<Pane> {
        self.0.iter().flat_map(|(_, s)| s.windows.panes()).collect()
    }
}

fn tabs(tiles: &mut Tiles<Pane>, panes: &[Pane]) -> TileId {
    let ids: Vec<TileId> = panes.iter().map(|p| tiles.insert_pane(*p)).collect();
    tiles.insert_tab_tile(ids)
}

fn linear(tiles: &mut Tiles<Pane>, dir: LinearDir, children: &[(TileId, f32)]) -> TileId {
    let mut l = Linear::new(dir, children.iter().map(|c| c.0).collect());
    for (id, share) in children {
        l.shares.set_share(*id, *share);
    }
    tiles.insert_container(l)
}

const NAVIGATORS: [Pane; 9] = [
    Pane::Navigator(LeftTab::Pages),
    Pane::Navigator(LeftTab::Devices),
    Pane::Navigator(LeftTab::Connections),
    Pane::Navigator(LeftTab::Cables),
    Pane::Navigator(LeftTab::Strips),
    Pane::Navigator(LeftTab::Plc),
    Pane::Navigator(LeftTab::Unplaced),
    Pane::Navigator(LeftTab::Layers),
    Pane::Navigator(LeftTab::Review),
];

/// The arrangement of a workspace before any change.
pub fn default_tree_for(workspace: Workspace) -> Tree<Pane> {
    let mut tiles = Tiles::default();
    let root = match workspace {
        Workspace::Schematic => {
            let nav = tabs(&mut tiles, &NAVIGATORS);
            let page = tabs(&mut tiles, &[Pane::Page]);
            let messages = tabs(&mut tiles, &[Pane::Navigator(LeftTab::Check)]);
            let center = linear(&mut tiles, LinearDir::Vertical, &[(page, 4.0), (messages, 1.0)]);
            let library = tabs(&mut tiles, &[Pane::Library]);
            let props = tabs(&mut tiles, &[Pane::Properties]);
            let side = linear(&mut tiles, LinearDir::Vertical, &[(library, 1.3), (props, 1.0)]);
            linear(&mut tiles, LinearDir::Horizontal, &[(nav, 320.0), (center, 820.0), (side, 300.0)])
        }
        Workspace::Panel => {
            let nav = tabs(&mut tiles, &[Pane::LayoutSpaces, Pane::Navigator(LeftTab::Devices)]);
            let view = tabs(&mut tiles, &[Pane::LayoutView, Pane::Page]);
            // The layout checks (cabinets outside a room, collisions, …) stay in sight.
            let messages = tabs(&mut tiles, &[Pane::Navigator(LeftTab::Check)]);
            let center = linear(&mut tiles, LinearDir::Vertical, &[(view, 4.0), (messages, 1.0)]);
            let props = tabs(&mut tiles, &[Pane::LayoutProperties]);
            linear(&mut tiles, LinearDir::Horizontal, &[(nav, 250.0), (center, 900.0), (props, 300.0)])
        }
        Workspace::Wiring | Workspace::Mounting => {
            let list = tabs(&mut tiles, &[Pane::WiringChecklist]);
            let bench = tabs(&mut tiles, &[Pane::WiringWorkbench]);
            linear(&mut tiles, LinearDir::Horizontal, &[(list, 380.0), (bench, 1000.0)])
        }
        Workspace::Review => {
            let nav = tabs(&mut tiles, &[Pane::Navigator(LeftTab::Review), Pane::Navigator(LeftTab::Pages), Pane::Navigator(LeftTab::Check)]);
            let page = tabs(&mut tiles, &[Pane::Page, Pane::Tool(ToolPane::Revisions), Pane::Tool(ToolPane::ChangeRequests)]);
            let props = tabs(&mut tiles, &[Pane::Properties]);
            linear(&mut tiles, LinearDir::Horizontal, &[(nav, 300.0), (page, 900.0), (props, 280.0)])
        }
        Workspace::Preplanning => {
            let nav = tabs(&mut tiles, &[Pane::Navigator(LeftTab::Pages), Pane::Navigator(LeftTab::Devices)]);
            let page = tabs(&mut tiles, &[Pane::Tool(ToolPane::Preplanning), Pane::Tool(ToolPane::SingleLine), Pane::Page]);
            let props = tabs(&mut tiles, &[Pane::Properties]);
            linear(&mut tiles, LinearDir::Horizontal, &[(nav, 230.0), (page, 950.0), (props, 280.0)])
        }
        Workspace::Simulation => {
            let nav = tabs(&mut tiles, &[Pane::Navigator(LeftTab::Pages), Pane::Navigator(LeftTab::Devices)]);
            let page = tabs(&mut tiles, &[Pane::Page]);
            let timing = tabs(&mut tiles, &[Pane::Tool(ToolPane::Timing)]);
            let center = linear(&mut tiles, LinearDir::Vertical, &[(page, 3.0), (timing, 1.0)]);
            let control = tabs(&mut tiles, &[Pane::Tool(ToolPane::Simulation), Pane::Tool(ToolPane::PlcProgram)]);
            linear(&mut tiles, LinearDir::Horizontal, &[(nav, 230.0), (center, 910.0), (control, 340.0)])
        }
        Workspace::Lighting => {
            // Luminaires are placed in the layout space, a tab beside the lighting view.
            let nav = tabs(&mut tiles, &[Pane::LayoutSpaces, Pane::Navigator(LeftTab::Devices)]);
            let view = tabs(&mut tiles, &[Pane::LightingView, Pane::LayoutView]);
            let results = tabs(&mut tiles, &[Pane::Tool(ToolPane::LightingResults), Pane::Navigator(LeftTab::Check)]);
            let center = linear(&mut tiles, LinearDir::Vertical, &[(view, 4.0), (results, 1.0)]);
            let data = tabs(&mut tiles, &[Pane::Tool(ToolPane::Lighting)]);
            linear(&mut tiles, LinearDir::Horizontal, &[(nav, 250.0), (center, 900.0), (data, 320.0)])
        }
    };
    Tree::new(egui::Id::unique(("dock", workspace.key())), root, tiles)
}

/// The document a workspace is for, shown when it is chosen: the first one of its
/// default arrangement (the page, the panel layout, the workbench, …).
pub fn main_document(workspace: Workspace) -> Pane {
    panes(&default_tree_for(workspace)).into_iter().find(|p| p.is_document()).unwrap_or(Pane::Page)
}

/// Puts a workspace back to its default: the arrangement before any change, no floating
/// panes, every pane opening where it opens by default.
pub fn reset(workspace: Workspace, tree: &mut Tree<Pane>, side: &mut Side) {
    *tree = default_tree_for(workspace);
    *side = Side::default();
}

/// The arrangement of the schematic workspace before any change.
#[cfg(test)]
pub fn default_tree() -> Tree<Pane> {
    default_tree_for(Workspace::Schematic)
}

/// The tile of a pane, if it is in the tree.
pub fn find(tree: &Tree<Pane>, pane: Pane) -> Option<TileId> {
    tree.tiles.find_pane(&pane)
}

/// The panes of the tree in their order.
pub fn panes(tree: &Tree<Pane>) -> Vec<Pane> {
    let mut out = Vec::new();
    let mut open: Vec<TileId> = tree.root().into_iter().collect();
    while let Some(id) = open.pop() {
        match tree.tiles.get(id) {
            Some(Tile::Pane(p)) => out.push(*p),
            Some(Tile::Container(c)) => open.extend(c.children_vec().into_iter().rev()),
            None => {}
        }
    }
    out
}

/// The panes that are shown (active tabs), in their order.
pub fn visible(tree: &Tree<Pane>) -> Vec<Pane> {
    let active = tree.active_tiles();
    panes(tree).into_iter().filter(|p| find(tree, *p).is_some_and(|id| active.contains(&id))).collect()
}

/// The document worked in after the user switched tabs: `current` while it is shown,
/// otherwise the first shown document (the page for a tree without one).
pub fn shown_document(tree: &Tree<Pane>, current: Pane) -> Pane {
    let shown = visible(tree);
    if shown.contains(&current) {
        return current;
    }
    shown.into_iter().find(|p| p.is_document()).unwrap_or(current)
}

/// The tab container a pane of `area` joins: the parent of a pane of the same area.
fn container_for(tree: &Tree<Pane>, pane: Pane) -> Option<TileId> {
    let area = pane.area();
    let order: Vec<Pane> = panes(tree);
    // Prefer a pane of the same kind (navigator beside navigator, tool beside the page);
    // the page properties go beside the properties.
    let beside = (pane == Pane::Tool(ToolPane::PageProperties)).then_some(Pane::Properties);
    let candidates = beside
        .iter()
        .chain(order.iter().filter(|p| p.area() == area))
        .chain(order.iter().filter(|p| area == Area::Bottom && p.area() == Area::Center))
        .chain(order.iter().filter(|p| area == Area::Left && p.area() == Area::Center));
    for p in candidates {
        let Some(id) = find(tree, *p) else { continue };
        if let Some(parent) = tree.tiles.parent_of(id) {
            if matches!(tree.tiles.get(parent), Some(Tile::Container(Container::Tabs(_)))) {
                return Some(parent);
            }
        }
    }
    None
}

/// Per-document overrides of which side panels hide automatically while that document is
/// active (`Edge::Left` / `Edge::Right`). Only entries that differ from the built-in
/// defaults (`Pane::uses_left_panel`, `Pane::uses_right_panel`) are stored.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelAutoHide {
    hide_left: Vec<Pane>,
    show_left: Vec<Pane>,
    hide_right: Vec<Pane>,
    show_right: Vec<Pane>,
}

impl PanelAutoHide {
    /// Whether `edge` hides automatically while `pane` is the active document.
    pub fn hides(&self, pane: Pane, edge: Edge) -> bool {
        match edge {
            Edge::Left => {
                if self.hide_left.contains(&pane) {
                    true
                } else if self.show_left.contains(&pane) {
                    false
                } else {
                    !pane.uses_left_panel()
                }
            }
            Edge::Right => {
                if self.hide_right.contains(&pane) {
                    true
                } else if self.show_right.contains(&pane) {
                    false
                } else {
                    !pane.uses_right_panel()
                }
            }
            Edge::Bottom => false,
        }
    }

    /// Sets whether `edge` hides automatically while `pane` is active.
    pub fn set(&mut self, pane: Pane, edge: Edge, hide: bool) {
        let (hides, shows, default_hide) = match edge {
            Edge::Left => (&mut self.hide_left, &mut self.show_left, !pane.uses_left_panel()),
            Edge::Right => (&mut self.hide_right, &mut self.show_right, !pane.uses_right_panel()),
            Edge::Bottom => return,
        };
        hides.retain(|p| *p != pane);
        shows.retain(|p| *p != pane);
        if hide != default_hide {
            if hide { hides } else { shows }.push(pane);
        }
    }
}

/// Per-edge visibility state combining manual toggles and document-driven auto-hiding.
#[derive(Clone, Debug, Default, PartialEq)]
struct EdgeState {
    manual: bool,
    auto: bool,
    auto_override: bool,
    hidden: Vec<TileId>,
}

impl EdgeState {
    fn wants_hidden(&self) -> bool {
        self.manual || (self.auto && !self.auto_override)
    }

    fn apply(&mut self, tree: &mut Tree<Pane>, edge: Edge) -> bool {
        let mut changed = false;
        if self.wants_hidden() {
            for id in edge_tiles(tree, edge) {
                if tree.is_visible(id) {
                    tree.set_visible(id, false);
                    changed = true;
                }
                if !self.hidden.contains(&id) {
                    self.hidden.push(id);
                }
            }
        } else {
            for id in self.hidden.drain(..) {
                if tree.tiles.get(id).is_some() && !tree.is_visible(id) {
                    tree.set_visible(id, true);
                    changed = true;
                }
            }
            for id in edge_tiles(tree, edge) {
                if !tree.is_visible(id) {
                    tree.set_visible(id, true);
                    changed = true;
                }
            }
        }
        changed
    }
}

/// Manages side-panel visibility across the left, right and bottom edges:
/// - docked documents that do not use the left or the right panel ([`Pane::uses_left_panel`],
///   [`Pane::uses_right_panel`]) auto-hide it while active, unless the user chose otherwise
///   ([`PanelAutoHide`]);
/// - manual toggles (`ToggleLeftPanel`, `ToggleBottomPanel`, `ToggleRightPanel`) work
///   independently and can override auto-hiding for the current visit, always preserving
///   exact `Linear` shares in the tile tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SidePanels {
    left: EdgeState,
    right: EdgeState,
    bottom: EdgeState,
    last_docs: Vec<Pane>,
}

fn contains_document(tree: &Tree<Pane>, tile_id: TileId) -> bool {
    let mut stack = vec![tile_id];
    while let Some(id) = stack.pop() {
        match tree.tiles.get(id) {
            Some(Tile::Pane(p)) if p.is_document() => return true,
            Some(Tile::Container(c)) => stack.extend(c.children_vec()),
            _ => {}
        }
    }
    false
}

/// The non-document side subtrees on `edge` relative to the document area of `tree`.
pub fn edge_tiles(tree: &Tree<Pane>, edge: Edge) -> Vec<TileId> {
    let mut out = Vec::new();
    for pane in panes(tree).into_iter().filter(|p| p.is_document()) {
        let Some(mut cur) = find(tree, pane) else { continue };
        while let Some(parent) = tree.tiles.parent_of(cur) {
            if let Some(Tile::Container(Container::Linear(l))) = tree.tiles.get(parent) {
                if let Some(idx) = l.children.iter().position(|&c| c == cur) {
                    let slice = match (edge, l.dir) {
                        (Edge::Left, LinearDir::Horizontal) => &l.children[..idx],
                        (Edge::Right, LinearDir::Horizontal) => &l.children[idx + 1..],
                        (Edge::Bottom, LinearDir::Vertical) => &l.children[idx + 1..],
                        _ => &[],
                    };
                    for &sibling in slice {
                        if !contains_document(tree, sibling) && !out.contains(&sibling) {
                            out.push(sibling);
                        }
                    }
                }
            }
            cur = parent;
        }
    }
    out
}

fn reveal_ancestors(tree: &mut Tree<Pane>, mut id: TileId) -> Vec<TileId> {
    let mut revealed = Vec::new();
    loop {
        if !tree.is_visible(id) {
            tree.set_visible(id, true);
            revealed.push(id);
        }
        let Some(parent) = tree.tiles.parent_of(id) else { break };
        id = parent;
    }
    revealed
}

impl SidePanels {
    fn edge(&self, edge: Edge) -> &EdgeState {
        match edge {
            Edge::Left => &self.left,
            Edge::Right => &self.right,
            Edge::Bottom => &self.bottom,
        }
    }

    fn edge_mut(&mut self, edge: Edge) -> &mut EdgeState {
        match edge {
            Edge::Left => &mut self.left,
            Edge::Right => &mut self.right,
            Edge::Bottom => &mut self.bottom,
        }
    }

    /// Whether `tree` has any side panel on `edge`.
    pub fn has_edge(&self, tree: &Tree<Pane>, edge: Edge) -> bool {
        !edge_tiles(tree, edge).is_empty()
    }

    /// Whether the side panel on `edge` is currently shown (`false` when absent or hidden).
    pub fn is_edge_visible(&self, tree: &Tree<Pane>, edge: Edge) -> bool {
        let tiles = edge_tiles(tree, edge);
        !tiles.is_empty() && tiles.iter().any(|&id| tree.is_visible(id))
    }

    /// Whether the user manually hid `edge`.
    pub fn is_manually_hidden(&self, edge: Edge) -> bool {
        self.edge(edge).manual
    }

    /// Synchronizes side-panel visibility with the currently visible documents and user
    /// auto-hide preferences. Returns `true` when any tile's visibility changed.
    pub fn sync(&mut self, tree: &mut Tree<Pane>, prefs: &PanelAutoHide) -> bool {
        let docs: Vec<Pane> = visible(tree).into_iter().filter(|p| p.is_document()).collect();
        let docs_changed = docs != self.last_docs;
        self.last_docs = docs.clone();
        let hide_left = !docs.is_empty() && docs.iter().all(|p| prefs.hides(*p, Edge::Left));
        let hide_right = !docs.is_empty() && docs.iter().all(|p| prefs.hides(*p, Edge::Right));
        let mut changed = false;
        for (edge, want_auto) in [(Edge::Left, hide_left), (Edge::Right, hide_right), (Edge::Bottom, false)] {
            let st = self.edge_mut(edge);
            if docs_changed || st.auto != want_auto {
                st.auto = want_auto;
                st.auto_override = false;
            }
            changed |= st.apply(tree, edge);
        }
        changed
    }

    /// Clears a manual hide on `edge` (used when the user explicitly unchecks auto-hide
    /// in the active pane's menu so the panel reappears immediately).
    pub fn clear_manual(&mut self, edge: Edge) {
        let st = self.edge_mut(edge);
        st.manual = false;
        st.auto_override = false;
    }

    /// Toggles the visibility of `edge`, preserving shares and cooperating with auto-hide.
    pub fn toggle(&mut self, tree: &mut Tree<Pane>, edge: Edge) -> bool {
        if !self.has_edge(tree, edge) {
            return false;
        }
        let currently_visible = self.is_edge_visible(tree, edge);
        let st = self.edge_mut(edge);
        if currently_visible {
            if st.auto && st.auto_override {
                st.auto_override = false;
            } else {
                st.manual = true;
            }
        } else {
            st.manual = false;
            if st.auto {
                st.auto_override = true;
            }
        }
        st.apply(tree, edge)
    }

    /// Restores every tile hidden by [`Self`] and clears all manual/auto state (for
    /// workspace switches, layout resets and layout loads).
    pub fn restore(&mut self, tree: &mut Tree<Pane>) {
        for edge in [Edge::Left, Edge::Right, Edge::Bottom] {
            let st = self.edge_mut(edge);
            for id in st.hidden.drain(..) {
                if tree.tiles.get(id).is_some() {
                    tree.set_visible(id, true);
                }
            }
            st.manual = false;
            st.auto = false;
            st.auto_override = false;
        }
        self.last_docs.clear();
    }

    /// Keeps an explicitly shown side pane visible without fighting back.
    pub fn reveal_pane(&mut self, tree: &mut Tree<Pane>, pane: Pane) {
        let Some(id) = find(tree, pane) else { return };
        let mut chain = vec![id];
        let mut cur = id;
        while let Some(parent) = tree.tiles.parent_of(cur) {
            chain.push(parent);
            cur = parent;
        }
        let _ = reveal_ancestors(tree, id);
        for edge in [Edge::Left, Edge::Right, Edge::Bottom] {
            let on_edge = edge_tiles(tree, edge);
            let hits = chain.iter().any(|c| on_edge.contains(c) || self.edge(edge).hidden.contains(c));
            if hits {
                let st = self.edge_mut(edge);
                st.manual = false;
                if st.auto {
                    st.auto_override = true;
                }
                let _ = st.apply(tree, edge);
            }
        }
    }
}

/// Shows a pane: makes it the active tab where it is, or adds it as a tab of the area it
/// belongs to (navigators on the left, tools beside the page, …) if it was closed.
pub fn show(tree: &mut Tree<Pane>, pane: Pane) {
    if find(tree, pane).is_none() {
        let parent = container_for(tree, pane);
        let id = tree.tiles.insert_pane(pane);
        match parent {
            Some(parent) => {
                if let Some(Tile::Container(c)) = tree.tiles.get_mut(parent) {
                    c.add_child(id);
                }
            }
            None => {
                let tabs = tree.tiles.insert_tab_tile(vec![id]);
                let root = match tree.root() {
                    Some(old) if pane.area() == Area::Right => tree.tiles.insert_horizontal_tile(vec![old, tabs]),
                    Some(old) if pane.area() == Area::Bottom => tree.tiles.insert_vertical_tile(vec![old, tabs]),
                    Some(old) => tree.tiles.insert_horizontal_tile(vec![tabs, old]),
                    None => tabs,
                };
                tree.root = Some(root);
            }
        }
    }
    if let Some(id) = find(tree, pane) {
        let _ = reveal_ancestors(tree, id);
    }
    tree.make_active(|_, tile| matches!(tile, Tile::Pane(p) if *p == pane));
}

/// The panes the pane menu's Add pane offers, in the sections of `menu_groups` (empty
/// sections left out): every pane but the page that is neither among `tiles` (the tree
/// drawn, which is not in the app's dock while it is drawn) nor `shown` elsewhere.
pub fn closed_groups(tiles: &Tiles<Pane>, shown: impl Fn(Pane) -> bool) -> Vec<(&'static str, Vec<Pane>)> {
    menu_groups()
        .into_iter()
        .map(|(title, panes)| (title, panes.into_iter().filter(|p| *p != Pane::Page && tiles.find_pane(p).is_none() && !shown(*p)).collect::<Vec<_>>()))
        .filter(|(_, panes)| !panes.is_empty())
        .collect()
}

/// Adds a closed pane as a tab of the tabs `anchor` is one of, and makes it active
/// (the pane menu's Add New). `false` if `pane` is open already or `anchor` is not in
/// a tab bar of the tree.
pub fn add_beside(tree: &mut Tree<Pane>, anchor: Pane, pane: Pane) -> bool {
    if find(tree, pane).is_some() {
        return false;
    }
    let Some(parent) = find(tree, anchor).and_then(|id| tree.tiles.parent_of(id)) else { return false };
    if !matches!(tree.tiles.get(parent), Some(Tile::Container(Container::Tabs(_)))) {
        return false;
    }
    let id = tree.tiles.insert_pane(pane);
    if let Some(Tile::Container(c)) = tree.tiles.get_mut(parent) {
        c.add_child(id);
    }
    tree.make_active(|_, tile| matches!(tile, Tile::Pane(p) if *p == pane));
    true
}

/// Closes a pane; the page and the last document of a tree stay.
pub fn close(tree: &mut Tree<Pane>, pane: Pane) {
    if !can_close(tree, pane) {
        return;
    }
    if let Some(id) = find(tree, pane) {
        tree.remove_recursively(id);
    }
}

/// A pane can be closed unless it is the page or the only document left.
pub fn can_close(tree: &Tree<Pane>, pane: Pane) -> bool {
    pane != Pane::Page && (!pane.is_document() || panes(tree).iter().filter(|p| p.is_document()).count() > 1)
}

/// Puts a pane beside the tabs it is one of: on their right (`Horizontal`) or below
/// them (`Vertical`), so that two documents are seen side by side. `false` if it is
/// not in the tree or the only tab there.
pub fn split(tree: &mut Tree<Pane>, pane: Pane, dir: LinearDir) -> bool {
    let Some(id) = find(tree, pane) else { return false };
    let Some(parent) = tree.tiles.parent_of(id) else { return false };
    let Some(Tile::Container(c)) = tree.tiles.get_mut(parent) else { return false };
    if !matches!(c, Container::Tabs(_)) || c.num_children() < 2 {
        return false;
    }
    c.remove_child(id);
    if let Container::Tabs(t) = c {
        if t.active == Some(id) || t.active.is_none() {
            t.active = t.children.first().copied();
        }
    }
    let new = tree.tiles.insert_tab_tile(vec![id]);
    insert_next_to(tree, parent, new, dir, true);
    tree.make_active(|_, tile| matches!(tile, Tile::Pane(p) if *p == pane));
    true
}

/// Opens a closed pane beside `anchor`: on its right (`Horizontal`) or below it, so that
/// both are seen (a second page beside the page). `false` if `pane` is open already or
/// `anchor` is not in a tab bar of the tree.
pub fn split_beside(tree: &mut Tree<Pane>, anchor: Pane, pane: Pane, dir: LinearDir) -> bool {
    add_beside(tree, anchor, pane) && split(tree, pane, dir)
}

/// Shows two panes side by side, `right` on the right of `left` when they were tabs of
/// one another; both are the active tabs afterwards.
pub fn side_by_side(tree: &mut Tree<Pane>, left: Pane, right: Pane) {
    show(tree, left);
    show(tree, right);
    let parent = |tree: &Tree<Pane>, p| find(tree, p).and_then(|id| tree.tiles.parent_of(id));
    if parent(tree, left) == parent(tree, right) {
        split(tree, right, LinearDir::Horizontal);
    }
    for p in [left, right] {
        tree.make_active(|_, tile| matches!(tile, Tile::Pane(q) if *q == p));
    }
}

/// The navigator tab shown first: the active one of the navigators on the left.
pub fn active_tab(tree: &Tree<Pane>) -> Option<LeftTab> {
    let active = tree.active_tiles();
    LeftTab::ALL.into_iter().filter(|t| Pane::Navigator(*t).area() == Area::Left).find(|t| find(tree, Pane::Navigator(*t)).is_some_and(|id| active.contains(&id)))
}

/// Every open pane in the order the cycle key (`Ctrl+F6`) visits them: the panes of the
/// main window's tree (the tabs behind others too), the floating panes, the panes of the
/// windows of their own and the panes hidden to an edge.
pub fn cycle_order(main: &Tree<Pane>, floating: &[Pane], windows: &crate::pane_windows::PaneWindows, hidden: &Hidden) -> Vec<Pane> {
    let mut out: Vec<Pane> = Vec::new();
    for p in panes(main).into_iter().chain(floating.iter().copied()).chain(windows.panes()).chain(hidden.panes()) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// The pane after `current` in `order` (`forward`) or before it, round; the first (last)
/// one when `current` is not in it.
pub fn step(order: &[Pane], current: Option<Pane>, forward: bool) -> Option<Pane> {
    let n = order.len();
    let at = current.and_then(|c| order.iter().position(|p| *p == c));
    let next = match at {
        Some(at) if forward => (at + 1) % n,
        Some(at) => (at + n - 1) % n,
        None if forward => 0,
        None => n.checked_sub(1)?,
    };
    order.get(next).copied()
}

/// The tab group of a pane: the tiles of the nearest tabs with two tabs at least that
/// hold it, and the one of them it is in.
fn group_of(tree: &Tree<Pane>, pane: Pane) -> Option<(Vec<TileId>, usize)> {
    let mut id = find(tree, pane)?;
    while let Some(parent) = tree.tiles.parent_of(id) {
        if let Some(Tile::Container(Container::Tabs(t))) = tree.tiles.get(parent) {
            if t.children.len() > 1 {
                let at = t.children.iter().position(|c| *c == id)?;
                return Some((t.children.clone(), at));
            }
        }
        id = parent;
    }
    None
}

/// The pane `Ctrl+PageDown` (`forward`) or `Ctrl+PageUp` switches to: the next tab of the
/// tab group of `pane`, round; `None` for a pane alone in its tabs.
pub fn next_tab(tree: &Tree<Pane>, pane: Pane, forward: bool) -> Option<Pane> {
    let (tabs, at) = group_of(tree, pane)?;
    let n = tabs.len();
    first_pane(tree, tabs[if forward { (at + 1) % n } else { (at + n - 1) % n }])
}

/// A marker of the cross shown over the tabs under the pointer while a pane is dragged
/// (docking aid): dropped on a side marker the pane docks beside those tabs, on the
/// centre one it becomes one of their tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

impl Marker {
    pub const ALL: [Marker; 5] = [Marker::Left, Marker::Right, Marker::Top, Marker::Bottom, Marker::Center];

    /// The direction a pane docks in and whether after the tabs (on their right, below
    /// them); `None` for the centre (a tab).
    pub fn side(self) -> Option<(LinearDir, bool)> {
        match self {
            Marker::Left => Some((LinearDir::Horizontal, false)),
            Marker::Right => Some((LinearDir::Horizontal, true)),
            Marker::Top => Some((LinearDir::Vertical, false)),
            Marker::Bottom => Some((LinearDir::Vertical, true)),
            Marker::Center => None,
        }
    }
}

/// Size of a marker of the cross in points.
pub const MARKER_SIZE: f32 = 28.0;
/// Room between the markers of the cross.
const MARKER_GAP: f32 = 4.0;

/// The markers of the cross over the tabs in `rect`, in its middle; none when the tabs
/// are smaller than the cross.
pub fn markers(rect: egui::Rect) -> Vec<(Marker, egui::Rect)> {
    let step = MARKER_SIZE + MARKER_GAP;
    let span = 3.0 * MARKER_SIZE + 2.0 * MARKER_GAP;
    if rect.width() < span || rect.height() < span {
        return Vec::new();
    }
    let c = rect.center();
    Marker::ALL
        .into_iter()
        .map(|m| {
            let (dx, dy) = match m {
                Marker::Left => (-1.0, 0.0),
                Marker::Right => (1.0, 0.0),
                Marker::Top => (0.0, -1.0),
                Marker::Bottom => (0.0, 1.0),
                Marker::Center => (0.0, 0.0),
            };
            (m, egui::Rect::from_center_size(c + egui::vec2(dx * step, dy * step), egui::Vec2::splat(MARKER_SIZE)))
        })
        .collect()
}

/// The marker of the cross over `rect` at `pos`.
pub fn marker_at(rect: egui::Rect, pos: egui::Pos2) -> Option<Marker> {
    markers(rect).into_iter().find(|(_, r)| r.contains(pos)).map(|(m, _)| m)
}

/// The room of `rect` a pane dropped on `marker` takes: a half for a side, all of it as a
/// tab.
pub fn marker_preview(rect: egui::Rect, marker: Marker) -> egui::Rect {
    match marker {
        Marker::Left => rect.split_left_right_at_fraction(0.5).0,
        Marker::Right => rect.split_left_right_at_fraction(0.5).1,
        Marker::Top => rect.split_top_bottom_at_fraction(0.5).0,
        Marker::Bottom => rect.split_top_bottom_at_fraction(0.5).1,
        Marker::Center => rect,
    }
}

/// Whether the tile `id` is `outer` or lies inside it.
fn is_within(tree: &Tree<Pane>, mut id: TileId, outer: TileId) -> bool {
    loop {
        if id == outer {
            return true;
        }
        match tree.tiles.parent_of(id) {
            Some(p) => id = p,
            None => return false,
        }
    }
}

/// The tabs the dragged tile can dock at with the cross under `pos`: the innermost tabs
/// laid out there, neither within the dragged tile nor holding it alone.
pub fn drop_target(tree: &Tree<Pane>, dragged: TileId, pos: egui::Pos2) -> Option<TileId> {
    tree.tiles
        .iter()
        .filter_map(|(id, tile)| match tile {
            Tile::Container(Container::Tabs(t)) if t.children != [dragged] && !is_within(tree, *id, dragged) => tree.tiles.rect(*id).filter(|r| r.contains(pos)).map(|r| (*id, r)),
            _ => None,
        })
        .min_by(|a, b| a.1.area().total_cmp(&b.1.area()))
        .map(|(id, _)| id)
}

/// Docks the dragged tile at the tabs `target` by the marker it was dropped on: beside
/// them in tabs of its own, or as their tab (made active). `false` if it cannot go there.
pub fn dock_at(tree: &mut Tree<Pane>, dragged: TileId, target: TileId, marker: Marker) -> bool {
    match tree.tiles.get(target) {
        Some(Tile::Container(Container::Tabs(t))) if t.children != [dragged] => {}
        _ => return false,
    }
    if is_within(tree, target, dragged) {
        return false;
    }
    let Some(parent) = tree.tiles.parent_of(dragged) else { return false };
    if let Some(Tile::Container(c)) = tree.tiles.get_mut(parent) {
        c.remove_child(dragged);
        if let Container::Tabs(t) = c {
            if t.active == Some(dragged) {
                t.active = t.children.first().copied();
            }
        }
    }
    match marker.side() {
        None => {
            if let Some(Tile::Container(Container::Tabs(t))) = tree.tiles.get_mut(target) {
                t.add_child(dragged);
                t.set_active(dragged);
            }
        }
        Some((dir, after)) => {
            let new = match tree.tiles.get(dragged) {
                Some(Tile::Container(Container::Tabs(_))) => dragged,
                _ => tree.tiles.insert_tab_tile(vec![dragged]),
            };
            insert_next_to(tree, target, new, dir, after);
        }
    }
    true
}

/// A tab label of at most `max` characters, cut with an ellipsis.
pub fn truncate_label(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

pub fn to_json(tree: &Tree<Pane>) -> String {
    let mut tree = tree.clone();
    for id in tree.tiles.tile_ids().collect::<Vec<_>>() {
        tree.set_visible(id, true);
    }
    serde_json::to_string(&tree).unwrap_or_default()
}

/// A saved arrangement; `None` if it cannot be read, is empty or has a pane twice.
pub fn from_json(text: &str) -> Option<Tree<Pane>> {
    let mut tree: Tree<Pane> = serde_json::from_str(text).ok()?;
    let root = tree.root()?;
    tree.tiles.get(root)?;
    for id in tree.tiles.tile_ids().collect::<Vec<_>>() {
        tree.set_visible(id, true);
    }
    let all: Vec<Pane> = tree.tiles.tiles().filter_map(|t| if let Tile::Pane(p) = t { Some(*p) } else { None }).collect();
    let unique = all.iter().all(|p| all.iter().filter(|q| *q == p).count() == 1);
    (unique && all.iter().any(|p| p.is_document())).then_some(tree)
}

#[cfg(test)]
mod tests;
