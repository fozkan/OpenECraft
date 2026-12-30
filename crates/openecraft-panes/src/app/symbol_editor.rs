//! Symbol editor: user symbols of the project (graphics, connection points,
//! function), copies of built-in symbols and symbol library files.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit;
use openecraft_ui::row_menu::{self, Offered};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::editor::{EguiDraw, Palette};
use openecraft_core::dxf::DxfStyle;
use openecraft_core::geom::{p, P, R, GRID};
use openecraft_core::grips::symbol as symbol_grips;
use openecraft_core::letter_codes;
use openecraft_core::parts;
use openecraft_core::model::SymbolInst;
use openecraft_core::model::Project;
use openecraft_core::properties::{self, ObjectClass};
use openecraft_core::render::{self, Draw, Ink, VAnchor};
use openecraft_core::symbols::{self, Anchor, BlockAlign, BlockRow, FieldKind, Func, PictureSource, PlcPoint, Prim, PropertyBlock};
use openecraft_core::symbol_inputs::Definition;
use openecraft_core::symlib::{self, Hit, SymbolLibrary, UserPin, UserSymbol, DRAW_SNAP};
use crate::handles::{Handle, Handles, Turn};
use crate::io::{FileSet, Purpose};
use super::remote_ui::kept;
use super::replace_symbol::Outside;
use crate::session::Session;
use openecraft_core::collab::ReadOnly;
use openecraft_canvas::grid::Grid;
use openecraft_canvas::text_host::{Screen, TextHost};
use openecraft_core::text_fields::{self, Format, TextField};
use egui::{pos2, vec2, Key, PointerButton, Pos2, RichText, Sense, Stroke};
use crate::insert_center::{builtin_symbol_tree, CatalogNode, Entry, InsertCenter};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

mod attrs;
pub mod io_points;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SymTool {
    #[default]
    Select,
    Line,
    Polyline,
    Polygon,
    Arc,
    HalfCircle,
    Rect,
    Circle,
    Text,
    Pin,
    TagField,
    LabelField,
    AttributeBlock,
    PartPicture,
    /// The texts of the symbol with frames, to place, turn and format them
    /// (`openecraft_canvas::text_host`).
    TextMode,
}

impl SymTool {
    /// A graphic with the attributes of those the tool draws with the pen.
    fn draws(self) -> Option<Prim> {
        match self {
            SymTool::Line | SymTool::Arc | SymTool::HalfCircle => Some(Prim::Line { a: P::default(), b: P::default(), dashed: Default::default(), color: None, width: 0.0 }),
            SymTool::Polyline | SymTool::Polygon | SymTool::Rect | SymTool::Circle => Some(Prim::Circle { c: P::default(), r: 1.0, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() }),
            _ => None,
        }
    }

    /// The tools in the groups of the toolbar: icon, name and hint.
    pub const GROUPS: [&[(SymTool, Icon, &'static str, &'static str)]; 4] = [
        &[
            (SymTool::Select, Icon::Select, tr_const!("Select"), tr_const!("Select and drag elements; the grips of the selected one change its size, its round handle turns it; Del deletes")),
            (SymTool::TextMode, Icon::TextMode, tr_const!("Text mode"), tr_const!("Shows the texts of the symbol to place, turn and format them (Shift+T); Esc ends")),
        ],
        &[
            (SymTool::Line, Icon::Line, tr_const!("Line"), tr_const!("Click start and end point")),
            (SymTool::Polyline, Icon::Polyline, tr_const!("Polyline"), tr_const!("Click the corner points; double click, Enter or right click ends the line, a click on its first point closes it")),
            (SymTool::Polygon, Icon::Polygon, tr_const!("Polygon"), tr_const!("Click the corner points; double click, Enter, right click or a click on its first point closes the polygon")),
            (SymTool::Arc, Icon::Arc, tr_const!("Arc"), tr_const!("Click start and end point, then a point on the arc")),
            (SymTool::HalfCircle, Icon::HalfCircle, tr_const!("Semicircle"), tr_const!("Click both ends of the diameter, then the side of the semicircle")),
            (SymTool::Rect, Icon::Rect, tr_const!("Rectangle"), tr_const!("Click two corners")),
            (SymTool::Circle, Icon::Circle, tr_const!("Circle"), tr_const!("Click centre, then a point on the circle")),
        ],
        &[
            (SymTool::Text, Icon::Text, tr_const!("Text"), tr_const!("Click to place the text from the field below")),
            (SymTool::TagField, Icon::Marking, tr_const!("Tag field"), tr_const!("Position of the device tag (instead of the tag block)")),
            (SymTool::LabelField, Icon::LabelField, tr_const!("Label field"), tr_const!("Position of the label (terminal number, address …)")),
            (SymTool::AttributeBlock, Icon::Properties, tr_const!("Attribute block"), tr_const!("Click to place an attribute block with flowing property rows")),
        ],
        &[
            (SymTool::Pin, Icon::ConnectionPoint, tr_const!("Connection point"), tr_const!("Click on the 4 mm grid")),
            (SymTool::PartPicture, Icon::Image, tr_const!("Part picture"), tr_const!("Click two corners of the area the picture of the device's part fills")),
        ],
    ];
}

pub struct SymbolEditor {
    pub open: bool,
    /// Key of the edited symbol.
    pub sel: Option<String>,
    pub tool: SymTool,
    /// The outline and fill of what the drawing tools make.
    pub pen: attrs::Pen,
    pub start: Option<P>,
    /// The points clicked so far of a polyline, an arc or a semicircle.
    pub points: Vec<P>,
    pub hit: Option<Hit>,
    /// The pins and graphics selected together (a window or shift-click); the element dragged
    /// moves them all. Empty: the one at `hit` is selected.
    pub group: Vec<Hit>,
    /// The window being dragged out on empty canvas: where it started and where the pointer is.
    pub window: Option<(P, P)>,
    /// Whether graphics and connection points snap to their grid (the check box of the tool bar).
    pub snap: bool,
    /// The elements last copied (pins and graphics), pasted with Ctrl+V or the context menu.
    pub clip: Option<UserSymbol>,
    /// Pointer position of the running drag (symbol coordinates, snapped).
    pub drag: Option<P>,
    /// The grip of the selected element being dragged and the grid point it was last
    /// dragged to.
    pub grip: Option<(symbol_grips::Grab, Option<P>)>,
    /// The selected element being turned.
    pub turning: Option<(symbol_grips::Turning, Turn)>,
    /// Text mode (the tool [`SymTool::TextMode`]).
    pub texts: openecraft_canvas::text_host::TextMode,
    pub text: String,
    /// The part picture (symbol key, graphic index) the fallback image being chosen is for.
    pub picture_target: Option<(String, usize)>,
    /// A drawing or picture waiting for its size and the answer whether it is imported as a new symbol or appended to
    /// the open one.
    pub drawing_ask: Option<DrawingAsk>,
    /// The symbol (key) with pictures waiting for the answer how its DXF drawing holds them.
    pub export_ask: Option<String>,
    /// The symbol (key) to export as an SVG drawing, asked whether with the grid.
    pub svg_ask: Option<String>,
    /// The symbol (row and key) parts of the project name, asked whether to delete it.
    pub delete_ask: Option<(usize, String)>,
    /// Pixels per millimetre.
    pub zoom: f32,
    /// Where the symbol origin lies from the middle of the canvas, in pixels.
    pub pan: egui::Vec2,
    /// Where the canvas was drawn last: the room the symbol list, the properties, the tools and the
    /// hint leave (`CANVAS` at the origin before the first frame).
    pub view: egui::Rect,
    /// Where the symbol list was drawn last.
    pub list: egui::Rect,
    /// Where the properties column was drawn last.
    pub props: egui::Rect,
    /// The selected symbol is fitted to the canvas when it is drawn next (its size is known then).
    pub fit_pending: bool,
    /// The search of the built-in symbols to copy (*Copy built-in…*).
    pub copy_query: String,
    /// The tree [`Self::copy_tree`] built last, with the search and the language it was built for.
    copy_cache: Option<(String, openecraft_i18n::Lang, Arc<Vec<CatalogNode>>)>,
    /// Which symbols the list shows.
    pub filter: UsageFilter,
    /// The quick filter of the list: the words its rows must match, as in the Insert center. It finds a symbol for the
    /// moment: emptied when the pane was not shown ([`Self::shown`]).
    pub list_query: String,
    /// The frame the pane was drawn last.
    shown_frame: Option<u64>,
    /// The placements of every symbol ([`symlib::usage_counts`]) at a generation of the project
    /// (`Prj::generation`, which changes with every change, also another project opened): counted again when it
    /// changes, not in every frame.
    pub usage: Option<(u64, std::sync::Arc<std::collections::HashMap<String, usize>>)>,
    /// The choices of *Export as shipped symbol…*.
    pub ship: ShipForm,
    /// The values of its inputs the symbol is shown with (none: its defaults).
    pub preview: symlib::inputs::Values,
    /// The number of I/O points and their distance the texts of one are repeated with.
    pub io_repeat: io_points::Repeat,
}

/// A drawing (DXF, DWG, SVG) or picture read to be imported into the symbol editor.
pub struct DrawingAsk {
    /// Name of the new symbol: the file name without its extension.
    pub name: String,
    /// The open symbol (key), when it has objects the drawing can be appended to.
    pub open: Option<String>,
    pub parts: Box<openecraft_core::dxf_geometry::SymbolParts>,
    /// The step of a new symbol (`import_dxf_symbol`, `create_symbol_from_image`).
    pub command: &'static str,
    /// Width and height at the scale 1, in mm.
    pub size: P,
    pub scale: f32,
}

impl DrawingAsk {
    pub fn new(name: &str, open: Option<String>, parts: openecraft_core::dxf_geometry::SymbolParts, command: &'static str) -> Self {
        DrawingAsk { name: name.to_string(), open, size: parts.size(), parts: Box::new(parts), command, scale: 1.0 }
    }

    /// The parts at the scale chosen.
    pub fn scaled(self) -> Box<openecraft_core::dxf_geometry::SymbolParts> {
        let mut parts = self.parts;
        if self.scale != 1.0 {
            parts.scale(self.scale);
        }
        parts
    }

    /// The scale, and the width and height it gives; each follows the others.
    pub fn size_rows(&mut self, ui: &mut egui::Ui) {
        // A picture has no size of its own the scale could be to.
        drawing_size_rows(ui, self.size, &mut self.scale, self.command == "import_dxf_symbol");
    }
}

const SCALES: std::ops::RangeInclusive<f32> = 0.0001..=10_000.0;

/// The scale (if `scaled`) of a drawing of `size` mm and the width and height it gives; each follows the others.
pub fn drawing_size_rows(ui: &mut egui::Ui, size: P, scale: &mut f32, scaled: bool) {
    egui::Grid::new("drawing_ask_size").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        if scaled {
            ui.label(tr("Scale"));
            ui.add(egui::DragValue::new(scale).range(SCALES).clamp_existing_to_range(false).speed(0.01).max_decimals(4));
            ui.end_row();
        }
        for (label, size) in [(tr("Width"), size.x), (tr("Height"), size.y)] {
            if size < 1e-3 {
                continue;
            }
            ui.label(label);
            let mut now = size * *scale;
            if ui.add(egui::DragValue::new(&mut now).range(0.01..=10_000.0).clamp_existing_to_range(false).speed(0.5).max_decimals(2).suffix(" mm")).changed() {
                *scale = (now / size).clamp(*SCALES.start(), *SCALES.end());
            }
            ui.end_row();
        }
    });
}

/// How *Export as shipped symbol…* saves a symbol of the project as a shipped symbol file (roadmap 3.32):
/// `symlib::shipped_symbol` and `openecraft_core::storage::library::shipped_symbol_file`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShipForm {
    /// The standard whose folder the file goes to.
    pub standard: &'static str,
    /// The key of the shipped symbol (empty: the default of the key in the project).
    pub key: String,
    /// The category of the Insert center (none: not chosen yet).
    pub category: Option<symbols::Category>,
    /// The function kind (none: its own, else that of the built-in symbol it copies).
    pub function_kind: Option<openecraft_core::parts::FnKind>,
    /// The symbol the key was typed for.
    pub symbol: String,
}

impl Default for ShipForm {
    fn default() -> Self {
        ShipForm { standard: "general", key: String::new(), category: None, function_kind: None, symbol: String::new() }
    }
}

impl ShipForm {
    /// The standards a symbol is saved to.
    pub const STANDARDS: [&'static str; 4] = ["iec", "nfpa", "ch", "general"];
}

/// *Export as shipped symbol…* of the symbol `key`: the standard, the key, the category and the function kind of the file; whether *Export…*
/// was clicked. It stays open while its choices are made; the key typed is forgotten when another symbol is selected.
pub fn ship_menu(ui: &mut egui::Ui, form: &mut ShipForm, key: &str) -> bool {
    if form.symbol != key {
        form.symbol = key.to_string();
        form.key.clear();
    }
    let mut save = false;
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(tr("Export as shipped symbol…")).config(config).ui(ui, |ui| {
        ui.label(tr("Standard"));
        ui.horizontal(|ui| {
            for standard in ShipForm::STANDARDS {
                ui.selectable_value(&mut form.standard, standard, standard);
            }
        });
        ui.label(tr("Key"));
        ui.add(egui::TextEdit::singleline(&mut form.key).hint_text(symlib::shipped_key_of(key)));
        ui.label(tr("Category"));
        egui::ScrollArea::vertical().id_salt("symed_ship_category").max_height(160.0).show(ui, |ui| {
            for category in symbols::Category::ALL {
                ui.selectable_value(&mut form.category, Some(category), category.title());
            }
        });
        ui.label(tr("Function template"));
        egui::ScrollArea::vertical().id_salt("symed_ship_kind").max_height(160.0).show(ui, |ui| {
            ui.selectable_value(&mut form.function_kind, None, tr("That of the symbol"));
            for kind in openecraft_core::parts::FnKind::ALL {
                ui.selectable_value(&mut form.function_kind, Some(kind), tr(kind.title()));
            }
        });
        ui.weak(tr_fmt!("The file for crates/openecraft-model/library/{}/symbol/ of the source code", form.standard));
        if ui.add_enabled(form.category.is_some(), egui::Button::new(tr("Export…"))).clicked() {
            save = true;
            ui.close();
        }
    });
    save
}

/// Which symbols the list of the symbol editor shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UsageFilter {
    #[default]
    All,
    /// Placed at least once.
    Used,
    /// In the project, placed nowhere.
    Unused,
}

impl UsageFilter {
    pub const ALL: [(UsageFilter, &'static str); 3] = [(UsageFilter::All, tr_const!("All")), (UsageFilter::Used, tr_const!("Used")), (UsageFilter::Unused, tr_const!("Unused"))];

    pub fn shows(self, count: usize) -> bool {
        match self {
            UsageFilter::All => true,
            UsageFilter::Used => count > 0,
            UsageFilter::Unused => count == 0,
        }
    }
}

/// A symbol of the list of the symbol editor.
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub key: String,
    pub name: String,
    /// Placements on the pages.
    pub count: usize,
    /// A built-in symbol: read only, copied to be edited.
    pub builtin: bool,
    /// The built-in symbol this one is a copy of (empty: none).
    pub based_on: String,
    /// No longer offered for new placements.
    pub retired: bool,
}

/// The groups of the list of the symbol editor with the symbols `filter` shows and the words of `query` match (name,
/// key, library and the built-in symbol a copy is based on, as the Insert center matches): the project's symbols by
/// library (sorted by library, in the order of the project), then the built-in symbols the pages use, by name. A
/// built-in symbol is only listed while it is placed: the project does not hold it.
pub fn list_groups(prj: &Project, counts: &std::collections::HashMap<String, usize>, filter: UsageFilter, query: &str) -> Vec<(String, Vec<ListRow>)> {
    let count = |key: &str| counts.get(key).copied().unwrap_or(0);
    let center = InsertCenter { query: query.to_string(), ..Default::default() };
    let searching = !query.trim().is_empty();
    let shows = |r: &ListRow, library: &str| {
        let base = builtin_def(&r.based_on).map(|d| (d.name, tr(d.name))).unwrap_or_default();
        !searching || center.matches(&[&r.name, &r.key, library, &r.based_on, base.0, base.1])
    };
    // One pass over the symbols of the project, whatever their number: grouped by library, in the order of the project.
    let mut by_lib: std::collections::BTreeMap<&str, Vec<ListRow>> = std::collections::BTreeMap::new();
    for u in prj.symbols.iter() {
        let rows = by_lib.entry(u.library.as_str()).or_default();
        if filter.shows(count(&u.key)) {
            let r = ListRow { key: u.key.clone(), name: u.name.clone(), count: count(&u.key), builtin: false, based_on: u.based_on.clone(), retired: u.retired };
            if shows(&r, &u.library) {
                rows.push(r);
            }
        }
    }
    let mut groups: Vec<(String, Vec<ListRow>)> =
        by_lib.into_iter().map(|(lib, rows)| (if lib.is_empty() { "(no library)".to_string() } else { lib.to_string() }, rows)).collect();
    if filter != UsageFilter::Unused {
        let own: std::collections::HashSet<&str> = prj.symbols.iter().map(|u| u.key.as_str()).collect();
        let mut builtin: Vec<ListRow> = counts
            .iter()
            .filter(|(key, n)| **n > 0 && !own.contains(key.as_str()))
            .filter_map(|(key, n)| builtin_def(key).map(|d| ListRow { key: key.clone(), name: tr(d.name).to_string(), count: *n, builtin: true, based_on: String::new(), retired: false }))
            .filter(|r| shows(r, builtin_def(&r.key).map_or("", |d| d.name)))
            .collect();
        builtin.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.key.cmp(&b.key)));
        groups.push((tr("Built-in symbols").to_string(), builtin));
    }
    groups.retain(|(_, rows)| !rows.is_empty());
    groups
}

impl Default for SymbolEditor {
    fn default() -> Self {
        SymbolEditor { open: false, sel: None, tool: SymTool::Select, pen: Default::default(), start: None, points: Vec::new(), hit: None, group: Vec::new(), window: None, clip: None, snap: true, drag: None, grip: None, turning: None, texts: Default::default(), text: "Text".into(), picture_target: None, drawing_ask: None, export_ask: None, svg_ask: None, delete_ask: None, zoom: 12.0, pan: egui::Vec2::ZERO, view: egui::Rect::from_min_size(egui::Pos2::ZERO, CANVAS), list: egui::Rect::NOTHING, props: egui::Rect::NOTHING, fit_pending: false, copy_query: String::new(), copy_cache: None, filter: UsageFilter::All, list_query: String::new(), shown_frame: None, usage: None, ship: ShipForm::default(), preview: Default::default(), io_repeat: Default::default() }
    }
}

/// A node of the built-in symbols in *Copy built-in…*, as the Insert center shows it: the nodes
/// below it, then its symbols, each with the path of nodes and its number as its tooltip. Returns
/// the symbol clicked.
pub fn copy_node(ui: &mut egui::Ui, node: &CatalogNode, path: &[&str], searching: bool) -> Option<&'static symbols::SymbolDef> {
    let mut path = path.to_vec();
    path.push(&node.title);
    let mut picked = None;
    egui::CollapsingHeader::new(format!("{} ({})", node.title, node.count))
        .id_salt(("symed_copy", &node.prefix))
        .default_open(false)
        .open(searching.then_some(true))
        .show(ui, |ui| {
            for child in &node.children {
                picked = picked.or(copy_node(ui, child, &path, searching));
            }
            for (number, entry) in &node.items {
                let Entry::Symbol(key) = entry else { continue };
                let Some(def) = builtin_def(key) else { continue };
                let number = number.as_ref().map(ToString::to_string).unwrap_or_default();
                let tip = path.iter().copied().chain([number.as_str()]).collect::<Vec<_>>().join(" › ");
                if ui.button(tr(def.name)).on_hover_text(tip).clicked() {
                    picked = Some(def);
                }
            }
        });
    picked
}

/// The built-in symbol `key`, found through an index built once (`symbols::builtin` searches the
/// whole library, too slow for every row of an open tree in every frame).
pub fn builtin_def(key: &str) -> Option<&'static symbols::SymbolDef> {
    static INDEX: OnceLock<HashMap<&'static str, &'static symbols::SymbolDef>> = OnceLock::new();
    // Reversed: the first symbol of a key wins, as in `symbols::builtin`.
    INDEX.get_or_init(|| symbols::library().iter().rev().map(|d| (d.key, d)).collect()).get(key).copied()
}

/// Size of the drawing canvas in pixels before it has been drawn.
pub const CANVAS: egui::Vec2 = vec2(400.0, 340.0);

/// The size of the canvas in the room `available` leaves, `reserve` pixels of height kept for what
/// stands below it: all of it (never more, so that it does not cover the properties in a narrow pane).
pub fn canvas_size(available: egui::Vec2, reserve: f32) -> egui::Vec2 {
    vec2(available.x, available.y - reserve).max(egui::Vec2::splat(1.0))
}

/// The width range of the properties column and the width it starts with, in pixels.
pub const PROPS_WIDTH: (f32, f32, f32) = (200.0, 270.0, 600.0);

/// The width of the symbol list.
pub const LIST_WIDTH: f32 = 180.0;
/// The least width the canvas keeps before the properties take more.
const CANVAS_USABLE: f32 = 120.0;

/// The widest the properties column becomes in a pane `available` pixels wide: what the symbol list and
/// a usable canvas leave, but not less than its own least width.
pub fn props_max(available: f32, spacing: f32) -> f32 {
    let (min, _, max) = PROPS_WIDTH;
    (available - LIST_WIDTH - 2.0 * spacing - CANVAS_USABLE).clamp(min, max)
}

impl SymbolEditor {
    /// Whether the panel shows elements or a drawing tool; otherwise it shows the symbol.
    pub fn shows_elements(&self) -> bool {
        self.tool.draws().is_some() || !moved(self).is_empty()
    }

    /// The pane is drawn in `frame`: after a frame without it (closed, hidden behind another tab) the quick filter of
    /// the list starts empty again and a name not taken over ([`NameDraft`]) is dropped, the name being what it was.
    pub fn shown(&mut self, ctx: &egui::Context, frame: u64) {
        if self.shown_frame.is_some_and(|last| frame > last + 1) {
            self.list_query.clear();
            ctx.data_mut(|d| d.remove_by_type::<NameDraft>());
        }
        self.shown_frame = Some(frame);
    }

    /// The built-in symbols the search of *Copy built-in…* finds, in the tree of the Insert center
    /// ([`builtin_symbol_tree`]); built again only when the search or the language changes, not
    /// in every frame the menu is open.
    pub fn copy_tree(&mut self) -> Arc<Vec<CatalogNode>> {
        let lang = openecraft_i18n::lang();
        if let Some((query, built, tree)) = &self.copy_cache {
            if *query == self.copy_query && *built == lang {
                return tree.clone();
            }
        }
        let center = InsertCenter { query: self.copy_query.clone(), ..Default::default() };
        let tree = Arc::new(builtin_symbol_tree(&center, &[], &Default::default()));
        self.copy_cache = Some((self.copy_query.clone(), lang, tree.clone()));
        tree
    }

    /// Zooms and pans the canvas so that the symbol `u` fills most of it.
    pub fn fit(&mut self, u: &UserSymbol) {
        let b = symbols::bounds_of(&u.prims, u.pins.iter().map(|pin| pin.pos));
        let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
        let view = self.view.size();
        self.zoom = (view.x * 0.8 / w.max(1.0)).min(view.y * 0.8 / h.max(1.0)).clamp(3.0, 60.0);
        self.pan = -vec2(b.min.x + b.max.x, b.min.y + b.max.y) * 0.5 * self.zoom;
    }

    /// True while a drag is running (the symbol is registered when it ends).
    pub fn busy(&self) -> bool {
        self.drag.is_some() || self.grip.is_some() || self.turning.is_some() || self.texts.dragging()
    }

    /// Shows the symbol `key` (none: no symbol); another symbol than the one shown starts without a selection.
    pub fn show_symbol(&mut self, key: Option<String>) {
        if self.sel != key {
            self.preview.clear();
            self.points.clear();
            self.hit = None;
            self.group.clear();
        }
        self.sel = key;
    }

    /// Drops the selected elements `u` no longer has (an undo or another program took them away).
    pub fn keep_valid(&mut self, u: &UserSymbol) {
        self.group.retain(|h| match *h {
            Hit::Pin(i) => i < u.pins.len(),
            Hit::Prim(i) => i < u.prims.len(),
        });
        if self.hit.is_some_and(|h| matches!(h, Hit::Pin(i) if i >= u.pins.len()) || matches!(h, Hit::Prim(i) if i >= u.prims.len())) {
            self.hit = None;
        }
    }

    pub fn stop_drag(&mut self) {
        self.drag = None;
        self.window = None;
        self.grip = None;
        self.turning = None;
    }

    /// The selected graphic element.
    pub fn selected(&self, u: &UserSymbol) -> Option<usize> {
        match self.hit {
            Some(Hit::Prim(i)) if i < u.prims.len() => Some(i),
            _ => None,
        }
    }

    /// `q` snapped to `step`, or as it is with snapping off.
    pub fn snapped(&self, q: P, step: f32) -> P {
        if self.snap { symlib::snap(q, step) } else { q }
    }

    pub fn set_tool(&mut self, t: SymTool) {
        if t == SymTool::TextMode && self.tool != t {
            self.texts = Default::default();
            self.hit = None;
            self.group.clear();
        }
        self.tool = t;
        self.start = None;
        self.points.clear();
    }

    /// Esc or a right click: drops what is being drawn, else the tool.
    fn cancel(&mut self) {
        if self.start.is_some() || !self.points.is_empty() {
            self.start = None;
            self.points.clear();
        } else {
            self.set_tool(SymTool::Select);
        }
    }

    /// A click at `q` (the pointer itself at `ptr`) with the tool for a polyline, an arc or a semicircle.
    pub fn add_point(&mut self, u: &mut UserSymbol, q: P, ptr: P) {
        match (self.tool, self.points.as_slice()) {
            (SymTool::Polyline | SymTool::Polygon, [first, _, _, ..]) if first.same(q) => self.finish_polyline(u, true),
            (SymTool::Arc | SymTool::HalfCircle, &[a, b]) => {
                // Points on one line give no arc: the next click tries again.
                if let Some(pts) = self.arc(a, b, q, ptr) {
                    self.points.clear();
                    self.add_line(u, pts, false);
                }
            }
            (_, points) if points.last().is_some_and(|last| last.same(q)) => {}
            _ => self.points.push(q),
        }
    }

    /// The points of the arc or semicircle from `a` to `b` the pointer is at.
    fn arc(&self, a: P, b: P, q: P, ptr: P) -> Option<Vec<P>> {
        if self.tool == SymTool::Arc { symbol_grips::arc_through(a, q, b) } else { symbol_grips::half_circle(a, ptr, b) }
    }

    /// Ends the polyline being drawn, a polygon always closed: with two points it is a line, with one there is none.
    pub fn finish_polyline(&mut self, u: &mut UserSymbol, closed: bool) {
        let pts = std::mem::take(&mut self.points);
        if pts.len() > 1 {
            self.add_line(u, pts, closed || self.tool == SymTool::Polygon);
        }
    }

    fn add_line(&mut self, u: &mut UserSymbol, pts: Vec<P>, closed: bool) {
        u.prims.push(self.pen.draw(match pts[..] {
            [a, b] => Prim::Line { a, b, dashed: Default::default(), color: None, width: 0.0 },
            _ => Prim::Poly { pts, closed, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
        }));
        self.hit = Some(Hit::Prim(u.prims.len() - 1));
    }
}

/// A change of the symbol library, collected while the pane is drawn and run afterwards ([`run_step`]).
/// The symbol of a step is addressed by its row and key: a list that changed meanwhile refuses the step.
pub enum Step {
    /// Adds a copy of the symbol named "(copy)".
    Copy { index: usize, key: String },
    /// Removes the symbol, which no page uses.
    Remove { index: usize, key: String },
    /// Makes the bitmap the fallback image of the part picture `prim` of the symbol.
    PartPicture { key: String, prim: usize, file: openecraft_core::document::Document },
    /// Adds a new symbol, as the step `command` (`new_user_symbol`, `copy_builtin_symbol`, `create_symbol_from_image`).
    Add { command: &'static str, symbol: Box<UserSymbol> },
    /// Changes the inputs of the symbol and the conditions of its elements, for all its placements.
    Inputs { key: String, change: Definition },
    /// Copies the built-in symbol `key` into the project, named `name`, and draws every placement of it with the copy,
    /// so that a change of the copy shows on all of them (`edit_builtin_symbol`, `ops::copy_symbol_for_all`).
    /// Placements on the pages `held` (ids: locked by other users of a shared project, or kept by working sections:
    /// `outside`) are left as they are, as those on released pages.
    EditBuiltin { key: String, name: String, held: std::collections::BTreeSet<u64>, outside: Option<Outside> },
    /// Appends the graphics, connection points and bridges of a drawing to the symbol `key` (`import_dxf_symbol_append`).
    Append { key: String, parts: Box<openecraft_core::dxf_geometry::SymbolParts> },
}

fn gone() -> String {
    tr("The symbol is no longer in the library").to_string()
}

/// The symbol at `index` with `key`, else the error of a stale target.
fn symbol_at<'a>(prj: &'a Project, index: usize, key: &str) -> Result<&'a UserSymbol, String> {
    prj.symbols.get(index).filter(|u| u.key == key).ok_or_else(gone)
}

/// Runs `step` as one undo step (`copy_user_symbol`, `remove_user_symbol`, `set_part_picture`, `edit_builtin_symbol`,
/// an `Add` as its `command`), an edit still open committed first; a refused step changes nothing and says why.
/// Gives the key of the symbol the pane shows afterwards (none after a removal) and a message to show, if any.
pub fn run_step(session: &mut crate::session::Session, step: Step) -> Result<(Option<String>, Option<String>), String> {
    let mut shown = None;
    let mut told = None;
    match step {
        Step::Copy { index, key } => super::edit_copy(session, "copy_user_symbol", |prj| {
            let mut copy = symbol_at(prj, index, &key)?.clone();
            copy.name = symlib::unique_name(&prj.symbols, &copy.library, &format!("{} (copy)", copy.name));
            copy.key = symlib::new_key(&prj.symbols, &copy.name);
            copy.sort_key.clear();
            copy.number.clear();
            copy.retired = false;
            shown = Some(copy.key.clone());
            prj.symbols.push(copy);
            Ok(())
        })?,
        Step::Remove { index, key } => super::edit_copy(session, "remove_user_symbol", |prj| {
            symbol_at(prj, index, &key)?;
            if symlib::usage(prj, &key) > 0 {
                return Err(tr("The symbol is placed in the project").to_string());
            }
            prj.symbols.remove(index);
            Ok(())
        })?,
        Step::PartPicture { key, prim, file } => super::edit_copy(session, "set_part_picture", |prj| {
            prj.refuse_shadowed("symbol", &key)?;
            let u = prj.symbols.iter_mut().find(|u| u.key == key).ok_or_else(gone)?;
            let Some(Prim::PartPicture { name, data, .. }) = u.prims.get_mut(prim).map(Prim::plain_mut) else {
                return Err(tr("The part picture is no longer in the symbol").to_string());
            };
            *name = file.name;
            *data = file.data;
            shown = Some(key.clone());
            Ok(())
        })?,
        Step::Add { command, symbol } => super::edit_copy(session, command, |prj| {
            shown = Some(symbol.key.clone());
            prj.symbols.push(*symbol);
            Ok(())
        })?,
        Step::Append { key, parts } => super::edit_copy(session, "import_dxf_symbol_append", |prj| {
            prj.refuse_shadowed("symbol", &key)?;
            let u = prj.symbols.iter_mut().find(|u| u.key == key).ok_or_else(gone)?;
            parts.append_to(u);
            shown = Some(key.clone());
            Ok(())
        })?,
        Step::Inputs { key, change } => super::edit_copy(session, "define_symbol_inputs", |prj| openecraft_core::symbol_inputs::define_symbol_inputs(prj, &key, &change))?,
        Step::EditBuiltin { key, name, held, outside } => super::edit_copy(session, "edit_builtin_symbol", |prj| {
            let done = openecraft_core::ops::copy_symbol_for_all(prj, &key, &name, &held)?;
            told = left_message(&done, outside.as_ref());
            shown = Some(done.key);
            Ok(())
        })?,
    }
    Ok((shown, told))
}

/// What *Copy into project and edit all N placements* left drawn with the built-in symbol, if anything.
pub fn left_message(done: &openecraft_core::ops::CopiedForAll, outside: Option<&Outside>) -> Option<String> {
    let mut told = Vec::new();
    if done.locked > 0 {
        told.push(tr_fmt!("{} on released pages were left as they are", done.locked));
    }
    let locked = done.held.saturating_sub(outside.map_or(0, |o| o.count));
    if locked > 0 {
        told.push(tr_fmt!("{} on pages locked by other users were left as they are", locked));
    }
    told.extend(outside.map(Outside::done));
    (!told.is_empty()).then(|| told.join("\n"))
}

/// The properties of the built-in symbol `def`, placed `count` times: read only, the copies the project has of it,
/// *Copy into project and edit all N placements* and *Place in schematic*. `sections`: what working sections keep off the
/// project; the placements there stay drawn with the built-in symbol, which is told before.
pub fn builtin_properties(ui: &mut egui::Ui, prj: &Project, def: &symbols::SymbolDef, count: usize, sections: &[Arc<ReadOnly>]) -> Option<Action> {
    let mut action = None;
    ui_kit::identity_header(ui, Icon::Symbol, tr(def.name), def.key, None, |_| ());
    crate::editor::symbol_icon(ui, prj, def.key, vec2(160.0, 120.0));
    ui.label(tr("Built-in symbol: read only. Copy it into the project to change it."));
    ui.label(tr_fmt!("Placed {}× in the project", count));
    let copies: Vec<&str> = prj.symbols.iter().filter(|u| u.based_on == def.key).map(|u| u.name.as_str()).collect();
    if !copies.is_empty() {
        ui.label(tr_fmt!("Project copies: {}", copies.join(", ")));
    }
    ui.separator();
    let menu = row_menu::actions(ui, "symbol");
    ui.horizontal_wrapped(|ui| {
        let shut = kept(sections, |l| l.library());
        let copy = ui.add_enabled_ui(shut.is_none(), |ui| icons::text_button(ui, Icon::SymbolEditor, tr_fmt!("Copy into project and edit all {} placements", count).as_str())).inner;
        if copy.refused(shut.unwrap_or_default()).on_hover_text(tr("Copies the built-in symbol into the symbols of the project and draws all its placements with the copy, so that a change of the copy shows on them")).clicked() {
            action = Some(Action::EditBuiltin(def.key.to_string(), String::new()));
        }
        if icons::text_button(ui, Icon::Markup, tr("Place in schematic")).clicked() {
            action = Some(Action::Place(def.key.to_string()));
        }
    });
    menu.end_actions(ui.ctx());
    if let Some(outside) = Outside::of(prj, def.key, sections) {
        ui.weak(outside.label());
    }
    action
}

/// Whether `a` and `b` are the same symbol, a measure that is not a number too (`==` never finds such a
/// value equal to itself, so that a symbol holding one would be written every frame).
pub fn same_symbol(a: &UserSymbol, b: &UserSymbol) -> bool {
    // Debug writes every float as its own text (NaN, inf, -inf, -0 apart): one that is not a number equals itself there.
    a == b || format!("{a:?}") == format!("{b:?}")
}

/// The symbol at `index` with the key of `after` becomes `after`, as an edit that stays open while the user
/// drags or types: one undo step at the commit after the gesture. A symbol no longer there is refused.
/// In another library it has no place in the manual order yet.
pub fn open_symbol(session: &mut crate::session::Session, index: usize, mut after: UserSymbol) -> Result<(), String> {
    let prj: &Project = &session.prj;
    let now = symbol_at(prj, index, &after.key)?;
    if same_symbol(now, &after) {
        return Ok(());
    }
    prj.refuse_shadowed("symbol", &after.key)?;
    if (now.name.trim(), now.library.trim()) != (after.name.trim(), after.library.trim()) && name_taken(prj, &after) {
        return Err(tr_fmt!("Another symbol of the library {} is named {}", after.library.trim(), after.name.trim()));
    }
    if now.library != after.library {
        after.sort_key.clear();
    }
    let mut symbols = prj.symbols.clone();
    symbols[index] = after;
    let op = openecraft_core::engine::TypedOp::set_field(openecraft_core::engine::FieldValue::symbols(prj.symbols.clone()), openecraft_core::engine::FieldValue::symbols(symbols));
    session.apply_ops(vec![openecraft_core::engine::Op::Typed(op)]).map_err(|e| e.to_string())
}

pub enum Action {
    Import,
    /// All user symbols as a library file.
    Export,
    /// The symbol (key) as a DXF drawing.
    ExportDxf(String),
    /// The symbol (key) as an SVG drawing.
    ExportSvg(String),
    Place(String),
    /// The symbol at the row and its key.
    Duplicate(usize, String),
    Delete(usize, String),
    /// Save the symbol (key) as a shipped symbol file ([`ShipForm`]).
    SaveShipped(String),
    /// Choose the fallback image of the selected part picture.
    FallbackImage,
    /// Add the new symbol (a step: `new_user_symbol`, `copy_builtin_symbol`).
    Add(&'static str, Box<UserSymbol>),
    /// Copy the built-in symbol (key) under the name (empty: as a copy) and draw its placements with the copy
    /// (`edit_builtin_symbol`).
    EditBuiltin(String, String),
    /// Choose a picture or drawing (SVG, DXF, DWG) to import.
    FromImage,
    /// Edit the format of a block property.
    EditFormat(String),
    /// Change the inputs of the selected symbol or the conditions of its elements.
    Inputs(Definition),
    /// Give the symbol (key) the item number (empty: take it back).
    Number(String, String),
}

/// Whether another symbol of the library of `u` has the name `name` (its key tells them apart, the lists show the
/// name by library).
pub fn name_taken_as(prj: &Project, u: &UserSymbol, name: &str) -> bool {
    prj.symbols.iter().any(|o| o.key != u.key && o.library.trim() == u.library.trim() && o.name.trim() == name.trim())
}

/// [`name_taken_as`] with the name of `u`.
pub fn name_taken(prj: &Project, u: &UserSymbol) -> bool {
    name_taken_as(prj, u, &u.name)
}

/// A name typed into the field of a symbol that another symbol of its library has: not taken over, shown until the time.
#[derive(Clone, Debug, Default)]
pub struct NameDraft {
    pub name: String,
    pub until: f64,
}

/// How long a name another symbol has stays in the field, to be changed, before it is dropped.
pub const NAME_DRAFT_SECONDS: f64 = 3.0;

/// The properties of the symbol, changed in `u`; gives its item number once another one was typed.
pub fn symbol_properties(ui: &mut egui::Ui, prj: &Project, u: &mut UserSymbol) -> Option<String> {
    let mut number = None;
    // A name another symbol of the library has is typed into a draft and not taken over ([`open_symbol`] refuses it
    // too); it stays [`NAME_DRAFT_SECONDS`] to be changed, then the name is what it was. A project read with such a
    // name is told.
    let draft_id = ui.scope_id().with(("symbol_name", &u.key));
    let draft = ui.data_mut(|d| d.get_temp::<NameDraft>(draft_id));
    let mut name = draft.as_ref().map_or_else(|| u.name.clone(), |d| d.name.clone());
    let taken = name_taken_as(prj, u, &name);
    if taken {
        ui.add(egui::Label::new(RichText::new(tr("Another symbol of the library has this name")).color(openecraft_ui::style::warning())).wrap());
    }
    // A narrow panel makes the fields narrower instead of growing with them.
    let width = |ui: &egui::Ui| ui.available_width().clamp(60.0, 180.0);
    super::attrs::property_grid(ui, "symbol", |ui| {
        ui.label(tr("Name"));
        // Its own id: the warning above it must not take the focus away by moving it.
        let field = ui.add(egui::TextEdit::singleline(&mut name).id(draft_id.with("field")).desired_width(width(ui)));
        let taken = name_taken_as(prj, u, &name);
        let now = ui.input(|i| i.time);
        // The time runs from the moment the name is taken, also while the field is being typed in.
        let until = draft.map_or(now + NAME_DRAFT_SECONDS, |d| d.until);
        if taken && now < until {
            ui.data_mut(|d| d.insert_temp(draft_id, NameDraft { name, until }));
            ui.request_repaint_after(std::time::Duration::from_secs_f64(until - now));
        } else {
            ui.data_mut(|d| d.remove::<NameDraft>(draft_id));
            if !taken {
                u.name = name;
            } else if field.has_focus() {
                // The name is what it was again: the field shows it from the next frame.
                field.surrender_focus();
                ui.ctx().request_repaint();
            }
        }
        ui.end_row();
        number = super::properties_ui::number_row(ui, prj, "symbol", &u.key, &u.number);
        ui.label(tr("Library"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut u.library, width(ui))).on_hover_text(tr("Group in the symbol list, e.g. your company"));
        ui.end_row();
        ui.label(tr("Function"));
        egui::ComboBox::from_id_salt("symfunc").selected_text(u.func.title()).width(width(ui)).truncate().show_ui(ui, |ui| {
            for f in Func::ALL {
                ui.selectable_value(&mut u.func, f, f.title());
            }
        });
        ui.end_row();
        if u.func == Func::Plc && u.plc_channel.is_none() && u.plc_channels.is_empty() {
            ui.label(tr("Signal type"));
            let shown = u.plc_point.unwrap_or(PlcPoint::DigitalInput);
            egui::ComboBox::from_id_salt("symplcpoint").selected_text(shown.title()).width(width(ui)).truncate().show_ui(ui, |ui| {
                for point in PlcPoint::ALL {
                    if ui.selectable_label(shown == point, point.title()).clicked() {
                        u.plc_point = Some(point);
                    }
                }
            });
            ui.end_row();
        }
        ui.label(tr("Identifying letter"));
        ui.add(egui::TextEdit::singleline(&mut u.letter).desired_width(60.0).hint_text(tr("K, Q, MM …")));
        ui.end_row();
        ui.label(tr("Letter-code class"));
        let shown = if u.class.is_empty() { tr("None").to_string() } else { letter_codes::class_title_in(prj, &u.class) };
        egui::ComboBox::from_id_salt("symclass")
            .selected_text(shown)
            .width(width(ui))
            .truncate()
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut u.class, String::new(), tr("None"));
                for (key, title) in letter_codes::classes(prj) {
                    ui.selectable_value(&mut u.class, key, title);
                }
            })
            .response
            .on_hover_text(tr("What its devices are for (IEC 81346-2): gives them the letters of the project's scheme and lets the check compare their tags"));
        ui.end_row();
        ui.label(tr("Default label"));
        ui.add(egui::TextEdit::singleline(&mut u.default_label).desired_width(80.0)).on_hover_text(tr("Terminal number, PLC address, potential name …"));
        ui.end_row();
        ui.label(tr("Default function text"));
        ui.add(egui::TextEdit::multiline(&mut u.default_function_text).desired_width(width(ui)));
        ui.end_row();
    });
    ui.checkbox(&mut u.show_tag, tr("Show device tag and cross references"));
    ui.collapsing(tr("Default properties"), |ui| {
        let mut changes = Vec::new();
        let width = ui.available_width().min(280.0);
        for (key, value) in &mut u.default_values {
            ui.horizontal_wrapped(|ui| {
                let mut next_key = key.clone();
                let title = properties::valid_key(prj, key).map(|d| d.title_of(key)).unwrap_or_else(|| key.clone());
                if let Some(key) = super::properties_ui::key_picker(ui, prj, &[ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint], true, &title) { next_key = key; }
                ui.add(egui::TextEdit::multiline(value).desired_width(width));
                if ui.small_button(tr("Delete")).clicked() { next_key.clear(); }
                if next_key != *key { changes.push((key.clone(), next_key, value.clone())); }
            });
        }
        for (old, new, value) in changes {
            if new.is_empty() || !u.default_values.contains_key(&new) {
                u.default_values.remove(&old);
                if !new.is_empty() { u.default_values.insert(new, value); }
            }
        }
        if let Some(key) = super::properties_ui::key_picker(ui, prj, &[ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint], true, tr("Add default property")) { u.default_values.entry(key).or_default(); }
    });
    ui.checkbox(&mut u.show_pin_labels, tr("Show connection point designations"));
    if u.func == Func::Junction {
        ui.checkbox(&mut u.directed_junction, tr("Preserve junction target paths"));
    }
    if matches!(u.func, Func::Aux(_)) {
        ui.checkbox(&mut u.auto_number, tr("Number contacts automatically (13/14, 21/22 …)"));
    }
    if u.func.is_feedthrough() && u.pins.len() >= 2 {
        let mut bridged = u.bridges.contains(&(0, 1));
        if ui.checkbox(&mut bridged, tr("Connection points 1 and 2 are connected inside")).changed() {
            u.bridges.retain(|b| *b != (0, 1));
            if bridged {
                u.bridges.push((0, 1));
            }
        }
    }
    ui.checkbox(&mut u.retired, tr("Retired: not offered for new placements")).on_hover_text(tr("The Insert center and Replace symbol no longer offer it. The pages that place it stay as they are and can still be copied and pasted."));
    ui.weak(tr_fmt!("Key: {}", u.key));
    number
}

/// The inputs of the symbol and the values the canvas shows it with.
pub fn input_properties(ui: &mut egui::Ui, se: &mut SymbolEditor, u: &UserSymbol) -> Option<Action> {
    let change = super::symbol_inputs_ui::inputs_list(ui, u);
    if !u.inputs.is_empty() {
        ui.label(tr("Preview")).on_hover_text(tr("The canvas shows the symbol with these values; what is not there is faint and can still be selected"));
        egui::Grid::new("symbol_inputs_preview").num_columns(2).show(ui, |ui| {
            for input in &u.inputs {
                ui.label(&input.name);
                let id = egui::Id::unique(("symbol_preview", &u.key, &input.name));
                match super::symbol_inputs_ui::value_field(ui, id, input, se.preview.get(&input.name).map(String::as_str)) {
                    Some(Some(value)) => _ = se.preview.insert(input.name.clone(), value),
                    Some(None) => _ = se.preview.remove(&input.name),
                    None => {}
                }
                ui.end_row();
            }
        });
    }
    change.map(Action::Inputs)
}

/// Edits a point by its x and y fields; gives how far it moved.
pub fn point_edit(ui: &mut egui::Ui, label: &str, q: &mut P, speed: f32) -> P {
    ui.label(label);
    let before = *q;
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut q.x).speed(speed).prefix("x "));
        ui.add(egui::DragValue::new(&mut q.y).speed(speed).prefix("y "));
    });
    ui.end_row();
    *q - before
}

/// The properties of an attribute block; gives the key of a property whose format is to be edited.
pub fn block_properties(ui: &mut egui::Ui, prj: &Project, block: &mut PropertyBlock) -> Option<String> {
    let mut format = None;
    let mut remove = None;
    for (i, row) in block.rows.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("block_row_kind").selected_text(match row { BlockRow::Property(_) => tr("Property"), BlockRow::Field(_) => tr("Field"), BlockRow::Text(_) => tr("Text") }).show_ui(ui, |ui| {
                    if ui.selectable_label(matches!(row, BlockRow::Property(_)), tr("Property")).clicked() { *row = BlockRow::Property("function.manufacturer".into()); }
                    if ui.selectable_label(matches!(row, BlockRow::Field(_)), tr("Field")).clicked() { *row = BlockRow::Field(FieldKind::FunctionText); }
                    if ui.selectable_label(matches!(row, BlockRow::Text(_)), tr("Text")).clicked() { *row = BlockRow::Text(String::new()); }
                });
                if ui.small_button(tr("Delete")).clicked() { remove = Some(i); }
            });
        });
        ui.horizontal_wrapped(|ui| {
            match row {
                BlockRow::Property(key) => {
                    let title = properties::valid_key(prj, key).map(|d| d.title_of(key)).unwrap_or_else(|| key.clone());
                    if let Some(picked) = super::properties_ui::block_key_picker(ui, prj, &[ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint, ObjectClass::Part, ObjectClass::Cable, ObjectClass::Page, ObjectClass::Project], &title) { *key = picked; }
                    if super::format_ui::formattable(prj).any(|d| d.key == properties::split_key(key).0) && ui.small_button(tr("Format…")).on_hover_text(tr("Edits the format of a block property as text or as a list of elements")).clicked() { format = Some(properties::split_key(key).0.to_string()); }
                }
                BlockRow::Text(text) => { ui.add(egui::TextEdit::multiline(text).desired_width(140.0)); }
                BlockRow::Field(kind) => {
                    field_kind_combo(ui, ("block_field_kind", i), kind);
                    match kind {
                        FieldKind::Product(levels) => {
                            ui.add(egui::DragValue::new(levels).range(1..=usize::MAX).clamp_existing_to_range(false).speed(1));
                        }
                        FieldKind::Pin(index) => {
                            ui.add(egui::DragValue::new(index).speed(1));
                        }
                        _ => {}
                    }
                }
            }
        });
    }
    if let Some(i) = remove { block.rows.remove(i); }
    if ui.button(tr("Add row")).clicked() { block.rows.push(BlockRow::Property("function.manufacturer".into())); }
    format
}

/// Moves every element of `group` by `d`.
fn translate_group(u: &mut UserSymbol, group: &[Hit], d: P) {
    if d.x != 0.0 || d.y != 0.0 {
        for &h in group {
            symlib::translate_hit(u, h, d);
        }
    }
}

/// The icon and the name of an element.
fn element_title(prim: &Prim) -> (Icon, &'static str) {
    match prim.plain() {
        Prim::Image { .. } => (Icon::Image, tr("Image")),
        Prim::PartPicture { .. } => (Icon::Image, tr("Part picture")),
        Prim::Line { .. } => (Icon::Line, tr("Line")),
        Prim::Poly { closed: true, .. } | Prim::Path { closed: true, .. } => (Icon::Polygon, tr("Polygon")),
        Prim::Poly { .. } | Prim::Path { .. } => (Icon::Polyline, tr("Polyline")),
        Prim::Circle { .. } => (Icon::Circle, tr("Circle")),
        Prim::Text { .. } => (Icon::Text, tr("Text")),
        Prim::Field { .. } => (Icon::LabelField, tr("Field")),
        Prim::PropertyBlock(_) | Prim::When { .. } => (Icon::Properties, tr("Attribute block")),
    }
}

/// The rows of the place of the selection: the points of one graphic, the corner of several elements.
fn place_rows(ui: &mut egui::Ui, u: &mut UserSymbol, group: &[Hit]) {
    match *group {
        [Hit::Pin(_)] => {}
        [Hit::Prim(i)] => match u.prims[i].plain_mut() {
            Prim::Image { corners, .. } => {
                for corner in corners {
                    point_edit(ui, tr("Position"), corner, 0.1);
                }
            }
            Prim::Poly { pts, .. } | Prim::Path { pts, .. } => {
                ui.label(tr("Points"));
                ui.label(pts.len().to_string());
                ui.end_row();
            }
            _ => {}
        },
        _ => {
            let bounds = group.iter().filter_map(|&h| symlib::hit_bounds(u, h)).reduce(|mut a, b| {
                a.union(b);
                a
            });
            if let Some(b) = bounds {
                let mut at = b.min;
                let d = point_edit(ui, tr("Position of the selection"), &mut at, 0.1);
                translate_group(u, group, d);
            }
        }
    }
}

/// The paths of a junction: which other connection points the connection point `i` is bridged to.
fn junction_paths(ui: &mut egui::Ui, u: &mut UserSymbol, i: usize) {
    for target in 0..u.pins.len() {
        if target == i { continue; }
        let mut connected = u.bridges.contains(&(i, target)) || u.bridges.contains(&(target, i));
        if ui.checkbox(&mut connected, tr_fmt!("Path to connection point {}", target + 1)).changed() {
            u.bridges.retain(|pair| *pair != (i, target) && *pair != (target, i));
            if connected { u.bridges.push((i, target)); }
        }
    }
}

/// The properties of the selected elements, or of what the chosen tool draws; gives what the pane is to do: choose the
/// fallback image of a part picture or edit the format of a block property.
pub fn element_properties(ui: &mut egui::Ui, prj: &Project, se: &mut SymbolEditor, u: &mut UserSymbol) -> Option<Action> {
    // A drawing tool: the look of what it draws next.
    if let Some(sample) = se.tool.draws() {
        if let Some((_, icon, label, _)) = SymTool::GROUPS.iter().copied().flatten().find(|(tool, ..)| *tool == se.tool) {
            ui_kit::identity_header(ui, *icon, tr(label), "", None, |_| ());
        }
        se.pen.cards(ui, sample);
        return None;
    }
    let selected = moved(se);
    let kind = |hit: &Hit| match *hit {
        Hit::Pin(_) => tr("Connection point"),
        Hit::Prim(i) => element_title(&u.prims[i]).1,
    };
    let mut kinds = std::collections::BTreeMap::<String, usize>::new();
    selected.iter().for_each(|hit| *kinds.entry(kind(hit).to_string()).or_default() += 1);
    let only = super::attrs::kind_filter(ui, &selected, &kinds.into_iter().collect::<Vec<_>>());
    let group: Vec<Hit> = selected.iter().filter(|hit| only.as_deref().is_none_or(|k| k == kind(hit))).copied().collect();
    let (icon, title) = match selected[..] {
        [] => return None,
        [Hit::Pin(i)] => (Icon::ConnectionPoint, tr_fmt!("Connection point {}", i + 1)),
        [Hit::Prim(i)] => {
            let (icon, name) = element_title(&u.prims[i]);
            (icon, name.to_string())
        }
        _ => (Icon::SelectAll, tr_fmt!("{} elements selected", selected.len())),
    };
    if ui_kit::identity_header(ui, icon, &title, "", None, |ui| icons::button(ui, Icon::Delete, tr("Delete")).clicked()) {
        delete_hit(se, u);
        return None;
    }
    let condition = super::symbol_inputs_ui::condition_field(ui, u, &group).map(Action::Inputs);
    let mut choose = false;
    let mut format = None;
    match group[..] {
        [Hit::Pin(i)] => {
            ui_kit::card(ui, |ui| {
                super::attrs::property_grid(ui, "pin", |ui| {
                    ui.label(tr("Designation"));
                    ui.add(ui_kit::text_field(ui, &mut u.pins[i].label, 120.0));
                    ui.end_row();
                });
                if u.func == Func::Junction {
                    junction_paths(ui, u, i);
                }
            });
        }
        [Hit::Prim(i)] => match u.prims[i].plain_mut() {
            Prim::PropertyBlock(block) => {
                ui_kit::card(ui, |ui| {
                    ui_kit::card_header(ui, tr("Rows"));
                    format = block_properties(ui, prj, block);
                });
            }
            Prim::PartPicture { name, data, .. } => {
                ui_kit::card(ui, |ui| choose = super::attrs::property_grid(ui, "picture", |ui| fallback_image(ui, name, data)));
            }
            _ => {}
        },
        _ => {}
    }
    io_points::card(ui, se, u, &group);
    attrs::edit(ui, u, &group, |ui, u| place_rows(ui, u, &group));
    if choose { Some(Action::FallbackImage) } else { format.map(Action::EditFormat).or(condition) }
}

/// Which part's picture a part picture shows.
pub fn picture_source_edit(ui: &mut egui::Ui, source: &mut PictureSource) {
    ui.label(tr("Picture of"));
    let title = |s: PictureSource| match s {
        PictureSource::Part(1) => tr("Main part of the device"),
        PictureSource::Part(_) => tr("Part of the device by position"),
        PictureSource::Function => tr("Part of this function"),
    };
    egui::ComboBox::from_id_salt("picture_source").selected_text(title(*source)).show_ui(ui, |ui| {
        ui.selectable_value(source, PictureSource::Part(1), title(PictureSource::Part(1)));
        let n = if let PictureSource::Part(n) = *source { n.max(2) } else { 2 };
        ui.selectable_value(source, PictureSource::Part(n), title(PictureSource::Part(n)));
        ui.selectable_value(source, PictureSource::Function, title(PictureSource::Function));
    });
    ui.end_row();
    if let PictureSource::Part(n) = source {
        if *n != 1 {
            ui.label(tr("Position in the parts list"));
            ui.add(egui::DragValue::new(n).range(2..=99).clamp_existing_to_range(false).speed(0.1));
            ui.end_row();
        }
    }
}

/// The image drawn when the part has no picture; gives whether one is to be chosen.
fn fallback_image(ui: &mut egui::Ui, name: &mut String, data: &mut openecraft_parts::Shared<String>) -> bool {
    ui.label(tr("Without picture"));
    let mut choose = false;
    ui.vertical(|ui| {
        ui.set_max_width(160.0);
        if data.is_empty() {
            ui.weak(tr("None"));
        } else {
            ui.add(egui::Label::new(name.as_str()).truncate());
        }
        choose = ui.button(tr("Choose image…")).on_hover_text(tr("Image drawn when the part has no picture")).clicked();
        if !data.is_empty() && ui.small_button(tr("Remove")).clicked() {
            name.clear();
            *data = Default::default();
        }
    });
    ui.end_row();
    choose
}

fn field_kind_title(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Tag => tr("Device tag"),
        FieldKind::TagName => tr("Device name only"),
        FieldKind::Product(_) => tr("Product designation levels"),
        FieldKind::Label => tr("Label"),
        FieldKind::FunctionText => tr("Function text"),
        FieldKind::Pin(_) => tr("Connection point"),
    }
}

fn field_kind_combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, kind: &mut FieldKind) {
    let product = if let FieldKind::Product(n) = *kind { n } else { 2 };
    let pin = if let FieldKind::Pin(n) = *kind { n } else { 0 };
    egui::ComboBox::from_id_salt(id).selected_text(field_kind_title(*kind)).width(160.0).show_ui(ui, |ui| {
        ui.selectable_value(kind, FieldKind::Tag, tr("Device tag"));
        ui.selectable_value(kind, FieldKind::TagName, tr("Device name only"));
        ui.selectable_value(kind, FieldKind::Product(product), tr("Product designation levels"));
        ui.selectable_value(kind, FieldKind::Label, tr("Label"));
        ui.selectable_value(kind, FieldKind::FunctionText, tr("Function text"));
        ui.selectable_value(kind, FieldKind::Pin(pin), tr("Connection point"));
    });
}

pub fn field_kind_edit(ui: &mut egui::Ui, kind: &mut FieldKind) {
    ui.label(tr("Shows"));
    field_kind_combo(ui, "field_kind", kind);
    ui.end_row();
    match kind {
        FieldKind::Product(levels) => {
            ui.label(tr("Product designation levels"));
            ui.add(egui::DragValue::new(levels).range(1..=usize::MAX).clamp_existing_to_range(false).speed(1));
            ui.end_row();
        }
        FieldKind::Pin(index) => {
            ui.label(tr("Connection point"));
            ui.add(egui::DragValue::new(index).speed(1));
            ui.end_row();
        }
        _ => {}
    }
}

/// The elements a drag moves: the selected group, else the one under the pointer.
fn moved(se: &SymbolEditor) -> Vec<Hit> {
    if se.group.is_empty() { se.hit.into_iter().collect() } else { se.group.clone() }
}

/// The step a drag moves in: the grid of the connection points when one of them moves along, else the one of graphics.
fn drag_step(se: &SymbolEditor) -> f32 {
    if moved(se).iter().any(|h| matches!(h, Hit::Pin(_))) { GRID } else { DRAW_SNAP }
}

pub fn delete_hit(se: &mut SymbolEditor, u: &mut UserSymbol) {
    let items = if se.group.is_empty() { se.hit.take().into_iter().collect() } else { std::mem::take(&mut se.group) };
    se.hit = None;
    let (mut pins, mut prims): (Vec<usize>, Vec<usize>) = items.into_iter().fold((Vec::new(), Vec::new()), |(mut p, mut g), h| {
        match h {
            Hit::Pin(i) => p.push(i),
            Hit::Prim(i) => g.push(i),
        }
        (p, g)
    });
    prims.sort_unstable();
    prims.dedup();
    for i in prims.into_iter().rev() {
        if i < u.prims.len() {
            u.prims.remove(i);
        }
    }
    pins.sort_unstable();
    pins.dedup();
    for i in pins.into_iter().rev() {
        symlib::remove_pin(u, i);
    }
}

/// The selected elements (the group, else the one under the pointer) as a symbol fragment: the
/// connection points keep their directions, label sides, fluid ports and the bridges among them.
fn fragment(se: &SymbolEditor, u: &UserSymbol) -> UserSymbol {
    let mut out = UserSymbol::default();
    let mut pins: Vec<usize> = Vec::new();
    for h in moved(se) {
        match h {
            Hit::Pin(i) if i < u.pins.len() && !pins.contains(&i) => {
                pins.push(i);
                out.pins.push(u.pins[i].clone());
            }
            Hit::Prim(i) => out.prims.extend(u.prims.get(i).cloned()),
            Hit::Pin(_) => {}
        }
    }
    let new = |old: &usize| pins.iter().position(|i| i == old);
    out.fluid_ports = u.fluid_ports.iter().filter_map(|(i, kind)| new(i).map(|n| (n, *kind))).collect();
    out.pin_directions = u.pin_directions.iter().filter_map(|(i, mask)| new(i).map(|n| (n, *mask))).collect();
    out.pin_label_sides = u.pin_label_sides.iter().filter_map(|(i, side)| new(i).map(|n| (n, *side))).collect();
    out.bridges = u.bridges.iter().filter_map(|(a, b)| Some((new(a)?, new(b)?))).collect();
    out
}

/// The first line of the clipboard text of copied symbol elements; the elements follow in JSON.
const CLIP_HEADER: &str = "OpenECraft symbol elements";

/// The copied elements as the text put on the clipboard of the system.
pub fn clip_text(clip: &UserSymbol) -> String {
    format!("{CLIP_HEADER}\n{}", serde_json::to_string(clip).unwrap_or_default())
}

/// The elements of a clipboard text written by [`clip_text`]; `None` for any other text.
pub fn clip_from_text(text: &str) -> Option<UserSymbol> {
    serde_json::from_str(text.trim_start().strip_prefix(CLIP_HEADER)?.trim()).ok()
}

/// Copies the selection (the group, else the element under the pointer) for [`paste`]; gives whether
/// there was one.
pub fn copy_selection(se: &mut SymbolEditor, u: &UserSymbol) -> bool {
    let any = !moved(se).is_empty();
    if any {
        se.clip = Some(fragment(se, u));
    }
    any
}

/// Puts the copied elements on the clipboard of the system too, where Ctrl+V takes them from.
fn to_clipboard(ctx: &egui::Context, se: &SymbolEditor) {
    if let Some(clip) = &se.clip {
        ctx.copy_text(clip_text(clip));
    }
}

/// Copies the selection and pastes the copy one grid step away: the same as copy then paste.
pub fn duplicate_selection(se: &mut SymbolEditor, u: &mut UserSymbol) {
    copy_selection(se, u);
    paste(se, u, None);
}

/// Copies the selection and removes it from the symbol: one change of the symbol, so one undo step.
pub fn cut_selection(se: &mut SymbolEditor, u: &mut UserSymbol) -> bool {
    let any = copy_selection(se, u);
    if any {
        delete_hit(se, u);
    }
    any
}

/// Ctrl+C, Ctrl+X and Ctrl+V of the select tool: copy, cut the selection, paste the copy at the pointer.
/// egui gives them as events (`Event::Copy`, …), not as keys; a paste takes the elements of the text
/// on the clipboard, written there by a copy of this or another symbol.
pub fn clipboard_events(ui: &egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol, at: Option<P>) {
    if se.tool != SymTool::Select || ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    for ev in ui.input(|i| i.events.clone()) {
        match ev {
            egui::Event::Copy => {
                if copy_selection(se, u) {
                    to_clipboard(ui.ctx(), se);
                }
            }
            egui::Event::Cut => {
                if cut_selection(se, u) {
                    to_clipboard(ui.ctx(), se);
                }
            }
            egui::Event::Paste(text) => {
                if let Some(clip) = clip_from_text(&text) {
                    se.clip = Some(clip);
                    paste(se, u, at);
                }
            }
            _ => {}
        }
    }
}

/// Appends the copied elements, centred on `at` (else a grid step from their place), and selects them.
/// A connection point whose designation the symbol has already gets the next free number; with
/// connection points the copy moves in steps of their grid.
pub fn paste(se: &mut SymbolEditor, u: &mut UserSymbol, at: Option<P>) {
    let Some(clip) = se.clip.clone() else { return };
    let (base_prims, base_pins) = (u.prims.len(), u.pins.len());
    let count = clip.pins.len();
    u.prims.extend(clip.prims);
    for mut pin in clip.pins {
        if !pin.label.is_empty() && u.pins.iter().any(|x| x.label == pin.label) {
            pin.label = symlib::next_pin_label(u);
        }
        u.pins.push(pin);
    }
    let at_base = |i: usize| (i < count).then_some(base_pins + i);
    u.fluid_ports.extend(clip.fluid_ports.into_iter().filter_map(|(i, kind)| Some((at_base(i)?, kind))));
    u.pin_directions.extend(clip.pin_directions.into_iter().filter_map(|(i, mask)| Some((at_base(i)?, mask))));
    u.pin_label_sides.extend(clip.pin_label_sides.into_iter().filter_map(|(i, side)| Some((at_base(i)?, side))));
    u.bridges.extend(clip.bridges.into_iter().filter_map(|(a, b)| Some((at_base(a)?, at_base(b)?))));
    let all: Vec<Hit> = (base_prims..u.prims.len()).map(Hit::Prim).chain((base_pins..u.pins.len()).map(Hit::Pin)).collect();
    let step = if count > 0 { GRID } else { DRAW_SNAP };
    let d = match at {
        Some(at) => all.iter().filter_map(|&h| symlib::hit_bounds(u, h)).reduce(|mut a, b| {
            a.union(b);
            a
        }).map_or(p(0.0, 0.0), |b| se.snapped(at - b.center(), step)),
        None => p(GRID, GRID),
    };
    for &h in &all {
        symlib::translate_hit(u, h, d);
    }
    se.hit = all.last().copied();
    se.group = all;
}

/// A label of a menu with room for the icon [`menu_icon`] draws.
fn menu_label(label: &str) -> (egui::Atom<'_>, &str) {
    (egui::Atom::custom(egui::IdSalt::new("icon"), egui::Vec2::splat(14.0)), label)
}

fn menu_icon(ui: &egui::Ui, response: &egui::Response, icon: Icon) {
    let at = egui::pos2(response.rect.left() + ui.spacing().button_padding.x + 7.0, response.rect.center().y);
    let color = if response.enabled() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    icons::paint(ui.painter(), egui::Rect::from_center_size(at, egui::Vec2::splat(14.0)), icon, color);
}

/// Changes the drawing order of the selection, which stays selected.
fn reorder_selection(se: &mut SymbolEditor, u: &mut UserSymbol, to: symlib::Order) {
    let new = symlib::reorder(u, &moved(se), to);
    for hit in se.group.iter_mut().chain(se.hit.iter_mut()) {
        if let Hit::Prim(i) = hit {
            *i = new.get(*i).copied().unwrap_or(*i);
        }
    }
}

/// The right-click menu of the select tool: copy, paste, delete, order, align and distribute the selection.
fn context_menu(ui: &mut egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol, at: Option<P>) {
    let group = moved(se);
    let any = !group.is_empty();
    let entry = |ui: &mut egui::Ui, on: bool, icon: Icon, label: &str, keys: &str| {
        let response = ui.add_enabled(on, egui::Button::new(menu_label(label)).shortcut_text(keys));
        menu_icon(ui, &response, icon);
        if response.clicked() {
            ui.close();
        }
        response.clicked()
    };
    if entry(ui, any, Icon::Copy, tr("Copy"), "Ctrl+C") && copy_selection(se, u) {
        to_clipboard(ui.ctx(), se);
    }
    if entry(ui, any, Icon::Cut, tr("Cut"), "Ctrl+X") && cut_selection(se, u) {
        to_clipboard(ui.ctx(), se);
    }
    if entry(ui, any, Icon::MultiCopy, tr("Duplicate"), "") {
        duplicate_selection(se, u);
    }
    if entry(ui, se.clip.is_some(), Icon::Paste, tr("Paste"), "Ctrl+V") {
        paste(se, u, at);
    }
    if entry(ui, at.is_some(), Icon::LabelField, tr("Add I/O point texts"), "") {
        io_points::add(se, u, at.unwrap_or_default());
    }
    if entry(ui, any, Icon::Delete, tr("Delete"), "Del") {
        delete_hit(se, u);
        return;
    }
    ui.separator();
    let submenu = |ui: &mut egui::Ui, on: bool, icon: Icon, label: &str, body: &mut dyn FnMut(&mut egui::Ui)| {
        let response = ui.add_enabled_ui(on, |ui| ui.menu_button(menu_label(label), |ui| body(ui)).response).inner;
        menu_icon(ui, &response, icon);
    };
    let row = |ui: &mut egui::Ui, label: &str| {
        let clicked = ui.button(label).clicked();
        if clicked {
            ui.close();
        }
        clicked
    };
    // Connection points are drawn over all graphics.
    submenu(ui, group.iter().any(|h| matches!(h, Hit::Prim(_))), Icon::Layer, tr("Order"), &mut |ui| {
        for (label, to) in [
            (tr("Bring to front"), symlib::Order::Front),
            (tr("Bring forward"), symlib::Order::Forward),
            (tr("Send backward"), symlib::Order::Backward),
            (tr("Send to back"), symlib::Order::Back),
        ] {
            if row(ui, label) {
                reorder_selection(se, u, to);
            }
        }
    });
    submenu(ui, group.len() > 1, Icon::Align, tr("Align"), &mut |ui| {
        ui.weak(tr("To the element selected first"));
        for (label, how) in [
            (tr("Left edges"), symlib::Align::Left),
            (tr("Right edges"), symlib::Align::Right),
            (tr("Top edges"), symlib::Align::Top),
            (tr("Bottom edges"), symlib::Align::Bottom),
            (tr("Centre on vertical axis"), symlib::Align::HCentre),
            (tr("Centre on horizontal axis"), symlib::Align::VCentre),
        ] {
            if row(ui, label) {
                symlib::align(u, &group, how);
            }
        }
    });
    submenu(ui, group.len() > 2, Icon::Distribute, tr("Distribute"), &mut |ui| {
        for (label, vertical, centres) in [
            (tr("Equal gaps horizontally"), false, false),
            (tr("Equal gaps vertically"), true, false),
            (tr("Equal centre distances horizontally"), false, true),
            (tr("Equal centre distances vertically"), true, true),
        ] {
            if row(ui, label) {
                if centres { symlib::distribute_centres(u, &group, vertical) } else { symlib::distribute(u, &group, vertical) }
            }
        }
    });
}

/// Frames around the selected elements, which keep their colours and their place in the drawing order, and the window
/// being dragged out.
fn draw_selection(se: &SymbolEditor, u: &UserSymbol, painter: &egui::Painter, pal: &Palette, to_screen: impl Fn(P) -> Pos2) {
    let outline = |b: R| egui::Rect::from_min_max(to_screen(b.min), to_screen(b.max)).expand(3.0);
    for h in moved(se) {
        let b = match h {
            Hit::Prim(_) => symlib::hit_bounds(u, h),
            Hit::Pin(i) => u.pins.get(i).map(|pin| R::from_points(pin.pos, pin.pos).expand(0.5)),
        };
        if let Some(b) = b.filter(|b| b.is_valid()) {
            painter.rect_stroke(outline(b), 2.0, Stroke::new(1.5, pal.selected), egui::StrokeKind::Outside);
        }
    }
    if let Some((a, b)) = se.window {
        let rect = egui::Rect::from_two_pos(to_screen(a), to_screen(b));
        painter.rect_filled(rect, 0.0, pal.selected.gamma_multiply(0.1));
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, pal.selected), egui::StrokeKind::Inside);
    }
}

pub fn symbol_preview(u: &UserSymbol) -> SymbolInst {
    let mut inst = SymbolInst {
        tag: "-K1".into(), label: if u.default_label.is_empty() { "1".into() } else { u.default_label.clone() },
        function_text: u.default_function_text.clone(), values: u.default_values.clone().into(),
        pins: u.pins.iter().map(|pin| pin.label.clone()).collect(), ..Default::default()
    };
    for prim in &u.prims {
        if let Prim::PropertyBlock(block) = prim.plain() {
            for row in &block.rows {
                if let BlockRow::Property(key) = row {
                    inst.values.insert_missing(key.clone(), io_points::sample(key).unwrap_or_else(|| format!("{{{key}}}")));
                }
            }
        }
    }
    inst
}

/// Wheel, trackpad, two fingers and the pan gesture zoom and pan the canvas; gives
/// whether the canvas is navigated instead of drawn on.
pub fn navigate(ui: &egui::Ui, se: &mut SymbolEditor, resp: &egui::Response) -> bool {
    let gesture = openecraft_ui::nav::read(ui, resp);
    se.pan += gesture.pan;
    let panning = crate::gestures::get(ui.ctx()).dragged(crate::gestures::MouseAction::PanView, resp, ui.input(|i| i.modifiers));
    if panning {
        se.pan += resp.drag_delta();
    }
    if let (true, Some(at)) = (gesture.zooms(), gesture.at) {
        let before = (at - resp.rect.center() - se.pan) / se.zoom;
        se.zoom = (se.zoom * gesture.zoom).clamp(3.0, 60.0);
        se.pan = at - resp.rect.center() - before * se.zoom;
    }
    let navigating = gesture.touch || (panning && resp.dragged_by(PointerButton::Primary));
    if navigating {
        se.stop_drag();
    }
    navigating
}

/// The grips and the turning handle of the selected element (screen).
pub fn handles(se: &SymbolEditor, u: &UserSymbol, to_screen: impl Fn(P) -> Pos2) -> Handles {
    let Some(prim) = se.selected(u).filter(|_| se.tool == SymTool::Select).map(|i| &u.prims[i]) else { return Handles::default() };
    let mut turn = symbol_grips::turn_handle(prim);
    // While turning it turns about where it started.
    if let (Some((t, _)), Some((_, base))) = (&se.turning, turn) {
        turn = Some((t.pivot, base));
    }
    Handles::new(symbol_grips::grips(prim), turn, symbol_grips::frame(prim).map_or(0.0, |f| f.angle), to_screen)
}

/// Draws the graphics of a symbol; what the values of the preview hide is faint, below the rest.
fn draw_graphics(d: &mut EguiDraw, u: &UserSymbol, there: &[bool], inst: &SymbolInst) {
    if there.iter().all(|there| *there) {
        return render::draw_prims(d, &u.prims, inst, Ink::Line);
    }
    for shown in [false, true] {
        let prims: Vec<Prim> = u.prims.iter().zip(there).filter(|(_, x)| **x == shown).map(|(prim, _)| prim.clone()).collect();
        d.force = (!shown).then_some(Ink::Ghost);
        render::draw_prims(d, &prims, inst, Ink::Line);
    }
}

/// The grid of the canvas: every millimetre and the 4 mm of the connection points, with the axes.
fn draw_grid(painter: &egui::Painter, rect: egui::Rect, origin: Pos2, zoom: f32, pal: &Palette) {
    let (step, major) = if zoom >= 8.0 { (zoom, GRID as i32) } else { (GRID * zoom, 1) };
    Grid { area: rect, origin, step, major }.draw(painter, pal.paper, pal.line);
    let axis = Stroke::new(1.0, pal.frame);
    painter.vline(origin.x, rect.y_range(), axis);
    painter.hline(rect.x_range(), origin.y, axis);
}

/// The polyline, arc or semicircle being drawn, with the pointer at `at`, snapped at `q`.
fn draw_points(g: &mut EguiDraw, se: &SymbolEditor, q: P, at: P) {
    match (se.tool, se.points.as_slice()) {
        (SymTool::Arc | SymTool::HalfCircle, &[a, b]) => match se.arc(a, b, q, at) {
            Some(pts) => g.poly(&pts, false, 0.25, Ink::Ghost, false),
            None => g.line(a, b, 0.25, Ink::Ghost, false),
        },
        (_, []) => {}
        (_, points) => g.poly(&[points, &[q]].concat(), false, 0.25, Ink::Ghost, false),
    }
}

pub fn canvas(ui: &mut egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol, size: egui::Vec2) {
    let pal = Palette::new(ui.visuals().dark_mode);
    let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    se.view = resp.rect;
    if std::mem::take(&mut se.fit_pending) {
        se.fit(u);
    }
    let rect = resp.rect;
    painter.rect_filled(rect, 4.0, pal.paper);
    let navigating = navigate(ui, se, &resp);
    let origin = rect.center() + se.pan;
    let zoom = se.zoom;
    let to_mm = move |s: egui::Pos2| p((s.x - origin.x) / zoom, (s.y - origin.y) / zoom);
    let to_screen = move |q: P| pos2(origin.x + q.x * zoom, origin.y + q.y * zoom);
    let painter = painter.with_clip_rect(rect);
    draw_grid(&painter, rect, origin, zoom, &pal);
    let ptr = resp.hover_pos().map(to_mm);
    let step = if se.tool == SymTool::Pin || matches!(se.hit, Some(Hit::Pin(_))) && se.tool == SymTool::Select { GRID } else { DRAW_SNAP };
    let snapped = ptr.map(|q| se.snapped(q, step));

    // Keyboard
    if resp.hovered() || resp.has_focus() {
        let (esc, del, enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Delete), i.key_pressed(Key::Enter)));
        if esc {
            se.cancel();
        }
        if enter && matches!(se.tool, SymTool::Polyline | SymTool::Polygon) && !ui.ctx().egui_wants_keyboard_input() {
            se.finish_polyline(u, false);
        }
        if del && se.tool != SymTool::TextMode && !ui.ctx().egui_wants_keyboard_input() {
            delete_hit(se, u);
        }
        clipboard_events(ui, se, u, ptr);
        if se.tool == SymTool::Select && ui.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(Key::A)) && !ui.ctx().egui_wants_keyboard_input() {
            se.group = symlib::all(u);
        }
        if ui.input(|i| i.modifiers.shift_only() && i.key_pressed(Key::T)) && !ui.ctx().egui_wants_keyboard_input() {
            se.set_tool(if se.tool == SymTool::TextMode { SymTool::Select } else { SymTool::TextMode });
        }
    }
    if crate::gestures::get(ui.ctx()).clicked(crate::gestures::MouseAction::CancelTool, &resp, ui.input(|i| i.modifiers)) {
        if matches!(se.tool, SymTool::Polyline | SymTool::Polygon) && se.points.len() > 1 {
            se.finish_polyline(u, false);
        } else {
            se.cancel();
        }
    }

    // Mouse (not while fingers navigate)
    let clicked = resp.clicked_by(PointerButton::Primary);
    match (se.tool, snapped) {
        _ if navigating => {}
        (SymTool::Select, _) => select_and_menu(ui, se, u, &resp, (to_mm, to_screen), (ptr, clicked)),
        (SymTool::TextMode, _) => {
            let screen = Screen { to_screen: &to_screen, to_world: &to_mm };
            let mut host = SymbolTexts { inst: symbol_preview(u), u };
            se.texts.update(&host);
            let out = se.texts.input(ui, &resp, rect, &screen, &mut host, resp.hovered() || resp.has_focus());
            if out.leave {
                se.set_tool(SymTool::Select);
            }
        }
        (SymTool::Pin, Some(q)) if clicked => {
            add_pin(se, u, q);
        }
        (SymTool::Text, Some(q)) if clicked => {
            let text = if se.text.trim().is_empty() { "Text".to_string() } else { se.text.clone() };
            u.prims.push(Prim::Text { pos: q, text, size: 2.0, anchor: Anchor::Left, angle: None, color:None, width_factor: 1.0 });
            se.hit = Some(Hit::Prim(u.prims.len() - 1));
        }
        (SymTool::AttributeBlock, Some(q)) if clicked => add_block(se, u, q),
        (SymTool::TagField | SymTool::LabelField, Some(q)) if clicked => {
            let kind = if se.tool == SymTool::TagField { FieldKind::Tag } else { FieldKind::Label };
            u.prims.push(Prim::Field { kind, pos: q, size: 2.2, anchor: Anchor::Left, angle: None });
            se.hit = Some(Hit::Prim(u.prims.len() - 1));
        }
        (SymTool::Polyline | SymTool::Polygon | SymTool::Arc | SymTool::HalfCircle, Some(q)) if clicked => {
            se.add_point(u, q, ptr.unwrap_or(q));
            if matches!(se.tool, SymTool::Polyline | SymTool::Polygon) && resp.double_clicked() {
                se.finish_polyline(u, false);
            }
        }
        (SymTool::Line | SymTool::Rect | SymTool::Circle | SymTool::PartPicture, Some(q)) if clicked => match se.start.take() {
            None => se.start = Some(q),
            Some(a) if !a.same(q) => {
                let prim = match se.tool {
                    SymTool::Line => Prim::Line { a, b: q, dashed: Default::default(), color: None, width: 0.0 },
                    SymTool::Rect => Prim::Poly { pts: vec![a, p(q.x, a.y), q, p(a.x, q.y)], closed: true, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
                    SymTool::PartPicture => {
                        let r = openecraft_core::geom::R::from_points(a, q);
                        let corners = [r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)];
                        Prim::PartPicture { source: PictureSource::default(), corners, name: String::new(), data: Default::default() }
                    }
                    _ => Prim::Circle { c: a, r: a.dist(q), fill: false, color:None, width: 0.0, dashed: Default::default(), paint: Default::default() },
                };
                u.prims.push(se.pen.draw(prim));
                se.hit = Some(Hit::Prim(u.prims.len() - 1));
            }
            Some(_) => {}
        },
        _ => {}
    }

    // Drawing
    let mut d = EguiDraw { painter: &painter, origin, zoom: se.zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    let inst = symbol_preview(u);
    let (pins_there, prims_there) = symlib::inputs::shown(u, &se.preview);
    draw_graphics(&mut d, u, &prims_there, &inst);
    if se.tool == SymTool::TextMode {
        let screen = Screen { to_screen: &to_screen, to_world: &to_mm };
        let mut host = SymbolTexts { inst: symbol_preview(u), u };
        se.texts.draw(ui, &painter, &pal, rect, &screen, &mut host);
    } else {
        let still = se.drag.is_none() && se.grip.is_none() && se.turning.is_none() && se.window.is_none();
        if let Some(q) = ptr.filter(|_| se.tool == SymTool::Select && still) {
            draw_hover(ui, se, u, &painter, &pal, to_screen, q);
        }
        draw_handles(ui, se, u, &painter, &pal, to_screen, resp.hover_pos());
    }
    for (i, pin) in u.pins.iter().enumerate() {
        let ink = if se.hit == Some(Hit::Pin(i)) { Ink::Selected } else if pins_there[i] { Ink::Pin } else { Ink::Ghost };
        d.circle(pin.pos, 0.7, 0.2, ink, false);
        d.text(pin.pos + p(1.0, -0.9), &pin.label, 1.6, Anchor::Left, VAnchor::Middle, if pins_there[i] { Ink::CrossRef } else { Ink::Ghost });
    }
    // Previews
    let mut g = EguiDraw { painter: &painter, origin, zoom: se.zoom, pal: &pal, force: Some(Ink::Ghost), mirror: None, textures: None, links: Vec::new() };
    if let (Some(a), Some(q)) = (se.start, snapped) {
        match se.tool {
            SymTool::Line => g.line(a, q, 0.25, Ink::Ghost, false),
            SymTool::Rect | SymTool::PartPicture => g.rect(a, q, 0.25, Ink::Ghost, false),
            SymTool::Circle => g.circle(a, a.dist(q), 0.25, Ink::Ghost, false),
            _ => {}
        }
    }
    if let (Some(q), Some(at)) = (snapped, ptr) {
        draw_points(&mut g, se, q, at);
    }
    // The text mode frames its texts itself.
    if se.tool != SymTool::TextMode {
        draw_selection(se, u, &painter, &pal, to_screen);
    }
    if let (Some(q), true) = (snapped, se.tool != SymTool::Select) {
        let c = pos2(origin.x + q.x * se.zoom, origin.y + q.y * se.zoom);
        painter.circle_stroke(c, 3.0, Stroke::new(1.0, pal.ghost));
    }
    if let Some(q) = ptr {
        painter.text(rect.left_top() + vec2(6.0, 6.0), egui::Align2::LEFT_TOP, format!("x {:.1}  y {:.1} mm", q.x, q.y), egui::FontId::monospace(11.0), pal.frame);
    }
}

/// The grips and the turning handle of the selected element, the one under the pointer
/// `hover` or dragged filled and larger, and the pointer telling what they do.
pub fn draw_handles(ui: &egui::Ui, se: &SymbolEditor, u: &UserSymbol, painter: &egui::Painter, pal: &Palette, to_screen: impl Fn(P) -> Pos2, hover: Option<Pos2>) {
    let h = handles(se, u, to_screen);
    let dragging = se.grip.as_ref().map(|(g, _)| Handle::Grip(g.grip)).or(se.turning.as_ref().map(|_| Handle::Turn));
    let hover_handle = hover.filter(|_| se.drag.is_none() && dragging.is_none()).and_then(|s| h.hit(s));
    h.cursor(ui.ctx(), hover_handle, dragging);
    let turning = se.turning.as_ref().zip(hover).map(|((_, t), s)| (s, t.deg));
    h.draw(painter, (pal.selected, pal.paper), dragging.or(hover_handle), turning);
}

/// The element under the pointer: a connection point, else the text whose drawn area holds `q` (the front one), as on a
/// page, else the nearest graphic within `tol`.
fn element_at(u: &UserSymbol, q: P, tol: f32) -> Option<Hit> {
    let nearest = symlib::hit(u, q, tol);
    if matches!(nearest, Some(Hit::Pin(_))) {
        return nearest;
    }
    let texts = text_fields::symbol::fields(&u.prims, &symbol_preview(u));
    let text = texts.iter().rfind(|t| openecraft_core::geom::inside_polygon(&t.corners, q));
    text.map(|t| Hit::Prim(t.owner as usize)).or(nearest)
}

/// Faint highlight of the element a click would select, as on a page.
fn draw_hover(ui: &egui::Ui, se: &SymbolEditor, u: &UserSymbol, painter: &egui::Painter, pal: &Palette, to_screen: impl Fn(P) -> Pos2, q: P) {
    let Some(hit) = element_at(u, q, 6.0 / se.zoom) else { return };
    ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
    if se.group.contains(&hit) {
        return;
    }
    let text = match hit {
        Hit::Prim(i) => text_fields::symbol::fields(&u.prims[i..=i], &symbol_preview(u)).pop(),
        Hit::Pin(_) => None,
    };
    let corners = match (text, symlib::hit_bounds(u, hit)) {
        (Some(text), _) => text.corners.map(&to_screen),
        (None, Some(b)) => {
            let around = if matches!(hit, Hit::Pin(_)) { b.expand(0.8) } else { b };
            let r = egui::Rect::from_two_pos(to_screen(around.min), to_screen(around.max)).expand(2.0);
            [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
        }
        (None, None) => return,
    };
    let color = pal.selected.gamma_multiply(0.35);
    painter.add(egui::Shape::convex_polygon(corners.to_vec(), color.gamma_multiply(0.3), Stroke::new(1.0, color)));
}

/// The select tool and its right-click menu: a right click on an element selects it first.
fn select_and_menu(ui: &egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol, resp: &egui::Response, to_mm: (impl Fn(Pos2) -> P + Copy, impl Fn(P) -> Pos2 + Copy), (ptr, clicked): (Option<P>, bool)) {
    select(ui, se, u, resp, to_mm, (ptr, clicked));
    if resp.secondary_clicked() {
        if let Some(h) = ptr.and_then(|q| element_at(u, q, 6.0 / se.zoom)) {
            if !se.group.contains(&h) {
                se.group = vec![h];
            }
            se.hit = se.group.last().copied();
        }
    }
    resp.context_menu(|ui| context_menu(ui, se, u, ptr));
}

/// The select tool: the turning handle and the grips of the selected element, else
/// the element or connection point under the pointer, dragged to move it.
pub fn select(ui: &egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol, resp: &egui::Response, (to_mm, to_screen): (impl Fn(Pos2) -> P + Copy, impl Fn(P) -> Pos2 + Copy), (ptr, clicked): (Option<P>, bool)) {
    let tol = 6.0 / se.zoom;
    if resp.drag_started_by(PointerButton::Primary) {
        if let Some(s) = ui.input(|i| i.pointer.press_origin()) {
            let q = to_mm(s);
            // The turning handle and the grips of the selected element first.
            match (se.selected(u), handles(se, u, to_screen).hit(s)) {
                (Some(i), Some(Handle::Turn)) => se.turning = symbol_grips::start_turn(&u.prims[i]).map(|t| (t.clone(), Turn::new(t.pivot, q))),
                (Some(i), Some(Handle::Grip(g))) => se.grip = symbol_grips::grab(&u.prims[i], g).map(|g| (g, None)),
                _ => {
                    let shift = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    se.hit = element_at(u, q, tol);
                    match se.hit {
                        Some(h) if shift => if !se.group.contains(&h) { se.group.push(h) },
                        Some(h) if !se.group.contains(&h) => se.group = vec![h],
                        Some(_) => {}
                        None => {
                            se.window = Some((q, q));
                            if !shift { se.group.clear() }
                        }
                    }
                    se.drag = se.hit.map(|_| se.snapped(q, drag_step(se)));
                }
            }
        }
    }
    if let (Some(i), Some(q)) = (se.selected(u), resp.interact_pointer_pos().map(to_mm)) {
        let snap = se.snap;
        if let Some((g, last)) = &mut se.grip {
            let at = if snap { symlib::snap(q, DRAW_SNAP) } else { q };
            if *last != Some(at) {
                symbol_grips::drag(&mut u.prims[i], g, at);
                *last = Some(at);
            }
        }
        if let Some((t, turn)) = &mut se.turning {
            if let Some(deg) = turn.to(ui.input(|i| i.modifiers.alt), t.pivot, q) {
                symbol_grips::turn(&mut u.prims[i], t, deg);
            }
        }
    }
    if let (Some((_, end)), Some(q)) = (&mut se.window, resp.interact_pointer_pos().map(to_mm)) {
        *end = q;
    }
    if let (Some(last), Some(q)) = (se.drag, resp.interact_pointer_pos().map(to_mm)) {
        let q = se.snapped(q, drag_step(se));
        let d = q - last;
        if d.x != 0.0 || d.y != 0.0 {
            for h in moved(se) {
                symlib::translate_hit(u, h, d);
            }
            se.drag = Some(q);
        }
    }
    if resp.drag_stopped() {
        if let Some((a, b)) = se.window.take() {
            se.group = symlib::within(u, R::from_points(a, b), b.x < a.x);
        }
        se.stop_drag();
    }
    if clicked {
        let hit = ptr.and_then(|q| element_at(u, q, tol));
        let shift = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        match (hit, shift) {
            (Some(h), true) => match se.group.iter().position(|x| *x == h) {
                Some(at) => _ = se.group.remove(at),
                None => se.group.push(h),
            },
            (Some(h), false) => se.group = vec![h],
            (None, false) => se.group.clear(),
            (None, true) => {}
        }
        se.hit = se.group.last().copied();
    }
}

/// The texts, fields and property blocks of the edited symbol in text mode, drawn as on a
/// symbol placed upright (`inst`, [`symbol_preview`]). They have no automatic place to go back
/// to: Discard takes them back to how they were when text mode began.
struct SymbolTexts<'a> {
    u: &'a mut UserSymbol,
    inst: SymbolInst,
}

impl SymbolTexts<'_> {
    fn prim(&mut self, id: u64) -> Option<&mut Prim> {
        self.u.prims.get_mut(id as usize)
    }
}

impl TextHost for SymbolTexts<'_> {
    fn fields(&self) -> Vec<TextField> {
        text_fields::symbol::fields(&self.u.prims, &self.inst)
    }
    fn origin(&self, id: u64) -> P {
        self.u.prims.get(id as usize).map_or(P::default(), text_fields::symbol::origin)
    }
    fn place(&mut self, id: u64, from: P, delta: P) {
        if let Some(prim) = self.prim(id) {
            text_fields::symbol::place(prim, from + delta);
        }
    }
    fn format_of(&self, id: u64) -> Format {
        self.u.prims.get(id as usize).map_or(Format::default(), text_fields::symbol::format_of)
    }
    fn set_format(&mut self, id: u64, f: &Format) {
        if let Some(prim) = self.prim(id) {
            text_fields::symbol::set_format(prim, f);
        }
    }
    fn reset(&mut self, _: u64) {}
    fn resets(&self) -> bool {
        false
    }
    fn grid(&self) -> f32 {
        DRAW_SNAP
    }
    fn keep(&self, id: u64) -> Option<String> {
        self.u.prims.get(id as usize).and_then(|prim| serde_json::to_string(prim).ok())
    }
    fn restore(&mut self, id: u64, kept: &str) {
        if let (Ok(back), Some(prim)) = (serde_json::from_str::<Prim>(kept), self.prim(id)) {
            *prim = back;
        }
    }
}

pub fn add_block(se: &mut SymbolEditor, u: &mut UserSymbol, pos: P) {
    u.prims.push(Prim::PropertyBlock(PropertyBlock {
        rows: vec![BlockRow::Field(FieldKind::FunctionText), BlockRow::Property("part.number".into()), BlockRow::Property("function.manufacturer".into())],
        pos, step: p(0., 3.), size: 2.5, anchor: Anchor::Left, angle: 0., align: BlockAlign::Start, color: None,
    }));
    se.hit = Some(Hit::Prim(u.prims.len() - 1));
}

pub fn add_pin(se: &mut SymbolEditor, u: &mut UserSymbol, pos: P) {
    if !u.pins.iter().any(|pin| pin.pos.same(pos)) {
        u.pins.push(UserPin { pos, label: symlib::next_pin_label(u), internal: false, ..Default::default() });
        se.hit = Some(Hit::Pin(u.pins.len() - 1));
    }
}

/// How a symbol or title block is exported as a drawing, kept for the next export.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DrawingExport {
    /// The drawing keeps its pictures to itself, without files beside it.
    pub pictures_inside: bool,
    /// The drawing of a title block has the page frame and the list of placeholders on a locked layer.
    pub frame: bool,
    /// The drawing has the points of the grid on a locked layer.
    pub grid: bool,
    /// The parts of [`DxfStyle`], for a DXF drawing.
    pub index_colors: bool,
    pub no_line_weights: bool,
    pub utf8: bool,
}

impl DrawingExport {
    pub fn style(&self) -> DxfStyle {
        DxfStyle { index_colors: self.index_colors, no_line_weights: self.no_line_weights, utf8: self.utf8 }
    }
}

impl Default for DrawingExport {
    fn default() -> Self {
        Self { pictures_inside: false, frame: true, grid: false, index_colors: false, no_line_weights: false, utf8: false }
    }
}

/// Asks before a drawing is exported how it holds its `pictures`, when it has some, and with which guides it comes, the
/// page `frame` only for a title block, and how a `dxf` file is written; gives true for Export and false for Cancel.
pub fn drawing_ask(ctx: &egui::Context, title: &str, pictures: bool, frame: bool, dxf: bool, choice: &mut DrawingExport) -> Option<bool> {
    let mut export = None;
    egui::Modal::new(egui::Id::unique("drawing_pictures")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.label(RichText::new(title).strong());
        if pictures {
            let inside = &mut choice.pictures_inside;
            ui.radio_value(inside, false, tr("As files beside the drawing")).on_hover_text(tr("CAD programs show the pictures and can move them"));
            ui.radio_value(inside, true, tr("In one file with placeholders")).on_hover_text(tr("CAD programs show a box in place of a picture, OpenECraft reads the picture back"));
        }
        ui.add_space(4.0);
        ui.label(tr("Guides (not imported)"));
        if frame {
            ui.checkbox(&mut choice.frame, tr("Page frame and placeholders")).on_hover_text(tr("On a locked layer that is not plotted and not imported"));
        }
        ui.checkbox(&mut choice.grid, tr("Grid points")).on_hover_text(tr("On a locked layer that is not plotted and not imported"));
        if dxf {
            ui.add_space(4.0);
            ui.label(tr("For programs that do not read every DXF file"));
            ui.checkbox(&mut choice.index_colors, tr("Colours of the colour index only")).on_hover_text(tr("The nearest of 255 colours instead of the exact one; black and white become the line colour"));
            ui.checkbox(&mut choice.no_line_weights, tr("Without line weights"));
            ui.checkbox(&mut choice.utf8, tr("Texts in UTF-8 (AutoCAD 2007)")).on_hover_text(tr("Otherwise characters beyond ASCII are written as codes, which programs read from AutoCAD 2004 on"));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Export…")).clicked() {
                export = Some(true);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                export = Some(false);
            }
        });
    });
    export
}

/// The file name of the drawing of a symbol without its extension: a name such as "Motor 3/4" is no file name.
pub fn drawing_stem(name: &str) -> String {
    let stem: String = name.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    if stem.is_empty() { "symbol".into() } else { stem }
}

/// The DXF drawing of a symbol with the files of its pictures, written as `choice` says.
pub fn symbol_dxf_files(u: &UserSymbol, choice: DrawingExport, stem: &str, taken: &dyn Fn(&str, &[u8]) -> bool) -> Result<FileSet, String> {
    let pictures = if choice.pictures_inside { Vec::new() } else { openecraft_core::dxf::symbol_pictures(u, stem, taken) };
    let content = openecraft_dwg::dwg::symbol_dxf_2004(u, &pictures, choice.grid, choice.style())?.into_bytes();
    Ok(FileSet { content, beside: pictures.into_iter().map(|f| (f.name, f.bytes)).collect() })
}

/// What the window does after the Symbol editor pane.
#[derive(Default)]
pub struct SymbolsOut {
    /// Messages of what was done, and why something was refused.
    pub told: Vec<Result<String, String>>,
    /// A file to export: its name, the kind of file and the content.
    pub export: Option<(String, (&'static str, &'static str), Vec<u8>)>,
    /// The symbol (key) to export as a DXF drawing.
    pub export_dxf: Option<String>,
    /// A file to choose and import.
    pub open: Option<Purpose>,
    /// The symbol (key) to place on the page.
    pub place: Option<String>,
    /// The format of a block property to edit.
    pub format: Option<String>,
    /// [`Action::EditBuiltin`]: the window knows the pages others hold.
    pub edit_builtin: Option<(String, String)>,
    /// [`Action::Number`]: the window has the plugins, whose command `set_item_number` checks it.
    pub number: Option<(String, String)>,
}

/// The Symbol editor pane. `drawing`: the choices of the last export as a drawing.
#[allow(clippy::too_many_lines)]
pub fn symbol_editor_pane(session: &mut Session, se: &mut SymbolEditor, drawing: &mut DrawingExport, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> SymbolsOut {
    let mut out = SymbolsOut::default();
    if se.drawing_ask.is_some() {
        out.told.extend(drawing_import_ask(session, se, ui.ctx()));
    }
    if se.svg_ask.is_some() {
        if let Some(export) = drawing_ask(ui.ctx(), tr("Symbol"), false, false, false, drawing) {
            let key = se.svg_ask.take().filter(|_| export);
            if let Some(u) = key.and_then(|key| session.prj.symbols.iter().find(|u| u.key == key)) {
                out.export = Some((format!("{}.svg", drawing_stem(&u.name)), (tr("SVG drawing"), "svg"), openecraft_core::symbol_svg::symbol_svg(u, drawing.grid).into_bytes()));
            }
        }
    }
    if se.export_ask.is_some() {
        out.export_dxf = symbol_export_ask(&session.prj, se, drawing, ui.ctx());
    }
    if let Some(step) = delete_ask(&session.prj, se, ui.ctx()) {
        out.told.extend(symbol_step(session, se, step));
    }
    let mut action = None;
    let prj: &Project = &session.prj;
    se.shown(ui.ctx(), ui.ctx().cumulative_frame_nr());
    let mut written = None;
    let generation = session.prj.generation();
    if se.usage.as_ref().is_none_or(|(at, _)| *at != generation) {
        se.usage = Some((generation, std::sync::Arc::new(symlib::usage_counts(prj))));
    }
    let counts = se.usage.as_ref().map(|(_, c)| c.clone()).unwrap_or_default();
    // A built-in symbol stays selected while the pages use it.
    let builtin_sel = se.sel.as_deref().filter(|k| !prj.symbols.iter().any(|u| &u.key == k) && counts.get(*k).is_some_and(|n| *n > 0)).and_then(builtin_def);
    if builtin_sel.is_none() && se.sel.as_ref().map(|k| !prj.symbols.iter().any(|u| &u.key == k)).unwrap_or(true) {
        se.show_symbol(prj.symbols.first().map(|u| u.key.clone()));
    }
    super::remote_ui::kept_note(ui, kept(sections, |l| l.library()));
    ui.scope(|ui| {
        // The properties sit in a side panel the user resizes (egui remembers its width); the canvas takes the
        // room that is left, in width and height.
        let selected = se.sel.as_ref().and_then(|k| prj.symbols.iter().position(|u| &u.key == k));
        let mut edited = selected.map(|si| prj.symbols[si].clone());
        if let (Some(si), Some(u)) = (selected, edited.as_mut()) {
            se.keep_valid(u);
            let (min, default, _) = PROPS_WIDTH;
            let max = props_max(ui.available_width(), ui.spacing().item_spacing.x);
            let panel = egui::Panel::right("symbol_editor_props").resizable(true).default_size(default).size_range(min..=max).show(ui, |ui| {
                let usage = counts.get(&prj.symbols[si].key).copied().unwrap_or(0);
                egui::ScrollArea::vertical().id_salt("symprops").show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    for msg in symlib::problems(u) {
                        ui.colored_label(crate::style::lock(), format!("⚠ {msg}"));
                    }
                    if se.shows_elements() {
                        if let Some(a) = element_properties(ui, prj, se, u) {
                            action = Some(a);
                        }
                        return;
                    }
                    ui_kit::identity_header(ui, Icon::Symbol, &u.name, &tr_fmt!("Placed {}× in the project", usage), None, |_| ());
                    ui.weak(tr("Click an element in the drawing to edit it."));
                    if let Some(n) = ui_kit::card(ui, |ui| symbol_properties(ui, prj, u)) {
                        action = Some(Action::Number(u.key.clone(), n));
                    }
                    if let Some(a) = ui_kit::card(ui, |ui| input_properties(ui, se, u)) {
                        action = Some(a);
                    }
                    let menu = row_menu::actions(ui, "symbol");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled_ui(symlib::problems(u).is_empty(), |ui| icons::text_button(ui, Icon::Markup, tr("Place in schematic"))).inner.clicked() {
                            action = Some(Action::Place(u.key.clone()));
                        }
                        if ui.button(tr("Duplicate")).offered(tr("Duplicate")).clicked() {
                            action = Some(Action::Duplicate(si, prj.symbols[si].key.clone()));
                        }
                        let del = ui.add_enabled_ui(usage == 0, |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.refused(tr("The symbol is placed in the project"));
                        if del.clicked() {
                            action = Some(Action::Delete(si, prj.symbols[si].key.clone()));
                        }
                        if ship_menu(ui, &mut se.ship, &prj.symbols[si].key) {
                            action = Some(Action::SaveShipped(prj.symbols[si].key.clone()));
                        }
                    });
                    menu.end_actions(ui.ctx());
                });
            });
            se.props = panel.response.rect;
        } else if let Some(def) = builtin_sel {
            let (min, default, _) = PROPS_WIDTH;
            let max = props_max(ui.available_width(), ui.spacing().item_spacing.x);
            let panel = egui::Panel::right("symbol_editor_props").resizable(true).default_size(default).size_range(min..=max).show(ui, |ui| {
                if let Some(a) = builtin_properties(ui, prj, def, counts.get(def.key).copied().unwrap_or(0), sections) {
                    action = Some(a);
                }
            });
            se.props = panel.response.rect;
        }
        ui.allocate_ui_with_layout(ui.available_size(), egui::Layout::left_to_right(egui::Align::Min), |ui| {
            // ------------------------------------------------ symbol list
            let list = ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(LIST_WIDTH));
                ui.horizontal_wrapped(|ui| {
                    if icons::text_button(ui, Icon::Plus, tr("New")).clicked() {
                        let mut u = UserSymbol::default();
                        u.key = symlib::new_key(&prj.symbols, &u.name);
                        u.prims.push(Prim::Poly { pts: vec![p(-4.0, -4.0), p(4.0, -4.0), p(4.0, 4.0), p(-4.0, 4.0)], closed: true, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() });
                        u.pins = vec![UserPin { pos: p(0.0, -8.0), label: "1".into(), internal: false, ..Default::default() }, UserPin { pos: p(0.0, 8.0), label: "2".into(), internal: false, ..Default::default() }];
                        u.prims.push(Prim::Line { a: p(0.0, -8.0), b: p(0.0, -4.0), dashed: Default::default(), color: None, width: 0.0 });
                        u.prims.push(Prim::Line { a: p(0.0, 4.0), b: p(0.0, 8.0), dashed: Default::default(), color: None, width: 0.0 });
                        action = Some(Action::Add("new_user_symbol", Box::new(u)));
                    }
                    // Stays open while the search is used; the search has the focus when it opens.
                    let search_id = egui::Id::unique("symed_copy_search");
                    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                    let (copy, _) = egui::containers::menu::MenuButton::new(tr("Copy built-in…")).config(config).ui(ui, |ui| {
                        ui.add(egui::TextEdit::singleline(&mut se.copy_query).id(search_id).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(280.0).min_size(egui::vec2(280.0, 28.0)).align(egui::Align2::LEFT_CENTER));
                        let searching = !se.copy_query.trim().is_empty();
                        let nodes = se.copy_tree();
                        // As high as the tree up to 480 px: the popup's room would cut it to a few rows.
                        egui::ScrollArea::vertical().max_height(480.0).min_scrolled_height(360.0).show(ui, |ui| {
                            if nodes.is_empty() {
                                ui.weak(tr("No symbol found"));
                            }
                            for node in nodes.iter() {
                                if let Some(def) = copy_node(ui, node, &[], searching) {
                                    let mut u = symlib::from_def(def, &prj.symbols);
                                    if u.class.is_empty() {
                                        u.class = letter_codes::class_of_symbol(def).unwrap_or_default().to_string();
                                    }
                                    action = Some(Action::Add("copy_builtin_symbol", Box::new(u)));
                                    ui.close();
                                }
                            }
                        });
                    });
                    if copy.clicked() {
                        ui.memory_mut(|m| m.request_focus(search_id));
                    }
                });
                ui.horizontal(|ui| {
                    ui.menu_button(tr("Import…"), |ui| {
                        if ui.button(tr("Symbol library file…")).on_hover_text(tr("Merge a symbol library file")).clicked() {
                            action = Some(Action::Import);
                            ui.close();
                        }
                        if ui.button(tr("Drawing or image (DXF, DWG, SVG, PNG, JPEG)…")).on_hover_text(tr("Imports a drawing (DXF, DWG, SVG) or a picture (PNG, JPEG) in the size you choose, as a new symbol or into the open one; its connection points are added afterwards")).clicked() {
                            action = Some(Action::FromImage);
                            ui.close();
                        }
                    });
                    ui.add_enabled_ui(!prj.symbols.is_empty(), |ui| {
                        ui.menu_button(tr("Export…"), |ui| {
                            if ui.button(tr("All user symbols as library file")).clicked() {
                                action = Some(Action::Export);
                                ui.close();
                            }
                            let key = se.sel.clone().filter(|key| prj.symbols.iter().any(|u| &u.key == key));
                            if ui.add_enabled(key.is_some(), egui::Button::new(tr("The selected symbol as DXF drawing"))).clicked() {
                                action = key.clone().map(Action::ExportDxf);
                                ui.close();
                            }
                            if ui.add_enabled(key.is_some(), egui::Button::new(tr("The selected symbol as SVG drawing"))).clicked() {
                                action = key.map(Action::ExportSvg);
                                ui.close();
                            }
                        });
                    });
                });
                ui.separator();
                openecraft_ui::ui_kit::segmented_tabs(ui, "symlist_filter", &UsageFilter::ALL.map(|(f, t)| (f, tr(t))), &mut se.filter);
                // The search with its reset at the right.
                let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled_ui(!se.list_query.is_empty(), |ui| icons::button(ui, Icon::Close, tr("Reset filter"))).inner.clicked() {
                        se.list_query.clear();
                    }
                    ui.add(egui::TextEdit::singleline(&mut se.list_query).hint_text(tr("Filter")).desired_width(f32::INFINITY));
                });
                egui::ScrollArea::vertical().id_salt("symlist").max_height(420.0).show(ui, |ui| {
                    let groups = list_groups(prj, &counts, se.filter, &se.list_query);
                    let mut pick = None;
                    for (group, rows) in &groups {
                        ui.label(RichText::new(group).strong());
                        for r in rows {
                            let text = if r.count > 0 { format!("{}  ({}×)", r.name, r.count) } else { r.name.clone() };
                            let text = if r.retired { tr_fmt!("{} (retired)", text) } else { text };
                            let text = if r.builtin { RichText::new(text).italics() } else { RichText::new(text) };
                            let row = ui.selectable_label(se.sel.as_ref() == Some(&r.key), text).opens("symbol", &r.key, se.sel.as_ref() == Some(&r.key));
                            let row = if r.builtin {
                                row.on_hover_text(tr("Built-in symbol: read only. Copy it into the project to change it."))
                            } else if let Some(d) = builtin_def(&r.based_on) {
                                row.on_hover_text(tr_fmt!("Based on the built-in symbol {} ({})", tr(d.name), d.key))
                            } else {
                                row
                            };
                            if row.clicked() {
                                pick = Some(r.key.clone());
                            }
                        }
                    }
                    if let Some(k) = pick {
                        se.show_symbol(Some(k));
                        se.start = None;
                        se.points.clear();
                    }
                    if groups.is_empty() {
                        ui.weak(match se.filter {
                            UsageFilter::All => tr("No user symbols yet. Create one or copy a built-in symbol."),
                            UsageFilter::Used => tr("No symbol is placed in the project"),
                            UsageFilter::Unused => tr("Every symbol of the project is placed"),
                        });
                    }
                });
            });
            se.list = list.response.rect;
            ui.separator();
            if let Some(u) = edited.as_mut() {
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        for group in SymTool::GROUPS {
                            for &(t, icon, label, tip) in group {
                                if icons::toggle_button(ui, icon, tr(label), se.tool == t).on_hover_text(tr(tip)).clicked() {
                                    se.set_tool(t);
                                }
                            }
                            ui.separator();
                        }
                        let snap = icons::toggle_button(ui, Icon::Grid, tr("Snap to grid"), se.snap).on_hover_text(tr("Graphics snap to 0.5 mm, connection points to the 4 mm grid; off: free placement"));
                        if snap.clicked() {
                            se.snap = !se.snap;
                        }
                    });
                    if se.tool == SymTool::Text {
                        ui.horizontal(|ui| {
                            ui.label(tr("Text"));
                            ui.text_edit_singleline(&mut se.text);
                        });
                    }
                    let reserve = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
                    canvas(ui, se, u, canvas_size(ui.available_size(), reserve));
                    // One line whatever the width, so that the room kept for it is the room it takes.
                    let hint = tr("Wheel: zoom · right click: cancel · graphics snap to 0.5 mm, connection points to the 4 mm grid");
                    ui.add(egui::Label::new(RichText::new(hint).weak()).truncate()).on_hover_text(hint);
                });
            }
        });
        if let (Some(si), Some(edited)) = (selected, edited) {
            if !same_symbol(&edited, &prj.symbols[si]) {
                written = Some((si, edited));
            }
        }
    });
    // Typing and dragging in the symbol: an edit that stays open until the gesture ends.
    if let Some((si, edited)) = written {
        if let Err(e) = open_symbol(session, si, edited) {
            out.told.push(Err(e));
        }
    }
    let mut step = None;
    match action {
        Some(Action::Import) => out.open = Some(Purpose::Symbols),
        Some(Action::Export) => {
            let lib = SymbolLibrary { symbols: session.prj.symbols.to_vec() };
            let json = serde_json::to_string_pretty(&lib).unwrap_or_default();
            out.export = Some(("symbols.json".into(), (tr("OpenECraft symbol library"), "json"), json.into_bytes()));
        }
        Some(Action::ExportDxf(key)) => se.export_ask = Some(key),
        Some(Action::ExportSvg(key)) => se.svg_ask = Some(key),
        Some(Action::Place(key)) => out.place = Some(key),
        Some(Action::SaveShipped(key)) => {
            let form = &se.ship;
            let file = symlib::shipped_symbol(&session.prj, &key, Some(&form.key), form.standard, form.category, form.function_kind).and_then(|symbol| openecraft_core::storage::library::shipped_symbol_file(&symbol, form.standard));
            match file {
                Ok((path, bytes)) => {
                    let name = path.rsplit('/').next().unwrap_or_default().to_string();
                    out.export = Some((name, (tr("OpenECraft symbol file"), "json"), bytes));
                }
                Err(e) => out.told.push(Err(e)),
            }
        }
        Some(Action::Duplicate(index, key)) => step = Some(Step::Copy { index, key }),
        Some(Action::Delete(index, key)) if !parts::symbol_users(&session.prj, &key).is_empty() => se.delete_ask = Some((index, key)),
        Some(Action::Delete(index, key)) => step = Some(Step::Remove { index, key }),
        Some(Action::Add(command, symbol)) => step = Some(Step::Add { command, symbol }),
        Some(Action::EditBuiltin(key, name)) => out.edit_builtin = Some((key, name)),
        Some(Action::FallbackImage) => {
            // The picture is chosen later (on the web while the page goes on): the target is the one of now.
            se.picture_target = session.prj.symbols.iter().find(|u| Some(&u.key) == se.sel.as_ref()).and_then(|u| se.selected(u).map(|i| (u.key.clone(), i)));
            out.open = Some(Purpose::SymbolPicture);
        }
        Some(Action::FromImage) => out.open = Some(Purpose::SymbolImage),
        Some(Action::EditFormat(key)) => out.format = Some(key),
        Some(Action::Number(key, number)) => out.number = Some((key, number)),
        Some(Action::Inputs(change)) => step = se.sel.clone().map(|key| Step::Inputs { key, change }),
        None => {}
    }
    if let Some(step) = step {
        out.told.extend(symbol_step(session, se, step));
    }
    out
}

/// Asks how the DXF drawing of a symbol holds its pictures and whether it has the grid. Gives the symbol (key) to
/// export once it is answered.
fn symbol_export_ask(prj: &Project, se: &mut SymbolEditor, choice: &mut DrawingExport, ctx: &egui::Context) -> Option<String> {
    let shown = se.export_ask.as_ref().and_then(|key| prj.symbols.iter().find(|u| &u.key == key));
    let pictures = shown.is_some_and(|u| !openecraft_core::dxf::symbol_pictures(u, "symbol", |_, _| false).is_empty());
    let title = if pictures { tr("Pictures of the symbol") } else { tr("Symbol") };
    let export = drawing_ask(ctx, title, pictures, false, true, choice)?;
    se.export_ask.take().filter(|_| export)
}

/// Asks whether to delete a symbol parts of the project name, and lists them. Gives the step once it is confirmed.
fn delete_ask(prj: &Project, se: &mut SymbolEditor, ctx: &egui::Context) -> Option<Step> {
    const SHOWN: usize = 10;
    let (index, key) = se.delete_ask.clone()?;
    let users = parts::symbol_users(prj, &key);
    let name = prj.symbols.get(index).map_or(key.as_str(), |u| u.name.as_str());
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("confirm_symbol_delete")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(RichText::new(tr_fmt!("Delete the symbol {}?", name)).strong());
        ui.label(tr("These parts of the project name the symbol. Without it the built-in symbol of the kind stands in:"));
        for u in users.iter().take(SHOWN) {
            let mut uses: Vec<String> = u.functions.iter().map(|n| tr_fmt!("Function {}", n)).collect();
            uses.extend(u.symbol.then(|| tr("Symbol").to_string()));
            uses.extend(u.plan_symbol.then(|| tr("Plan symbol").to_string()));
            ui.label(tr_fmt!("{}: {}", u.part, uses.join(", ")));
        }
        if users.len() > SHOWN {
            ui.label(tr_fmt!("and {} more parts", users.len() - SHOWN));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Delete")).clicked() {
                answer = Some(true);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
    });
    let delete = answer?;
    se.delete_ask = None;
    delete.then_some(Step::Remove { index, key })
}

/// Runs a step of the symbol library as one undo step and selects what it shows; a refused step changes nothing. Gives
/// the message to show, or why it was refused.
pub fn symbol_step(session: &mut Session, se: &mut SymbolEditor, step: Step) -> Option<Result<String, String>> {
    let removing = matches!(step, Step::Remove { .. });
    match run_step(session, step) {
        Ok((shown, told)) => {
            match shown {
                Some(key) => se.show_symbol(Some(key)),
                None if removing => se.show_symbol(None),
                None => {}
            }
            told.map(Ok)
        }
        Err(e) => Some(Err(e)),
    }
}

/// Adds the drawing as a new symbol named after its file, unless its settings name another one.
pub fn add_drawing_symbol(session: &mut Session, se: &mut SymbolEditor, ask: DrawingAsk) -> Option<Result<String, String>> {
    let command = ask.command;
    let mut symbol = UserSymbol { name: ask.name.clone(), ..Default::default() };
    ask.scaled().apply_to(&mut symbol);
    symbol.name = symlib::unique_name(&session.prj.symbols, &symbol.library, &symbol.name);
    symbol.key = symlib::new_key(&session.prj.symbols, &symbol.name);
    // Beside the exported symbol: a copy has no place in the manual order and no item number of its own.
    if session.prj.symbols.iter().any(|u| u.library == symbol.library) {
        symbol.sort_key.clear();
    }
    if session.prj.symbols.iter().any(|u| u.number == symbol.number) {
        symbol.number.clear();
    }
    se.open = true;
    let key = symbol.key.clone();
    let told = symbol_step(session, se, Step::Add { command, symbol: Box::new(symbol) });
    se.fit_pending |= se.sel.as_ref() == Some(&key);
    told
}

/// Asks for the size of a drawing or picture and whether it is imported as a new symbol or appended to the open
/// symbol, when that has objects.
fn drawing_import_ask(session: &mut Session, se: &mut SymbolEditor, ctx: &egui::Context) -> Option<Result<String, String>> {
    let mut choice = None;
    let Some(ask) = &mut se.drawing_ask else { return None };
    let mut cancel = false;
    egui::Modal::new(egui::Id::unique("confirm_dxf_import")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.label(RichText::new(&ask.name).strong());
        if ask.parts.scalable() {
            ask.size_rows(ui);
            ui.add_space(8.0);
        }
        if ask.open.is_some() {
            ui.label(tr("The open symbol has objects: import the drawing as a new symbol or append it to the open symbol?"));
            ui.add_space(8.0);
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Import as new symbol")).clicked() {
                choice = Some(true);
            }
            if ask.open.is_some() && ui.button(tr("Append to the open symbol")).clicked() {
                choice = Some(false);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
            }
        });
    });
    if cancel {
        se.drawing_ask = None;
        return None;
    }
    import_asked_drawing(session, se, choice?)
}

/// The answer to the question about a drawing: a `new` symbol, else appended to the open one.
pub fn import_asked_drawing(session: &mut Session, se: &mut SymbolEditor, new: bool) -> Option<Result<String, String>> {
    let mut ask = se.drawing_ask.take()?;
    match ask.open.take().filter(|_| !new) {
        Some(key) => {
            let told = symbol_step(session, se, Step::Append { key, parts: ask.scaled() });
            se.fit_pending = true;
            told
        }
        None => add_drawing_symbol(session, se, ask),
    }
}

#[cfg(test)]
mod tests;
