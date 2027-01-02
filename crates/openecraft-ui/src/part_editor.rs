//! Part widgets: product group tree, tabbed part editor, read only summary with the
//! product picture and previews of the 2D front view and the 3D model.

use openecraft_i18n::{tr, tr_fmt};
use crate::icons::{self, Icon};
use crate::table::{Column, Table};
use openecraft_base::issue::Severity;
use crate::io::{short_name, FileKind};
use crate::row_menu::Offered;
use egui::{vec2, Color32, Pos2, RichText, Sense, Shape, Stroke};
use crate::view_cube::{Action, ViewCube};
use openecraft_parts::vec3::{cross, dot, norm, quarter_turn, sub, view_from, Orbit};
use openecraft_parts::{
    AccessoryList, default_connection_points, distinct_values, parse_mesh, parse_photometry, parse_svg, natural_cmp, ConnectionPoint, Exit, FnKind, FunctionSymbol, FunctionTemplate, Grouping,
    CategoryOrder, Component, Cutout, Discrepancy, LinkKind, Mesh3d, Model2d, MountingData, NoFrontView, Part, PartFilter, PartLink, Photometry, PlacedCutout, Prim2d, RestrictedArea, Restriction, Shared, TopGroup, ENCLOSURE_FACES, MOUNTING_KEYS, PRODUCT_GROUPS,
};
use crate::portal::{group_text, stored_group};
use openecraft_parts::portal::{Attachment, Lifecycle};
use openecraft_parts::symbol_copies::{self, Clash};
use openecraft_parts::{date_from_unix, eplan_variants, productgroups};
use openecraft_dxf::dxf_views::{self, DxfViews, ViewName};
use openecraft_step::Missing;
use std::collections::{BTreeMap, BTreeSet};

/// A part dragged from a part list (parts management, data portal) to be dropped
/// where it is used, e.g. onto a schematic page.
#[derive(Clone, Debug, PartialEq)]
pub struct PartDrag {
    pub number: String,
}

/// A row of a part list that can be dragged as a [`PartDrag`] (when `drag` is on) and
/// still be clicked; the response covers both.
pub fn drag_row(ui: &mut egui::Ui, drag: bool, number: &str, add: impl FnOnce(&mut egui::Ui) -> egui::Response) -> egui::Response {
    if !drag {
        return add(ui);
    }
    let id = ui.make_persistent_id(("part_drag", number));
    let r = ui.dnd_drag_source(id, PartDrag { number: number.to_string() }, add);
    // egui shows a grab cursor over drag sources; the lists keep the normal pointer
    // like the other ones of the editor.
    if r.response.hovered() && !ui.ctx().is_being_dragged(id) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
    }
    r.inner.union(r.response.interact(Sense::click())).on_hover_text(tr("Drag it onto a schematic page to place it, an enclosure also into Enclosures and rooms"))
}

/// Graphics file of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKind {
    /// 2D front view (SVG, DXF).
    Front2d,
    /// 3D model (STL, OBJ, STEP, IGES, Parasolid, IFC, JT, SolidCraft).
    Mesh3d,
    /// 3D model of the mounting plate of an enclosure: the size of its plate.
    MountingPlate,
    /// Light distribution of a luminaire (LDT, IES).
    Photometry,
    /// The maker's macro of the part (a macro file of this program).
    Macro,
    /// Product picture (PNG, JPEG).
    Picture,
}

impl FileKind for ModelKind {
    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            ModelKind::Front2d => (tr("2D front view (SVG, DXF)"), &["svg", "dxf"]),
            ModelKind::Mesh3d | ModelKind::MountingPlate => (tr("3D model (STL, OBJ, STEP, IGES, Parasolid, IFC, JT, SolidCraft)"), &["stl", "obj", "step", "stp", "igs", "iges", "x_t", "x_b", "xmt_txt", "xmt_bin", "ifc", "jt", "sc"]),
            ModelKind::Photometry => (tr("Light distribution (LDT, IES)"), &["ldt", "ies"]),
            ModelKind::Macro => (tr("Macro (JSON)"), &["json"]),
            ModelKind::Picture => (tr("Images (PNG, JPEG)"), &["png", "jpg", "jpeg"]),
        }
    }
}

/// Reads a 3D model by file name extension, with the import settings of 3D data of the
/// user (roadmap F27B.9) and what it lacks of the file.
pub fn parse_model_3d(file: &str, bytes: &[u8]) -> Result<(Mesh3d, Missing), String> {
    parse_model_3d_with(file, bytes, &openecraft_step::import_options())
}

/// Reads a 3D model by file name extension with `options`: STL and OBJ files, which name
/// no unit, are read in the unit of the options.
pub fn parse_model_3d_with(file: &str, bytes: &[u8], options: &openecraft_step::ImportOptions) -> Result<(Mesh3d, Missing), String> {
    let lower = file.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or_default();
    let mesh = match ext {
        "step" | "stp" => return openecraft_step::parse_step_reported(bytes, &|_| false, options),
        "igs" | "iges" => openecraft_step::parse_iges_with(bytes, options),
        "x_t" | "x_b" | "xmt_txt" | "xmt_bin" => openecraft_step::parse_parasolid_with(bytes, options),
        "jt" => openecraft_jt::parse_jt(bytes).map(|mesh| options.finish(mesh)),
        "sc" => openecraft_step::parse_solidcraft_with(bytes, options),
        "stl" => openecraft_parts::parse_stl_in(bytes, options.unit.mm() as f32).map(|mesh| options.finish(mesh)),
        "obj" => openecraft_parts::parse_obj_in(&String::from_utf8_lossy(bytes), options.unit.mm() as f32).map(|mesh| options.finish(mesh)),
        _ => parse_mesh(file, bytes).map(|mesh| options.finish(mesh)),
    };
    mesh.map(|mesh| (mesh, Missing::default()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartTab {
    General,
    Commercial,
    Links,
    Technical,
    Mounting,
    Functions,
    Connections,
    Accessories,
    Graphics,
    Portal,
}

/// The 2D front view a part without one of its own is drawn with: the applications
/// give the drawing of its EPLAN macro (`openecraft_core::symlib::SymbolCache::front_view`),
/// as the panel layout draws it.
pub type FrontView = Box<dyn Fn(&Part) -> Option<Shared<Model2d>>>;

/// The size symbol variants are drawn in: what the applications fit the drawings of [`VariantView`] into.
pub const VARIANT_SIZE: [f32; 2] = [80.0, 60.0];

/// The drawing of a symbol variant of the part with the given number: the applications give it
/// (`openecraft_core::symlib::variant_views`).
pub type VariantView = Box<dyn Fn(&str, &Shared<serde_json::Value>) -> Option<Shared<Model2d>>>;

/// The 2D front view of a part: its own, else the one `front_view` finds.
pub fn front_view_of(part: &Part, front_view: Option<&FrontView>) -> Option<Shared<Model2d>> {
    part.model_2d.clone().or_else(|| front_view.and_then(|find| find(part)))
}

/// The views of the drawing imported last as a front view, to choose from.
pub struct OfferedViews {
    /// Number of the part it was imported for.
    part: String,
    views: Vec<(ViewName, Shared<Model2d>)>,
    chosen: usize,
}

/// What the user asks for the copies of project symbols in the part ([`openecraft_parts::symbol_copies`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolCopies {
    /// Copy the symbols the part names into it.
    Make,
    /// Which symbol the part is placed with where the project has another drawing.
    Use(Clash),
}

/// Editor settings kept between frames.
pub struct EditorState {
    pub tab: PartTab,
    /// Factor of the "Scale" button for imported 3D models.
    pub model_scale: f32,
    /// Connection point placed by clicking into the front view.
    pub point: Option<usize>,
    /// Shown for parts without a 2D front view of their own.
    pub front_view: Option<FrontView>,
    /// The part is only looked at: its tabs open, their fields are off.
    pub read_only: bool,
    /// Draws the symbol variants of the part.
    pub variant_view: Option<VariantView>,
    /// The keys of the symbols the open project has, which the symbol editor can open; none without a project.
    pub symbols: Option<BTreeSet<String>>,
    /// The symbols a function can name: the built-in ones and those of the open project (`openecraft_core::parts::function_symbols`).
    pub function_symbols: Vec<FunctionSymbol>,
    /// The key of the symbol to open in the symbol editor, taken by the application.
    pub edit_symbol: Option<String>,
    /// The application has a dialog that chooses the class of a part.
    pub class_dialog: bool,
    /// The class of the part is to be chosen in that dialog, taken by the application.
    pub choose_class: bool,
    /// The part is one of the open project: copies of its symbols can be made and used.
    pub project_part: bool,
    /// What to do with the copies of symbols in the part, taken by the application.
    pub symbol_copies: Option<SymbolCopies>,
    /// The views of the front view file read last ([`EditorState::offer_views`]).
    pub views: Option<OfferedViews>,
    /// The part whose 3D model gave no front view, and why.
    pub no_front: Option<(String, NoFrontView)>,
}

impl EditorState {
    /// Offers the views of `model`, which is assigned to the part `number`, on its Graphics tab.
    pub fn offer_views(&mut self, number: &str, model: &Model) {
        self.no_front = None;
        if let Model::Front2d(read) = model {
            self.views = (read.views.len() > 1).then(|| OfferedViews { part: number.to_string(), views: read.views.clone(), chosen: 0 });
        }
    }

    /// The tab to draw in `ui`, off for a part only looked at.
    fn tab_in(&self, ui: &mut egui::Ui) -> PartTab {
        if self.read_only {
            ui.disable();
        }
        self.tab
    }
}

impl Default for EditorState {
    fn default() -> Self {
        EditorState { tab: PartTab::General, model_scale: 25.4, point: None, front_view: None, read_only: false, variant_view: None, symbols: None, function_symbols: Vec::new(), edit_symbol: None, class_dialog: false, choose_class: false, project_part: false, symbol_copies: None, views: None, no_front: None }
    }
}

fn choice_row(ui: &mut egui::Ui, id: (&str, &str), label: &str, value: &mut Option<String>, options: &[String], shown: impl Fn(&str) -> String) {
    ui.label(label);
    egui::ComboBox::from_id_salt(id).selected_text(value.as_deref().map_or(tr("(all)").to_string(), &shown)).width(180.0).show_ui(ui, |ui| {
        ui.selectable_value(value, None, tr("(all)"));
        for o in options {
            ui.selectable_value(value, Some(o.clone()), shown(o));
        }
    });
    ui.end_row();
}

/// Filter of a part tree: text, manufacturer, supplier, product group and grouping,
/// followed by the number of shown parts.
pub fn part_filter(ui: &mut egui::Ui, id: &str, parts: &[&Part], f: &mut PartFilter) {
    filter_controls(ui, id, parts, f);
    filter_count(ui, f, parts.iter().filter(|p| f.matches(p)).count(), parts.len());
}

/// [`part_filter`] whose shown parts are counted among `narrow(text)` of a text of the filter (the
/// parts of `parts` that may hold it, as a search index tells), which it returns for the tree.
pub fn part_filter_narrowed<'a>(ui: &mut egui::Ui, id: &str, parts: &[&'a Part], f: &mut PartFilter, narrow: impl FnOnce(&str) -> Vec<&'a Part>) -> Vec<&'a Part> {
    filter_controls(ui, id, parts, f);
    let candidates = narrow(openecraft_parts::search::Query::parse(&f.text).common());
    filter_count(ui, f, candidates.iter().filter(|p| f.matches(p)).count(), parts.len());
    candidates
}

fn filter_count(ui: &mut egui::Ui, f: &PartFilter, shown: usize, all: usize) {
    let count = if f.is_active() { tr_fmt!("{} of {} parts", shown, all) } else { tr_fmt!("{} parts", all) };
    ui.label(RichText::new(count).weak());
}

fn filter_controls(ui: &mut egui::Ui, id: &str, parts: &[&Part], f: &mut PartFilter) {
    ui.horizontal(|ui| {
        let reset = ui.add_enabled_ui(f.is_active(), |ui| icons::button(ui, Icon::Close, tr("Reset filter"))).inner;
        if reset.clicked() {
            f.reset();
        }
        ui.add(egui::TextEdit::singleline(&mut f.text).hint_text(tr("Filter (number, type, manufacturer, text …)")).desired_width(f32::INFINITY)).on_hover_text(tr("All words must be found; AND, OR and NOT in capitals, texts in quotes, * and ? as placeholders"));
    });
    egui::CollapsingHeader::new(tr("Filter criteria")).id_salt((id, "criteria")).show(ui, |ui| {
        egui::Grid::new((id, "filter")).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            choice_row(ui, (id, "manufacturer"), tr("Manufacturer"), &mut f.manufacturer, &distinct_values(parts.iter().copied(), |p| f.makers.shown(&p.manufacturer)), str::to_string);
            choice_row(ui, (id, "supplier"), tr("Supplier"), &mut f.supplier, &distinct_values(parts.iter().copied(), |p| f.makers.shown(&p.supplier)), str::to_string);
            ui.label(tr("Top group"));
            let title = f.top_group.map_or(tr("(all)"), |t| tr(t.title()));
            egui::ComboBox::from_id_salt((id, "top")).selected_text(title).width(180.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut f.top_group, None, tr("(all)"));
                for t in TopGroup::ALL {
                    ui.selectable_value(&mut f.top_group, Some(t), tr(t.title()));
                }
            });
            ui.end_row();
            let top = f.top_group;
            let mut groups = distinct_values(parts.iter().copied().filter(|p| top.is_none_or(|t| t == p.top_group)), |p| &p.group);
            groups.sort_by_cached_key(|g| group_text(g));
            choice_row(ui, (id, "group"), tr("Product group"), &mut f.group, &groups, group_text);
            ui.label(tr("Wall mounting"));
            ui.checkbox(&mut f.wall_mount, tr("Only parts for direct wall mounting"));
            ui.end_row();
            ui.label(tr("Floor mounting"));
            ui.checkbox(&mut f.floor_mount, tr("Only floor-standing parts"));
            ui.end_row();
            ui.label(tr("Group by"));
            egui::ComboBox::from_id_salt((id, "grouping")).selected_text(tr(f.grouping.title())).width(180.0).show_ui(ui, |ui| {
                for g in Grouping::ALL {
                    ui.selectable_value(&mut f.grouping, g, tr(g.title()));
                }
            });
            ui.end_row();
        });
    });
}

/// The levels of the part tree in the order shown: first level (top group, manufacturer
/// or supplier), product group, subgroup ("" for none) and the parts below it.
pub type PartGroups<'a> = Vec<(String, Vec<(String, Vec<(&'a str, Vec<&'a Part>)>)>)>;

/// The parts that pass the filter grouped as it says, the categories of `order` first on
/// every level (the category tree of the user), the others in their own order: top
/// groups as [`TopGroup::ALL`], the rest by their shown name; the parts by number.
pub fn part_groups<'a>(parts: &[&'a Part], filter: &PartFilter, order: &CategoryOrder) -> PartGroups<'a> {
    let (no_group, no_manufacturer, no_supplier) = (tr("(no product group)"), tr("(no manufacturer)"), tr("(no supplier)"));
    let or = |s: &str, empty: &str| if s.is_empty() { empty } else { s }.to_string();
    // Shown by the name, ranked by the name or the code.
    let maker = |m: &'a str, empty: &str| {
        let name = filter.makers.shown(m);
        ((0, or(name, empty)), filter.makers.other(name).unwrap_or(name), "")
    };
    type Subs<'a> = BTreeMap<(usize, &'a str), Vec<&'a Part>>;
    type Groups<'a> = BTreeMap<(usize, String), Subs<'a>>;
    let mut tree: BTreeMap<(usize, usize, String), Groups> = BTreeMap::new();
    for p in parts.iter().copied().filter(|p| filter.matches(p)) {
        // Sorted as shown: product groups in the user's language.
        let raw_group = or(&p.group, no_group);
        let group = group_text(&raw_group);
        let (first, raw_first, sub) = match filter.grouping {
            Grouping::ProductGroup => ((p.top_group as usize, tr(p.top_group.title()).to_string()), p.top_group.title(), p.subgroup.as_str()),
            Grouping::Manufacturer => maker(&p.manufacturer, no_manufacturer),
            Grouping::Supplier => maker(&p.supplier, no_supplier),
        };
        let first = (order.rank(&[raw_first, &first.1]), first.0, first.1);
        let group_key = (order.rank(&[&raw_group, &group]), group);
        let sub_key = (if sub.is_empty() { 0 } else { order.rank(&[sub, &group_text(sub)]) }, sub);
        tree.entry(first).or_default().entry(group_key).or_default().entry(sub_key).or_default().push(p);
    }
    tree.into_iter()
        .map(|((_, _, top), groups)| {
            let groups = groups.into_iter().map(|((_, group), subs)| {
                let subs = subs.into_iter().map(|((_, sub), mut list)| {
                    list.sort_by(|a, b| natural_cmp(&a.number, &b.number));
                    (sub, list)
                });
                (group, subs.collect())
            });
            (top, groups.collect())
        })
        .collect()
}

/// Part tree, grouped as the filter says (product group, manufacturer or supplier), the
/// categories of `order` first. Returns the part number that was double clicked.
pub fn part_tree(ui: &mut egui::Ui, id: &str, parts: &[&Part], filter: &PartFilter, order: &CategoryOrder, selected: &mut Option<String>) -> Option<String> {
    part_tree_with(ui, id, parts, filter, order, selected, false)
}

/// [`part_tree`] whose parts can be dragged out of it as [`PartDrag`] (`drag`).
pub fn part_tree_with(ui: &mut egui::Ui, id: &str, parts: &[&Part], filter: &PartFilter, order: &CategoryOrder, selected: &mut Option<String>, drag: bool) -> Option<String> {
    part_tree_checked(ui, id, parts, filter, order, selected, drag, None, &PartMarks::new())
}

/// The findings of the checks by part number (roadmap F13.9): the worst severity and the messages, for the marks of the
/// part tree.
pub type PartMarks = BTreeMap<String, (Severity, Vec<String>)>;

/// [`part_tree_with`] with a checkbox before every part, for acting on several parts
/// at once (bulk delete); the checked part numbers collect in `checked`. The parts of
/// `marks` get a mark that shows what the checks found.
#[allow(clippy::too_many_arguments)]
pub fn part_tree_checked(
    ui: &mut egui::Ui,
    id: &str,
    parts: &[&Part],
    filter: &PartFilter,
    order: &CategoryOrder,
    selected: &mut Option<String>,
    drag: bool,
    mut checked: Option<&mut BTreeSet<String>>,
    marks: &PartMarks,
) -> Option<String> {
    let tree = part_groups(parts, filter, order);
    let open = if filter.is_active() { Some(true) } else { None };
    let mut activated = None;
    let mut leaf = |ui: &mut egui::Ui, list: &[&Part]| {
        for p in list {
            let is_sel = selected.as_deref() == Some(p.number.as_str());
            let r = ui.horizontal(|ui| {
                if let Some(checked) = checked.as_deref_mut() {
                    let mut on = checked.contains(&p.number);
                    if ui.checkbox(&mut on, "").changed() {
                        if on { checked.insert(p.number.clone()); } else { checked.remove(&p.number); }
                    }
                }
                let r = drag_row(ui, drag, &p.number, |ui| ui.selectable_label(is_sel, if p.is_accessory_list() { &p.description } else { &p.number })).on_hover_text(&p.description).opens(&format!("parts_{id}"), &p.number, is_sel);
                if let Some((severity, messages)) = marks.get(&p.number) {
                    let (icon, color) = match severity {
                        Severity::Error => (Icon::Error, crate::style::error()),
                        Severity::Warning => (Icon::Warning, crate::style::warning()),
                        Severity::Info => (Icon::Info, ui.visuals().weak_text_color()),
                    };
                    let (rect, mark) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                    icons::paint(ui.painter(), rect, icon, color);
                    mark.on_hover_text(messages.join("\n"));
                }
                if p.wall_mountable() {
                    wall_badge(ui);
                }
                if p.floor_standing() {
                    floor_badge(ui);
                }
                r
            });
            let r = r.inner;
            if r.clicked() {
                *selected = Some(p.number.clone());
            }
            if r.double_clicked() {
                activated = Some(p.number.clone());
            }
        }
    };
    let grouping = filter.grouping.title();
    for (top, groups) in &tree {
        let top = top.as_str();
        egui::CollapsingHeader::new(RichText::new(top).strong())
            .id_salt((id, grouping, top))
            .default_open(true)
            .open(open)
            .show(ui, |ui| {
                for (group, subs) in groups {
                    egui::CollapsingHeader::new(group.as_str()).id_salt((id, grouping, top, group.as_str())).open(open).show(ui, |ui| {
                        for (sub, list) in subs {
                            if sub.is_empty() {
                                leaf(ui, list);
                            } else {
                                egui::CollapsingHeader::new(group_text(sub))
                                    .id_salt((id, grouping, top, group.as_str(), *sub))
                                    .open(open)
                                    .show(ui, |ui| leaf(ui, list));
                            }
                        }
                    });
                }
            });
    }
    if tree.is_empty() {
        ui.weak(tr("No parts found."));
    }
    activated
}

fn text_row(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY));
    ui.end_row();
}

/// The class of the part: its code, its name and the classification system.
fn class_row(ui: &mut egui::Ui, part: &mut Part, state: &mut EditorState) {
    ui.label(tr("Class"));
    ui.horizontal(|ui| {
        for (value, width, help) in [(&mut part.class.code, 90.0, tr("Code of the class")), (&mut part.class.name, 190.0, tr("Class name")), (&mut part.class.system, 90.0, tr("Classification system"))] {
            ui.add(egui::TextEdit::singleline(value).desired_width(width).hint_text(help)).on_hover_text(help);
        }
        if state.class_dialog && ui.button(tr("Choose class…")).clicked() {
            state.choose_class = true;
        }
    });
    ui.end_row();
}

/// A typed value edited as text (holes, cutouts): kept as typed while it cannot be
/// read, shown in red.
fn typed_text_row(ui: &mut egui::Ui, part: &str, label: &str, data: &mut MountingData, key: &str, hint: &str) {
    ui.label(label);
    let id = ui.make_persistent_id(("mounting_data", part, key));
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| data.get(key).unwrap_or_default());
    let ok = text.trim().is_empty() || MountingData::default().set(key, &text);
    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY).hint_text(hint).text_color_opt((!ok).then_some(Color32::from_rgb(220, 60, 60))));
    let ok = text.trim().is_empty() || MountingData::default().set(key, &text);
    if r.changed() && ok {
        data.set(key, &text);
    }
    if r.has_focus() || !ok {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    ui.end_row();
}

const HOLES_HINT: &str = "M4: 6,8; 42,8";
/// A handle, and a placement area with its size ([`openecraft_parts::PartPoint`]).
const POINTS_HINT: &str = "handle foot 10/95/0; receiver front 0/0/60 45 x 90";
const CUTOUT_HINT: &str = "Ø22.5; 92 x 92 @ 0/-6.5 R3 15°";

/// Typed mounting data: clearances, holes, cutouts, power loss, fastening.
fn mounting_data(ui: &mut egui::Ui, part: &mut Part) {
    let number = part.number.clone();
    let moved = part.tech_data.lines().filter(|l| l.split_once(':').is_some_and(|(k, _)| MOUNTING_KEYS.iter().any(|m| m.eq_ignore_ascii_case(k.trim())) || k.trim().eq_ignore_ascii_case("Clearance"))).count();
    if moved > 0 && ui.button(tr_fmt!("Take {} values from the technical data", moved)).on_hover_text(tr("Moves lines such as Power loss: 3 W into the typed fields")).clicked() {
        part.migrate_tech_data();
    }
    let m = &mut part.mounting_data;
    egui::Grid::new("pmd").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        num_row(ui, tr("Clearance top"), &mut m.clearance_top, " mm");
        num_row(ui, tr("Clearance bottom"), &mut m.clearance_bottom, " mm");
        num_row(ui, tr("Clearance left"), &mut m.clearance_left, " mm");
        num_row(ui, tr("Clearance right"), &mut m.clearance_right, " mm");
        num_row(ui, tr("Clearance front"), &mut m.clearance_front, " mm");
        num_row(ui, tr("EMC clearance"), &mut m.emc_clearance, " mm");
        num_row(ui, tr("Service space"), &mut m.service_space, " mm");
        num_row(ui, tr("Outside the face"), &mut m.outside, " mm");
        num_row(ui, tr("Power loss"), &mut m.power_loss, " W");
        typed_text_row(ui, &number, tr("Mounting holes"), m, "Mounting holes", HOLES_HINT);
        typed_text_row(ui, &number, tr("Mounting points"), m, "Mounting points", POINTS_HINT);
        typed_text_row(ui, &number, tr("Door cutout"), m, "Door cutout", CUTOUT_HINT);
        typed_text_row(ui, &number, tr("Front cutout"), m, "Front cutout", CUTOUT_HINT);
        typed_text_row(ui, &number, tr("Cutout"), m, "Cutout", CUTOUT_HINT);
        text_row(ui, tr("Fastening"), &mut m.fastening);
        text_row(ui, tr("Faces"), &mut m.faces);
        text_row(ui, tr("Collision class"), &mut m.collision_class);
        text_row(ui, tr("Terminal type"), &mut m.terminal_type);
        ui.label(tr("Wall mounting"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut m.wall_mount, tr("Mounted directly on the wall or ceiling of a room"));
            if m.wall_mount {
                wall_badge(ui);
            }
        });
        ui.end_row();
        ui.label(tr("Floor mounting"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut m.floor_mount, tr("Stands on the floor of a room"));
            if m.floor_mount {
                floor_badge(ui);
            }
        });
        ui.end_row();
    });
    // The preview above the tables: side by side they are wider than the window.
    ui.add_space(6.0);
    mounting_preview(ui, part, vec2(240.0, 200.0));
    ui.weak(tr("Where the cutouts are: the centre from the middle of the front view (x to the right, y down), the turn counter-clockwise."));
    ui.label(RichText::new(tr("Cutouts")).strong());
    cutout_table(ui, "pcut", &mut part.mounting_data.cutouts);
    ui.label(RichText::new(tr("Door cutouts")).strong().color(DOOR_CUTOUT)).on_hover_text(tr("In the door, when they differ from the cutouts"));
    cutout_table(ui, "pdcut", &mut part.mounting_data.door_cutouts);
    ui.label(RichText::new(tr("Front cutouts")).strong().color(FRONT_CUTOUT)).on_hover_text(tr("In the door in front of the part when it is mounted on the mounting plate"));
    cutout_table(ui, "pfcut", &mut part.mounting_data.front_cutouts);
    if openecraft_parts::is_enclosure_body(part) || !part.mounting_data.restricted.is_empty() {
        restricted_table(ui, &mut part.mounting_data.restricted);
    }
}

/// Title of an enclosure face by its key ([`openecraft_parts::ENCLOSURE_FACES`]).
fn face_title(key: &str) -> &'static str {
    match key {
        "plate" => tr("Mounting plate"),
        "door" => tr("Door"),
        "left" => tr("Left side"),
        "right" => tr("Right side"),
        "rear" => tr("Rear wall"),
        "roof" => tr("Roof"),
        _ => tr("Bottom"),
    }
}

/// The restricted areas of an enclosure part: kind, face, place and size.
fn restricted_table(ui: &mut egui::Ui, list: &mut Vec<RestrictedArea>) {
    let header = egui::CollapsingHeader::new(RichText::new(tr_fmt!("Restricted areas: {}", list.len())).strong()).id_salt("prestricted");
    header.show(ui, |ui| {
        ui.weak(tr("Areas of the enclosure kept free of devices (placing) or of cutouts and holes (cut-out); place and size in the coordinates of the face, as its items have them."));
        let mut remove = None;
        let cols = [
            Column::new("kind", tr("Kind")),
            Column::new("face", tr("Face")),
            Column::new("x", "X"),
            Column::new("y", "Y"),
            Column::new("w", tr("Width")),
            Column::new("h", tr("Height")),
            Column::new("actions", "").fixed(32.0),
        ];
        let mut table = Table::new(ui, "prestricted_grid", &cols).max_height(260.0);
        let kind_title = |k: Restriction| if k == Restriction::Placing { tr("Placing") } else { tr("Cut-out") };
        let xs: Vec<String> = list.iter().map(|a| format!("{:.1}", a.x)).collect();
        let ys: Vec<String> = list.iter().map(|a| format!("{:.1}", a.y)).collect();
        let ws: Vec<String> = list.iter().map(|a| format!("{:.1}", a.w)).collect();
        let hs: Vec<String> = list.iter().map(|a| format!("{:.1}", a.h)).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => list.iter().take(500).map(|a| kind_title(a.kind)).collect(),
                    1 => list.iter().take(500).map(|a| face_title(&a.face)).collect(),
                    2 => xs.iter().take(500).map(String::as_str).collect(),
                    3 => ys.iter().take(500).map(String::as_str).collect(),
                    4 => ws.iter().take(500).map(String::as_str).collect(),
                    5 => hs.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, list.iter().map(|a| kind_title(a.kind))),
                1 => table.fit_content(ui, col, list.iter().map(|a| face_title(&a.face))),
                2 => table.fit_content(ui, col, xs.iter().map(String::as_str)),
                3 => table.fit_content(ui, col, ys.iter().map(String::as_str)),
                4 => table.fit_content(ui, col, ws.iter().map(String::as_str)),
                5 => table.fit_content(ui, col, hs.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..list.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => kind_title(list[i].kind),
                    1 => face_title(&list[i].face),
                    2 => xs[i].as_str(),
                    3 => ys[i].as_str(),
                    4 => ws[i].as_str(),
                    5 => hs[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        table.hold_order(ui, &mut order);
        table.show(ui, order.len(), |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let a = &mut list[i];
            row.col(|ui| {
                let w = ui.available_width().max(40.0);
                egui::ComboBox::from_id_salt(("prestricted_kind", i)).selected_text(kind_title(a.kind)).width(w).show_ui(ui, |ui| {
                    for k in [Restriction::Placing, Restriction::Cutout] {
                        ui.selectable_value(&mut a.kind, k, kind_title(k));
                    }
                });
            });
            row.col(|ui| {
                let w = ui.available_width().max(40.0);
                egui::ComboBox::from_id_salt(("prestricted_face", i)).selected_text(face_title(&a.face)).width(w).show_ui(ui, |ui| {
                    for f in ENCLOSURE_FACES {
                        if ui.selectable_label(a.face == f, face_title(f)).clicked() {
                            a.face = f.to_string();
                        }
                    }
                });
            });
            for v in [&mut a.x, &mut a.y] {
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        ui.add(egui::DragValue::new(v).speed(0.5).range(-5000.0..=5000.0).clamp_existing_to_range(false).suffix(" mm"));
                    });
                });
            }
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(cutout_size(&mut a.w));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(cutout_size(&mut a.h));
                });
            });
            row.col(|ui| {
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    remove = Some(i);
                }
            });
        });
        if let Some(i) = remove {
            list.remove(i);
        }
        if icons::text_button(ui, Icon::Plus, tr("Add restricted area")).clicked() {
            list.push(RestrictedArea { face: "plate".into(), w: 50.0, h: 50.0, ..Default::default() });
        }
    });
}

fn cutout_size(v: &mut f32) -> egui::DragValue<'_> {
    egui::DragValue::new(v).speed(0.5).range(0.1..=5000.0).clamp_existing_to_range(false).suffix(" mm")
}

/// The cutouts of a list with their shape, size, place, turn and corner radius.
fn cutout_table(ui: &mut egui::Ui, id: &str, list: &mut Vec<PlacedCutout>) {
    let mut remove = None;
    if !list.is_empty() {
        let cols = [
            Column::new("shape", tr("Shape")),
            Column::new("w", tr("Width / Ø")),
            Column::new("h", tr("Height")),
            Column::new("x", "X"),
            Column::new("y", "Y"),
            Column::new("angle", tr("Angle")),
            Column::new("radius", tr("Corner radius")),
            Column::new("actions", "").fixed(32.0),
        ];
        let mut table = Table::new(ui, ("cutout_table", id), &cols).max_height(240.0);
        let nums: Vec<[String; 6]> = list.iter().map(|c| {
            let [w, h] = c.size();
            let round = matches!(c.shape, Cutout::Round { .. });
            [
                format!("{w:.1}"),
                if round { String::new() } else { format!("{h:.1}") },
                format!("{:.1}", c.offset[0]),
                format!("{:.1}", c.offset[1]),
                if round { String::new() } else { format!("{:.1}", c.angle) },
                if round { String::new() } else { format!("{:.1}", c.radius) },
            ]
        }).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => list.iter().take(500).map(|c| if matches!(c.shape, Cutout::Round { .. }) { tr("Round") } else { tr("Rectangular") }).collect(),
                    1..=6 => nums.iter().take(500).map(|n| n[col - 1].as_str()).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, list.iter().map(|c| if matches!(c.shape, Cutout::Round { .. }) { tr("Round") } else { tr("Rectangular") })),
                1..=6 => table.fit_content(ui, col, nums.iter().map(|n| n[col - 1].as_str())),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..list.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => if matches!(list[i].shape, Cutout::Round { .. }) { tr("Round") } else { tr("Rectangular") },
                    1..=6 => nums[i][sort.column - 1].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        table.hold_order(ui, &mut order);
        table.show(ui, order.len(), |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let c = &mut list[i];
            let mut round = matches!(c.shape, Cutout::Round { .. });
            let was = round;
            row.col(|ui| {
                let w = ui.available_width().max(40.0);
                egui::ComboBox::from_id_salt((id, "shape", i)).selected_text(if round { tr("Round") } else { tr("Rectangular") }).width(w).show_ui(ui, |ui| {
                    ui.selectable_value(&mut round, true, tr("Round"));
                    ui.selectable_value(&mut round, false, tr("Rectangular"));
                });
            });
            if round != was {
                let [w, h] = c.size();
                c.shape = if round { Cutout::Round { d: w.min(h) } } else { Cutout::Rect { w, h } };
            }
            match &mut c.shape {
                Cutout::Round { d } => {
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            ui.add(cutout_size(d));
                        });
                    });
                    row.col(|_| {});
                }
                Cutout::Rect { w, h } => {
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            ui.add(cutout_size(w));
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            ui.add(cutout_size(h));
                        });
                    });
                }
            }
            for v in &mut c.offset {
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        ui.add(egui::DragValue::new(v).speed(0.5).range(-5000.0..=5000.0).clamp_existing_to_range(false).suffix(" mm"));
                    });
                });
            }
            if round {
                row.col(|_| {});
                row.col(|_| {});
            } else {
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        ui.add(egui::DragValue::new(&mut c.angle).speed(1.0).range(-360.0..=360.0).clamp_existing_to_range(false).suffix("°"));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        ui.add(egui::DragValue::new(&mut c.radius).speed(0.25).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" mm"));
                    });
                });
            }
            row.col(|ui| {
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        list.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Add cutout")).clicked() {
        list.push(PlacedCutout::centered(Cutout::Rect { w: 50.0, h: 50.0 }));
    }
}

/// Colour of the door cutouts in the previews.
const DOOR_CUTOUT: Color32 = Color32::from_rgb(220, 120, 30);

/// Colour of the front cutouts (in the door in front of a part on the plate) in the previews.
const FRONT_CUTOUT: Color32 = Color32::from_rgb(40, 160, 90);

/// The cutouts the previews draw with their colour and dash length: the part's cutouts
/// (dashed, `color`), its own door cutouts (dotted, orange) and its front cutouts (long
/// dashes, green).
fn preview_cutouts(part: &Part, color: Color32) -> [(Vec<PlacedCutout>, Color32, f32); 3] {
    let md = &part.mounting_data;
    [(part.cutouts(false), color, 5.0), (md.door_cutouts.clone(), DOOR_CUTOUT, 2.0), (md.front_cutouts.clone(), FRONT_CUTOUT, 9.0)]
}

/// The cutouts of [`preview_cutouts`] in a front view drawn with `map` (part mm to screen).
fn paint_cutouts(painter: &egui::Painter, part: &Part, map: &dyn Fn([f32; 2]) -> Pos2, color: Color32) {
    let (w, h) = (part.width, part.height);
    for (list, color, dash) in preview_cutouts(part, color) {
        for c in list {
            let mut pts: Vec<Pos2> = c.outline(w, h).into_iter().map(map).collect();
            if let Some(first) = pts.first().copied() {
                pts.push(first);
            }
            painter.extend(Shape::dashed_line(&pts, Stroke::new(1.2, color), dash, 3.0));
        }
    }
}

/// Front view of a part with its mounting holes and cutouts.
fn mounting_preview(ui: &mut egui::Ui, part: &Part, size: egui::Vec2) {
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let visuals = ui.visuals();
    painter.rect_filled(resp.rect, 4.0, visuals.extreme_bg_color);
    let Some([w, h, _]) = part.size() else {
        painter.text(resp.rect.center(), egui::Align2::CENTER_CENTER, tr("no mounting data"), egui::FontId::proportional(12.0), visuals.weak_text_color());
        return;
    };
    // Holes and cutouts may lie beyond the outline (lugs of rail devices).
    let mut lo = [0.0f32, 0.0f32];
    let mut hi = [w, h];
    let mut include = |q: [f32; 2]| {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    };
    part.mounting_data.holes.iter().for_each(|q| include(*q));
    preview_cutouts(part, Color32::TRANSPARENT).into_iter().flat_map(|(list, ..)| list).flat_map(|c| c.outline(w, h)).for_each(&mut include);
    let zoom = ((size.x - 24.0) / (hi[0] - lo[0])).min((size.y - 24.0) / (hi[1] - lo[1]));
    let origin = resp.rect.center() - vec2(lo[0] + hi[0], lo[1] + hi[1]) * zoom / 2.0;
    let map = |q: [f32; 2]| origin + vec2(q[0], q[1]) * zoom;
    let ink = visuals.text_color();
    painter.rect_filled(egui::Rect::from_two_pos(map([0.0, 0.0]), map([w, h])), 0.0, visuals.widgets.inactive.bg_fill);
    painter.rect_stroke(egui::Rect::from_two_pos(map([0.0, 0.0]), map([w, h])), 0.0, Stroke::new(1.0, ink), egui::StrokeKind::Middle);
    let accent = Color32::from_rgb(40, 110, 230);
    paint_cutouts(&painter, part, &map, accent);
    let hole: f32 = part.mounting_data.hole_thread.trim_start_matches(['Ø', 'M']).replace(',', ".").parse().unwrap_or(4.0);
    for q in &part.mounting_data.holes {
        painter.circle_stroke(map(*q), (hole / 2.0 * zoom).max(2.0), Stroke::new(1.2, ink));
    }
}

/// Marking of parts that stand on the floor of a room (part trees, editor, summary).
pub fn floor_badge(ui: &mut egui::Ui) {
    let color = Color32::from_rgb(120, 100, 40);
    ui.label(RichText::new(tr("FLOOR")).small().strong().color(Color32::WHITE).background_color(color))
        .on_hover_text(tr("Stands on the floor of a room, like pumps, tanks and compressors"));
}

/// Marking of parts that are mounted directly on a room wall (part trees, editor,
/// summary).
pub fn wall_badge(ui: &mut egui::Ui) {
    let color = Color32::from_rgb(40, 140, 120);
    ui.label(RichText::new(tr("WALL")).small().strong().color(Color32::WHITE).background_color(color))
        .on_hover_text(tr("Can be mounted directly on the wall or ceiling of a room, without a rail"));
}

fn num_row(ui: &mut egui::Ui, label: &str, value: &mut f32, suffix: &str) {
    ui.label(label);
    ui.add(egui::DragValue::new(value).speed(0.1).range(0.0..=1.0e7).clamp_existing_to_range(false).suffix(suffix));
    ui.end_row();
}

/// What the part editor offers of the other parts of its list.
#[derive(Clone, Debug, Default)]
pub struct KnownParts {
    /// The part numbers, without the accessory lists.
    pub numbers: Vec<String>,
    /// Those of them that are accessories: what an accessory list can hold.
    pub accessories: BTreeSet<String>,
    /// The accessory lists: their names by their keys.
    pub lists: BTreeMap<String, String>,
}

impl KnownParts {
    /// Of `parts`, the summaries of a database do.
    pub fn of<'a>(parts: impl IntoIterator<Item = &'a Part>) -> KnownParts {
        let mut known = KnownParts::default();
        for p in parts {
            if p.is_accessory_list() {
                known.lists.insert(p.number.clone(), p.description.clone());
                continue;
            }
            if p.accessory {
                known.accessories.insert(p.number.clone());
            }
            known.numbers.push(p.number.clone());
        }
        known
    }
}

/// A new accessory list to be named and filled in the part editor.
pub fn new_accessory_list(key: String) -> Part {
    openecraft_parts::accessory::new_list(key, tr("New accessory list"))
}

/// The positions of an accessory list: how it is inserted and the accessories in it, one edit for every part
/// that refers to it.
fn accessory_list_tab(ui: &mut egui::Ui, part: &mut Part, known: &KnownParts) {
    ui.weak(tr("A shared accessory list: every part that refers to it gets what is changed here. It holds accessories only."));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(tr("Name"));
        ui.add(crate::ui_kit::text_field(ui, &mut part.description, 240.0));
    });
    if known.lists.iter().any(|(key, name)| *key != part.number && name.trim().to_lowercase() == part.description.trim().to_lowercase()) {
        ui.colored_label(Color32::from_rgb(220, 60, 60), tr_fmt!("Another accessory list has the name {}", part.description.trim()));
    }
    let mut complete = part.accessory_list == AccessoryList::Complete;
    if ui.checkbox(&mut complete, tr("Insert the list complete")).on_hover_text(tr("A part that requires the list brings all its accessories; otherwise one of them has to be chosen")).changed() {
        part.accessory_list = if complete { AccessoryList::Complete } else { AccessoryList::Choice };
    }
    let mut remove = None;
    egui::Grid::new("plist").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
        for (i, c) in part.components.iter_mut().enumerate() {
            let color = if known.accessories.contains(&c.number) { ui.visuals().text_color() } else { Color32::from_rgb(220, 60, 60) };
            ui.label(RichText::new(&c.number).monospace().color(color));
            ui.add(egui::DragValue::new(&mut c.quantity).speed(0.1).range(1.0..=9999.0).fixed_decimals(0).clamp_existing_to_range(false).prefix("× "));
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        part.components.remove(i);
    }
    let mut add = None;
    egui::ComboBox::from_id_salt("listacc").selected_text(tr("➕ Add accessory")).width(240.0).show_ui(ui, |ui| {
        for n in &known.accessories {
            if !part.components.iter().any(|c| &c.number == n) && ui.selectable_label(false, n).clicked() {
                add = Some(n.clone());
            }
        }
    });
    if let Some(n) = add {
        part.components.push(Component { number: n, quantity: 1.0 });
    }
}

/// Tabbed editor for one part. `known` are the parts it can refer to, `duplicate`
/// marks the part number as already used. Returns a requested model import.
pub fn part_editor(ui: &mut egui::Ui, part: &mut Part, state: &mut EditorState, known: &KnownParts, duplicate: bool) -> Option<ModelKind> {
    let all_numbers = known.numbers.as_slice();
    let mut request = None;
    ui.horizontal_wrapped(|ui| {
        for (t, name) in [
            (PartTab::General, tr("General")),
            (PartTab::Commercial, tr("Prices / other")),
            (PartTab::Links, tr("Links")),
            (PartTab::Technical, tr("Technical data")),
            (PartTab::Mounting, tr("Mounting data")),
            (PartTab::Functions, tr("Function template")),
            (PartTab::Connections, tr("Connection points")),
            (PartTab::Accessories, tr("Accessories")),
            (PartTab::Graphics, tr("Graphics")),
            (PartTab::Portal, tr("Data portal")),
        ] {
            ui.selectable_value(&mut state.tab, t, name);
        }
    });
    ui.separator();
    egui::ScrollArea::vertical().id_salt("part_editor").auto_shrink([false, false]).show(ui, |ui| match state.tab_in(ui) {
        PartTab::General => {
            egui::Grid::new("pg").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Part number"));
                ui.vertical(|ui| {
                    // The key of an accessory list is what the parts refer to: only its name is edited.
                    ui.add_enabled(!part.is_accessory_list(), egui::TextEdit::singleline(&mut part.number).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
                    if duplicate {
                        ui.colored_label(Color32::from_rgb(220, 60, 60), tr("Part number already exists"));
                    }
                });
                ui.end_row();
                text_row(ui, tr("Type number"), &mut part.type_number);
                text_row(ui, tr("Order number"), &mut part.order_number);
                text_row(ui, tr("Manufacturer"), &mut part.manufacturer);
                text_row(ui, tr("Supplier"), &mut part.supplier);
                ui.label(tr("Description"));
                ui.add(egui::TextEdit::multiline(&mut part.description).desired_rows(2).desired_width(f32::INFINITY));
                ui.end_row();
                ui.label(tr("Product top group"));
                egui::ComboBox::from_id_salt("top").selected_text(tr(part.top_group.title())).show_ui(ui, |ui| {
                    for t in TopGroup::ALL {
                        ui.selectable_value(&mut part.top_group, t, tr(t.title()));
                    }
                });
                ui.end_row();
                ui.label(tr("Product group"));
                ui.horizontal(|ui| {
                    group_field(ui, "group_text", &mut part.group, productgroups::known_groups());
                    let own: Vec<&'static str> = PRODUCT_GROUPS.iter().map(|(g, _)| *g).collect();
                    group_choice(ui, "grp", &mut part.group, &own, productgroups::GROUPS);
                });
                ui.end_row();
                ui.label(tr("Product subgroup"));
                ui.horizontal(|ui| {
                    group_field(ui, "subgroup_text", &mut part.subgroup, productgroups::known_subgroups(&part.group));
                    let own = PRODUCT_GROUPS.iter().find(|(g, _)| *g == part.group).map(|(_, s)| *s).unwrap_or(&[]);
                    group_choice(ui, "sub", &mut part.subgroup, own, productgroups::SUBGROUPS);
                });
                ui.end_row();
                class_row(ui, part, state);
                ui.label(tr("Identifier"));
                ui.add(egui::TextEdit::singleline(&mut part.identifier).desired_width(50.0))
                    .on_hover_text(tr("Identifying letter of devices using this part (K, Q, S …)"));
                ui.end_row();
                text_row(ui, tr("ERP number"), &mut part.erp_number);
                text_row(ui, tr("PDM number"), &mut part.pdm_number);
                ui.label(tr("Note"));
                ui.add(egui::TextEdit::multiline(&mut part.note).desired_rows(2).desired_width(f32::INFINITY));
                ui.end_row();
                ui.label(tr("Other languages")).on_hover_text(tr("A project shows the texts in its language; without one those above."));
                other_languages(ui, part);
                ui.end_row();
                if !part.picture.is_empty() {
                    ui.label(tr("Picture"));
                    ui.horizontal(|ui| {
                        part_picture(ui, part, 120.0);
                        if icons::button(ui, Icon::Delete, tr("Remove picture")).clicked() {
                            part.picture.clear();
                        }
                    });
                    ui.end_row();
                }
            });
        }
        PartTab::Commercial => {
            egui::Grid::new("pc").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Price"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut part.price).speed(0.1).range(0.0..=1.0e7).clamp_existing_to_range(false).fixed_decimals(2));
                    ui.add(egui::TextEdit::singleline(&mut part.currency).desired_width(40.0));
                });
                ui.end_row();
                ui.label(tr("Price unit"));
                ui.add(egui::DragValue::new(&mut part.price_unit).range(1..=100000).clamp_existing_to_range(false)).on_hover_text(tr("The price refers to this many units"));
                ui.end_row();
                ui.label(tr("Further prices")).on_hover_text(tr("Prices of the lists in other currencies. No price is converted: a project shows a part without a price in its currency as not priced."));
                further_prices(ui, part);
                ui.end_row();
                ui.label(tr("Packaging quantity"));
                ui.add(egui::DragValue::new(&mut part.pack_quantity).range(1..=100000).clamp_existing_to_range(false));
                ui.end_row();
                ui.label(tr("Quantity unit"));
                ui.add(egui::TextEdit::singleline(&mut part.quantity_unit).desired_width(60.0));
                ui.end_row();
                text_row(ui, tr("Certificates"), &mut part.certificates);
            });
        }
        PartTab::Links => {
            ui.weak(tr("Links to the manufacturer's pages and files: product page, manuals, certificates, 3D models, EPLAN data (EDZ), device descriptions. The files stay on the manufacturer's site and are always current."));
            ui.add_space(4.0);
            egui::Grid::new("pl").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                text_row(ui, tr("Datasheet (URL)"), &mut part.datasheet);
            });
            crate::links::link(ui, tr("Open datasheet"), &part.datasheet);
            ui.add_space(6.0);
            links_editor(ui, "plinks", &mut part.links);
            if !part.discrepancies.is_empty() {
                ui.add_space(8.0);
                discrepancies_list(ui, &part.discrepancies);
            }
        }
        PartTab::Technical => {
            egui::Grid::new("pt").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                text_row(ui, tr("Voltage"), &mut part.voltage);
                text_row(ui, tr("Current"), &mut part.current);
                text_row(ui, tr("Power"), &mut part.power);
                ui.label(tr("Technical data"));
                ui.add(egui::TextEdit::multiline(&mut part.tech_data).desired_rows(5).desired_width(f32::INFINITY));
                ui.end_row();
            });
        }
        PartTab::Mounting => {
            egui::Grid::new("pm").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                num_row(ui, tr("Width"), &mut part.width, " mm");
                num_row(ui, tr("Height"), &mut part.height, " mm");
                num_row(ui, tr("Depth"), &mut part.depth, " mm");
                num_row(ui, tr("Weight"), &mut part.weight, " kg");
                text_row(ui, tr("Mounting"), &mut part.mounting);
                ui.label(tr("Plan symbol"));
                let shown = openecraft_parts::PLAN_SYMBOLS.iter().find(|(k, _)| *k == part.plan_symbol).map_or_else(
                    || if part.plan_symbol.is_empty() { tr("(by its kind)").to_string() } else { part.plan_symbol.clone() },
                    |(_, n)| tr(n).to_string(),
                );
                egui::ComboBox::from_id_salt("planSymbol").selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut part.plan_symbol, String::new(), tr("(by its kind)"));
                    for (k, n) in openecraft_parts::PLAN_SYMBOLS {
                        ui.selectable_value(&mut part.plan_symbol, k.to_string(), tr(n));
                    }
                })
                .response
                .on_hover_text(tr("Symbol of the part on installation plans (IEC 60617-11); by its kind: socket outlet, switch, light … from its subgroup"));
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.label(RichText::new(tr("Mounting data")).strong());
            mounting_data(ui, part);
        }
        PartTab::Functions => {
            functions_tab(ui, part, &state.function_symbols);
            symbol_copies(ui, part, state);
        }
        PartTab::Accessories if part.is_accessory_list() => accessory_list_tab(ui, part, known),
        PartTab::Accessories => {
            ui.weak(tr("Accessories only work together with the parts they fit. A part lists its accessories, an accessory the parts it fits; either side is enough."));
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Accessories of this part")).strong());
            let (mut remove, mut toggle) = (None, None);
            for (i, a) in part.accessories.iter().enumerate() {
                ui.horizontal(|ui| {
                    match known.lists.get(a) {
                        Some(name) => ui.label(tr_fmt!("Accessory list: {}", name)),
                        None => ui.label(RichText::new(a).monospace().color(if all_numbers.contains(a) { ui.visuals().text_color() } else { Color32::from_rgb(220, 60, 60) })),
                    };
                    let mut required = part.required_accessories.contains(a);
                    if ui.checkbox(&mut required, tr("Required")).on_hover_text(tr("The part does not work without it: selecting the part for a device adds it, and the project check reports a device that lacks it")).changed() {
                        toggle = Some(a.clone());
                    }
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(a) = toggle {
                match part.required_accessories.iter().position(|r| *r == a) {
                    Some(i) => drop(part.required_accessories.remove(i)),
                    None => part.required_accessories.push(a),
                }
            }
            if let Some(i) = remove {
                let gone = part.accessories.remove(i);
                part.required_accessories.retain(|r| *r != gone);
            }
            let mut add = None;
            // An accessory cannot hold accessories; those an older file gave it can be removed.
            if part.accessory {
                let text = tr("An accessory cannot have accessories of its own.");
                if part.accessories.is_empty() { ui.weak(text) } else { ui.colored_label(Color32::from_rgb(220, 60, 60), text) };
            } else {
                egui::ComboBox::from_id_salt("acc").selected_text(tr("➕ Add accessory")).width(240.0).show_ui(ui, |ui| {
                    for (key, name) in &known.lists {
                        if !part.accessories.contains(key) && ui.selectable_label(false, tr_fmt!("Accessory list: {}", name)).clicked() {
                            add = Some(key.clone());
                        }
                    }
                    for n in all_numbers {
                        if *n != part.number && !part.accessories.contains(n) && ui.selectable_label(false, n).clicked() {
                            add = Some(n.clone());
                        }
                    }
                });
            }
            if let Some(n) = add {
                part.accessories.push(n);
            }
            ui.separator();
            ui.checkbox(&mut part.accessory, tr("This part is an accessory")).on_hover_text(tr("It only works attached to one of the parts it fits; the project check reports it on a device without such a part"));
            if part.accessory {
                ui.horizontal(|ui| {
                    ui.label(tr("Mounted"));
                    egui::ComboBox::from_id_salt("accmount").selected_text(tr(part.accessory_mount.title())).show_ui(ui, |ui| {
                        for m in openecraft_parts::AccessoryMount::ALL {
                            ui.selectable_value(&mut part.accessory_mount, m, tr(m.title()));
                        }
                    });
                })
                .response
                .on_hover_text(tr("Where the accessory sits on the part it fits, in the panel layout and the 3D view"));
                ui.label(RichText::new(tr("Fits these parts")).strong());
                let mut remove = None;
                for (i, n) in part.fits.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let known = all_numbers.contains(n);
                        ui.label(RichText::new(n).monospace().color(if known { ui.visuals().text_color() } else { Color32::from_rgb(220, 60, 60) }));
                        if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    part.fits.remove(i);
                }
                let mut add = None;
                egui::ComboBox::from_id_salt("accfits").selected_text(tr("➕ Add part")).width(240.0).show_ui(ui, |ui| {
                    for n in all_numbers {
                        if *n != part.number && !part.fits.contains(n) && ui.selectable_label(false, n).clicked() {
                            add = Some(n.clone());
                        }
                    }
                });
                if let Some(n) = add {
                    part.fits.push(n);
                }
            }
            ui.separator();
            ui.label(RichText::new(tr("Components (assembly)")).strong()).on_hover_text(tr("Parts this part is assembled from; the bill of materials lists them under it"));
            let mut remove = None;
            egui::Grid::new("pcomp").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                for (i, c) in part.components.iter_mut().enumerate() {
                    let known = all_numbers.contains(&c.number);
                    ui.label(RichText::new(&c.number).monospace().color(if known { ui.visuals().text_color() } else { Color32::from_rgb(220, 60, 60) }));
                    ui.add(egui::DragValue::new(&mut c.quantity).speed(0.1).range(0.0..=100000.0).clamp_existing_to_range(false).prefix("× "));
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                part.components.remove(i);
            }
            let mut add = None;
            egui::ComboBox::from_id_salt("comp").selected_text(tr("➕ Add component")).width(240.0).show_ui(ui, |ui| {
                for n in all_numbers {
                    if *n != part.number && !part.components.iter().any(|c| &c.number == n) && ui.selectable_label(false, n).clicked() {
                        add = Some(n.clone());
                    }
                }
            });
            if let Some(n) = add {
                part.components.push(Component { number: n, quantity: 1.0 });
            }
        }
        PartTab::Connections => connections_tab(ui, part, &mut state.point, state.front_view.as_ref()),
        PartTab::Graphics => request = graphics_tab(ui, part, state),
        PartTab::Portal => portal_tab(ui, part, all_numbers),
    });
    request
}

/// What is typed in a [`group_field`] while it has the focus.
#[derive(Clone)]
struct GroupTyping {
    text: String,
    /// The value the text stands for; another one (set beside the field) ends the typing.
    stored: String,
    /// The value before the typing: two names may be shown as the same text.
    before: String,
}

/// The functions of the part: which one it is placed with, and the symbol of each.
fn functions_tab(ui: &mut egui::Ui, part: &mut Part, symbols: &[FunctionSymbol]) {
    ui.weak(tr("Functions the part provides. Used for device selection, the contact image (reserve contacts), the project check and to assign connection designations. Designations are listed in symbol connection order, separated by blanks."));
    ui.add_space(4.0);
    // Sizes are those of fluid ports: shown for the parts that have such ports.
    let fluid = |k: FnKind| matches!(k, FnKind::Valve | FnKind::Cylinder | FnKind::Pump | FnKind::FluidComponent);
    let sized = part.functions.iter().any(|f| fluid(f.kind) || !f.sizes.is_empty());
    // The designation of a terminal: shown for the parts that have terminals.
    let named = part.functions.iter().any(|f| f.kind == FnKind::Terminal || !f.designation.is_empty());
    let (mut remove, mut default) = (None, None);
    let mut cols = vec![
        Column::new("default", tr("Default")).fixed(54.0),
        Column::new("function", tr("Function")),
        Column::new("pins", tr("Connection designations")),
    ];
    if sized {
        cols.push(Column::new("sizes", tr("Connection sizes")));
    }
    if named {
        cols.push(Column::new("terminal", tr("Terminal")));
    }
    cols.push(Column::new("symbol", tr("Symbol")));
    cols.push(Column::new("description", tr("Description")));
    cols.push(Column::new("actions", "").fixed(32.0));
    let mut table = Table::new(ui, ("pf", sized, named), &cols).max_height(260.0);
    let term_col = 3 + usize::from(sized);
    let sym_col = term_col + usize::from(named);
    let desc_col = sym_col + 1;
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                1 => part.functions.iter().take(500).map(|f| tr(f.kind.title())).collect(),
                2 => part.functions.iter().take(500).map(|f| f.pins.as_str()).collect(),
                3 if sized => part.functions.iter().take(500).map(|f| f.sizes.as_str()).collect(),
                c if named && c == term_col => part.functions.iter().take(500).map(|f| f.designation.as_str()).collect(),
                c if c == sym_col => part.functions.iter().take(500).map(|f| f.symbol.as_str()).collect(),
                c if c == desc_col => part.functions.iter().take(500).map(|f| f.description.as_str()).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            1 => table.fit_content(ui, col, part.functions.iter().map(|f| tr(f.kind.title()))),
            2 => table.fit_content(ui, col, part.functions.iter().map(|f| f.pins.as_str())),
            3 if sized => table.fit_content(ui, col, part.functions.iter().map(|f| f.sizes.as_str())),
            c if named && c == term_col => table.fit_content(ui, col, part.functions.iter().map(|f| f.designation.as_str())),
            c if c == sym_col => table.fit_content(ui, col, part.functions.iter().map(|f| f.symbol.as_str())),
            c if c == desc_col => table.fit_content(ui, col, part.functions.iter().map(|f| f.description.as_str())),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..part.functions.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                1 => tr(part.functions[i].kind.title()),
                2 => part.functions[i].pins.as_str(),
                3 if sized => part.functions[i].sizes.as_str(),
                c if named && c == term_col => part.functions[i].designation.as_str(),
                c if c == sym_col => part.functions[i].symbol.as_str(),
                c if c == desc_col => part.functions[i].description.as_str(),
                _ => "",
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let i = order[row.index()];
        let f = &mut part.functions[i];
        row.col(|ui| {
            ui.push_id(i, |ui| {
                if ui.radio(f.default, "").on_hover_text(tr("The part is placed with this function. Without a mark it is placed with its default symbol variant or its first function. Click again to take the mark away.")).clicked() {
                    default = Some((!f.default).then_some(i));
                }
            });
        });
        row.col(|ui| {
            let w = ui.available_width().max(40.0);
            egui::ComboBox::from_id_salt(("fk", i)).selected_text(tr(f.kind.title())).width(w).show_ui(ui, |ui| {
                for k in FnKind::ALL {
                    ui.selectable_value(&mut f.kind, k, tr(k.title()));
                }
            });
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                let w = ui.available_width().max(40.0);
                ui.add(crate::ui_kit::text_field(ui, &mut f.pins, w).font(egui::TextStyle::Monospace));
            });
        });
        if sized {
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(crate::ui_kit::text_field(ui, &mut f.sizes, w)).on_hover_text(tr("Threads or outside diameters of the ports of a fluid part, e.g. G1/4 or 8 mm: one for all connection points, or one for each in their order, separated by semicolons"));
                });
            });
        }
        if named {
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    let field = crate::ui_kit::text_field(ui, &mut f.designation, w).font(egui::TextStyle::Monospace);
                    ui.add_enabled(f.kind == FnKind::Terminal, field).on_hover_text(tr("Designation of the terminal, which the numbering of the strip can give"));
                });
            });
        }
        row.col(|ui| {
            symbol_choice(ui, i, f, &part.eplan_variants, &part.symbols, symbols);
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                let w = ui.available_width().max(40.0);
                ui.add(crate::ui_kit::text_field(ui, &mut f.description, w));
            });
        });
        row.col(|ui| {
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                remove = Some(i);
            }
        });
    });
    if let Some(default) = default {
        part.set_default_function(default);
    }
    if let Some(i) = remove {
        part.functions.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Add function")).clicked() {
        part.functions.push(FunctionTemplate::new(FnKind::No, ""));
    }
}

/// The copies of project symbols the part carries, with their origin, and what can be done with them in a project.
fn symbol_copies(ui: &mut egui::Ui, part: &Part, state: &mut EditorState) {
    let copies = symbol_copies::list(part);
    if !copies.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Symbols in the part")).strong());
    }
    for c in &copies {
        let from = if c.from_name.is_empty() { c.from_key } else { c.from_name };
        let text = match (from.is_empty(), c.date.is_empty()) {
            (true, _) => c.name.to_string(),
            (false, true) => tr_fmt!("{}: copied from project symbol {}", c.name, from),
            (false, false) => tr_fmt!("{}: copied from project symbol {} on {}", c.name, from, c.date),
        };
        ui.label(text).on_hover_text(c.key);
    }
    let named = part.symbol_names().any(|s| s.starts_with("user:"));
    if !state.project_part || !(named || !copies.is_empty()) {
        return;
    }
    ui.horizontal(|ui| {
        if ui.button(tr("Copy symbols into the part")).on_hover_text(tr("The part takes the project symbols its functions name along into other projects. A later change of the project symbol does not change the copy.")).clicked() {
            state.symbol_copies = Some(SymbolCopies::Make);
        }
        if copies.is_empty() {
            return;
        }
        ui.menu_button(tr("Place the part with"), |ui| {
            for (clash, text) in [(Clash::Keep, tr("The symbol of the project")), (Clash::Rename, tr("The copy, as a further symbol")), (Clash::Replace, tr("The copy, in place of the symbol of the project"))] {
                if ui.button(text).clicked() {
                    state.symbol_copies = Some(SymbolCopies::Use(clash));
                }
            }
        }).response.on_hover_text(tr("When the project has another drawing of the symbol than the part"));
    });
}

/// The symbol of the function `f`: one of the symbol `variants` of the part, of its `copies` of project symbols or of
/// the `symbols` of its kind, with as many connection points.
fn symbol_choice(ui: &mut egui::Ui, i: usize, f: &mut FunctionTemplate, variants: &[Shared<serde_json::Value>], copies: &[Shared<serde_json::Value>], symbols: &[FunctionSymbol]) {
    let points = f.pins.split_whitespace().count();
    let name_of = |v: &serde_json::Value| v["symbol"]["name"].as_str().unwrap_or_default().to_string();
    let name = variants.iter().find(|v| eplan_variants::key(v) == f.symbol).map(|v| name_of(v)).or_else(|| symbols.iter().find(|s| s.key == f.symbol).map(|s| tr(s.name).to_string()))
        .or_else(|| copies.iter().find(|c| eplan_variants::key(c) == f.symbol).map(|c| name_of(c)));
    let shown = if f.symbol.is_empty() { tr("(by its kind)").to_string() } else { name.unwrap_or_else(|| f.symbol.clone()) };
    let hover = if f.symbol.is_empty() { tr("The symbol the function is placed with; by its kind: the built-in one") } else { f.symbol.as_str() }.to_string();
    let width = ui.available_width().max(40.0);
    egui::ComboBox::from_id_salt(("fs", i)).selected_text(shown).width(width).truncate().show_ui(ui, |ui| {
        ui.selectable_value(&mut f.symbol, String::new(), tr("(by its kind)"));
        let copies = copies.iter().filter(|c| !symbols.iter().any(|s| eplan_variants::key(c) == s.key));
        let own = variants.iter().chain(copies).filter(|v| eplan_variants::fits(v, f)).map(|v| (eplan_variants::key(v).to_string(), name_of(v)));
        let others = symbols.iter().filter(|s| s.kind == f.kind && (points == 0 || s.points == points)).map(|s| (s.key.to_string(), tr(s.name).to_string()));
        for (key, name) in own.chain(others).collect::<Vec<_>>() {
            ui.selectable_value(&mut f.symbol, key.clone(), name).on_hover_text(key);
        }
    }).response.on_hover_text(hover);
}

/// The text field of a product group or subgroup: shows the stored English name in the user's
/// language, stores a typed name of `known` in English and any other text as typed.
fn group_field(ui: &mut egui::Ui, id: &str, value: &mut String, known: impl Iterator<Item = &'static str>) {
    let id = ui.make_persistent_id(id);
    let typing = ui.data(|d| d.get_temp::<GroupTyping>(id)).filter(|t| t.stored == *value && ui.memory(|m| m.has_focus(id)));
    let mut typing = typing.unwrap_or_else(|| GroupTyping { text: group_text(value), stored: value.clone(), before: value.clone() });
    if ui.add(crate::ui_kit::text_field(ui, &mut typing.text, 200.0).id(id)).changed() {
        *value = if typing.text == group_text(&typing.before) { typing.before.clone() } else { stored_group(&typing.text, known) };
        typing.stored = value.clone();
    }
    ui.data_mut(|d| d.insert_temp(id, typing));
}

/// Menu next to a group field: OpenECraft's suggestions, then the EPLAN product
/// groups with their numbers. Names are stored in English and shown translated.
fn group_choice(ui: &mut egui::Ui, id: &str, value: &mut String, own: &[&'static str], eplan: &[(u16, &'static str)]) {
    egui::ComboBox::from_id_salt(id).selected_text("…").width(24.0).height(420.0).show_ui(ui, |ui| {
        for &g in own {
            if ui.selectable_label(value == g, tr(g)).clicked() {
                *value = g.to_string();
            }
        }
        ui.menu_button(tr("EPLAN product groups"), |ui| {
            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                for &(n, g) in eplan.iter().filter(|(n, _)| *n != 0) {
                    if ui.selectable_label(value == g, format!("{n:>3}  {}", tr(g))).clicked() {
                        *value = g.to_string();
                        ui.close();
                    }
                }
            });
        });
    });
}

/// The description and the note per language; a language is added with the list below them.
fn other_languages(ui: &mut egui::Ui, part: &mut Part) {
    let codes: std::collections::BTreeSet<String> = part.descriptions.keys().chain(part.notes.keys()).cloned().collect();
    ui.vertical(|ui| {
        for code in &codes {
            ui.horizontal(|ui| {
                ui.label(RichText::new(code).strong());
                if icons::button(ui, Icon::Delete, tr("Remove the texts of this language")).clicked() {
                    part.descriptions.remove(code);
                    part.notes.remove(code);
                }
            });
            for (texts, hint) in [(&mut part.descriptions, tr("Description")), (&mut part.notes, tr("Note"))] {
                let mut text = texts.get(code).cloned().unwrap_or_default();
                if ui.add(egui::TextEdit::multiline(&mut text).id_salt((code, hint)).hint_text(hint).desired_rows(1).desired_width(f32::INFINITY)).changed() {
                    // An empty description keeps the language in the list while it is typed.
                    texts.insert(code.clone(), text);
                }
            }
        }
        egui::ComboBox::from_id_salt("part_language").selected_text(tr("Add language")).show_ui(ui, |ui| {
            for l in openecraft_i18n::Lang::ALL.into_iter().filter(|l| !codes.contains(l.code())) {
                if ui.selectable_label(false, format!("{} ({})", l.native_name(), l.code())).clicked() {
                    part.descriptions.insert(l.code().to_string(), String::new());
                }
            }
        });
    });
}

/// The prices in further currencies; a row is added by the name of its currency.
fn further_prices(ui: &mut egui::Ui, part: &mut Part) {
    let mut gone = None;
    ui.vertical(|ui| {
        for (currency, p) in &mut part.prices {
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut p.price).speed(0.1).range(0.0..=1.0e7).clamp_existing_to_range(false).fixed_decimals(2));
                ui.label(currency);
                ui.label("/");
                ui.add(egui::DragValue::new(&mut p.price_unit).range(1..=100000).clamp_existing_to_range(false)).on_hover_text(tr("The price refers to this many units"));
                if icons::button(ui, Icon::Delete, tr("Remove the price")).clicked() {
                    gone = Some(currency.clone());
                }
            });
        }
        // Added when the field is left, so that no part of a name becomes a currency.
        let id = ui.scope_id().with("new_currency");
        let mut name = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text(tr("Add currency")).desired_width(110.0));
        let typed = name.trim().to_uppercase();
        if r.lost_focus() && !typed.is_empty() {
            if !typed.eq_ignore_ascii_case(part.currency.trim()) {
                part.prices.entry(typed).or_insert(openecraft_parts::ListPrice { price: 0.0, price_unit: part.price_unit });
            }
            name.clear();
        }
        ui.data_mut(|d| d.insert_temp(id, name));
    });
    if let Some(currency) = gone {
        part.prices.remove(&currency);
    }
}

/// Data portal: catalog, lifecycle and successor; server bookkeeping and files are
/// shown read only (files are managed with the parts manager).
fn portal_tab(ui: &mut egui::Ui, part: &mut Part, all_numbers: &[String]) {
    egui::Grid::new("pp").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        text_row(ui, tr("Catalog"), &mut part.catalog);
        ui.label(tr("Lifecycle"));
        egui::ComboBox::from_id_salt("life").selected_text(tr(part.lifecycle.title())).show_ui(ui, |ui| {
            for l in Lifecycle::ALL {
                ui.selectable_value(&mut part.lifecycle, l, tr(l.title()));
            }
        });
        ui.end_row();
        ui.label(tr("Successor"));
        ui.horizontal(|ui| {
            ui.add(crate::ui_kit::text_field(ui, &mut part.successor, 200.0).font(egui::TextStyle::Monospace));
            egui::ComboBox::from_id_salt("succ").selected_text("…").width(24.0).height(320.0).show_ui(ui, |ui| {
                for n in all_numbers.iter().filter(|n| **n != part.number) {
                    if ui.selectable_label(part.successor == *n, n).clicked() {
                        part.successor = n.clone();
                    }
                }
            });
        });
        ui.end_row();
        // Roadmap 2.22: the file of the base keeps what differs of a variant.
        ui.label(tr("Variant of")).on_hover_text(tr("The base part, whose file keeps this part with only what differs. Where a field is that of the base, it follows the base."));
        ui.horizontal(|ui| {
            let typed = ui.add(crate::ui_kit::text_field(ui, &mut part.variant_of, 200.0).font(egui::TextStyle::Monospace));
            if part.variant_of.is_empty() && !typed.has_focus() {
                part.variant.clear();
            }
            egui::ComboBox::from_id_salt("variant").selected_text("…").width(24.0).height(320.0).show_ui(ui, |ui| {
                for n in all_numbers.iter().filter(|n| **n != part.number) {
                    if ui.selectable_label(part.variant_of == *n, n).clicked() {
                        part.variant_of = n.clone();
                    }
                }
            });
        });
        ui.end_row();
        if part.is_variant() {
            ui.label(tr("Variant ID"));
            // Never empty: without an ID the part would take its empty fields from the base again.
            let mut id = part.variant.clone();
            if ui.add(crate::ui_kit::text_field(ui, &mut id, 200.0)).changed() && !id.trim().is_empty() {
                part.variant = id;
            }
            ui.end_row();
            // Roadmap 4.4: selecting the base for a device takes the variant whose rule holds.
            ui.label(tr("Variant rule")).on_hover_text(tr("When the variant is the one to take: an expression of the format language read at the device (e.g. device.location = \"A1\"); empty: only when it is chosen itself"));
            ui.vertical(|ui| {
                ui.add(crate::ui_kit::text_field(ui, &mut part.variant_rule, 260.0).font(egui::TextStyle::Monospace));
                if !part.variant_rule.trim().is_empty() {
                    if let Err(e) = openecraft_base::format_lang::parse_dialect(&part.variant_rule, openecraft_base::format_lang::Dialect::Format) {
                        ui.colored_label(Color32::from_rgb(220, 60, 60), e.message.to_string());
                    }
                }
            });
            ui.end_row();
        }
        let c = productgroups::classify(part);
        ui.label(tr("EPLAN numbers"));
        ui.label(tr_fmt!("Top group {}, product group {}, subgroup {}", c.top_group, c.group, c.subgroup))
            .on_hover_text(tr("Internal values of the EPLAN part exchange (0: undefined)"));
        ui.end_row();
        if part.revision > 0 {
            ui.label(tr("Server revision"));
            ui.label(tr_fmt!("{} (changed {})", part.revision, date_from_unix(part.modified)));
            ui.end_row();
        }
    });
    if !part.successor.is_empty() && !all_numbers.contains(&part.successor) {
        ui.colored_label(Color32::from_rgb(220, 140, 40), tr("The successor is not in this parts list"));
    }
    if !part.variant_of.is_empty() && !all_numbers.contains(&part.variant_of) {
        ui.colored_label(Color32::from_rgb(220, 140, 40), tr("The base part is not in this parts list"));
    }
    if !part.attachments.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new(tr("Files")).strong());
        attachment_list(ui, &part.attachments);
    }
}

/// Files of a part: kind, name and size.
pub fn attachment_list(ui: &mut egui::Ui, attachments: &[Attachment]) {
    // A bounded column: a long file name is shortened instead of widening the window.
    let names = (ui.available_width() * 0.6).max(80.0);
    egui::Grid::new(ui.next_auto_id()).num_columns(3).striped(true).max_col_width(names).show(ui, |ui| {
        for a in attachments {
            ui.label(tr(a.kind.title()));
            // A shortened name shows the full one on hover (egui's tooltip of elided text).
            ui.add(egui::Label::new(&a.name).truncate());
            ui.label(RichText::new(size_text(a.size)).weak());
            ui.end_row();
        }
    });
}

/// A row of a file or similar: `lead` (kind and name) takes the width the `buttons` at
/// the right leave, its texts shortened, so that a long name neither widens the window
/// nor runs under a button. The widgets are made left to right, as shown, so that Tab
/// and screen readers meet them in that order; the width of the buttons is that of the
/// last frame (kept by `id_salt`, unique among the rows: a file's id is the hash of its
/// content, the same file can be attached twice), a frame that measures it first is
/// discarded.
pub fn row_with_buttons<R>(ui: &mut egui::Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, lead: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let id = ui.make_persistent_id(("buttons_width", id_salt));
    ui.horizontal(|ui| {
        let known: Option<f32> = ui.data(|d| d.get_temp(id));
        let gap = ui.spacing().item_spacing.x;
        let width = known.map_or(0.0, |w| (ui.available_width() - w - gap).max(0.0));
        let height = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(width);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            lead(ui);
        });
        let r = ui.horizontal(buttons);
        let measured = r.response.rect.width();
        if known.is_none_or(|w| (w - measured).abs() > 0.5) {
            ui.data_mut(|d| d.insert_temp(id, measured));
            ui.ctx().request_discard("width of the buttons of a row");
        }
        r.inner
    })
    .inner
}

/// File size as "12 kB" / "3.4 MB".
pub fn size_text(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{} kB", bytes.div_ceil(1000).max(1))
    }
}

fn exit_title(exit: Exit) -> &'static str {
    match exit {
        Exit::Up => tr("up"),
        Exit::Down => tr("down"),
        Exit::Left => tr("left"),
        Exit::Right => tr("right"),
        Exit::Front => tr("to the front"),
    }
}

/// Where the wires are connected in the panel layout.
fn connections_tab(ui: &mut egui::Ui, part: &mut Part, selected: &mut Option<usize>, front_view: Option<&FrontView>) {
    ui.weak(tr("Where the wires are connected in the panel layout: the designation as in the function template, the position in the front view (x from the left, y from the top, z above the mounting surface) and the direction the wire leaves in. Parts without own connection points get them from the function template."));
    ui.add_space(4.0);
    let own = !part.connection_points.is_empty();
    if selected.is_some_and(|i| i >= part.connection_points.len()) {
        *selected = None;
    }
    let shown = if own { part.connection_points.clone() } else { default_connection_points(part) };
    ui.horizontal(|ui| {
        let front = front_view_of(part, front_view);
        let clicked = connection_preview(ui, part, front.as_deref(), &shown, if own { *selected } else { None }, vec2(240.0, 220.0));
        if let (Some([x, y]), Some(c)) = (clicked, selected.and_then(|i| part.connection_points.get_mut(i))) {
            c.pos[0] = x;
            c.pos[1] = y;
        }
        ui.vertical(|ui| {
            if own {
                ui.label(tr_fmt!("{} connection points", part.connection_points.len()));
                ui.weak(tr("Select a row, then click into the view to place it."));
            } else {
                ui.weak(tr("No own connection points – the generated ones are shown."));
            }
            if ui
                .button(tr("Generate from function template"))
                .on_hover_text(tr("Replaces the connection points by the IEC convention: odd designations at the top, even ones at the bottom"))
                .clicked()
            {
                part.connection_points = default_connection_points(part);
                *selected = None;
            }
            if own && icons::text_button(ui, Icon::Delete, tr("Remove all")).on_hover_text(tr("Use generated connection points again")).clicked() {
                part.connection_points.clear();
                *selected = None;
            }
        });
    });
    if own {
        let mut remove = None;
        let cols = [
            Column::new("pick", "").fixed(28.0),
            Column::new("pin", tr("Designation")),
            Column::new("x", "X"),
            Column::new("y", "Y"),
            Column::new("z", "Z"),
            Column::new("exit", tr("Wire leaves")),
            Column::new("turn", tr("Turned")),
            Column::new("tilt", tr("Tilted")),
            Column::new("min_cs", tr("Min. mm²")),
            Column::new("max_cs", tr("Max. mm²")),
            Column::new("wires", tr("Wires")),
            Column::new("depth", tr("Opening")),
            Column::new("strip", tr("Stripping length")),
            Column::new("torque", tr("Tightening torque")),
            Column::new("actions", "").fixed(32.0),
        ];
        let mut table = Table::new(ui, "pcp", &cols).max_height(260.0);
        let nums: Vec<[String; 11]> = part.connection_points.iter().map(|c| [
            format!("{:.1}", c.pos[0]),
            format!("{:.1}", c.pos[1]),
            format!("{:.1}", c.pos[2]),
            format!("{:.1}", c.turn),
            format!("{:.1}", c.tilt),
            format!("{:.2}", c.min_cross_section),
            format!("{:.2}", c.max_cross_section),
            c.max_wires.to_string(),
            format!("{:.1}", c.depth),
            format!("{:.1}", c.strip),
            format!("{:.2} Nm {:.2} Nm", c.min_torque, c.max_torque),
        ]).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    1 => part.connection_points.iter().take(500).map(|c| c.pin.as_str()).collect(),
                    2 => nums.iter().take(500).map(|n| n[0].as_str()).collect(),
                    3 => nums.iter().take(500).map(|n| n[1].as_str()).collect(),
                    4 => nums.iter().take(500).map(|n| n[2].as_str()).collect(),
                    5 => part.connection_points.iter().take(500).map(|c| exit_title(c.exit)).collect(),
                    6 => nums.iter().take(500).map(|n| n[3].as_str()).collect(),
                    7 => nums.iter().take(500).map(|n| n[4].as_str()).collect(),
                    8 => nums.iter().take(500).map(|n| n[5].as_str()).collect(),
                    9 => nums.iter().take(500).map(|n| n[6].as_str()).collect(),
                    10 => nums.iter().take(500).map(|n| n[7].as_str()).collect(),
                    11 => nums.iter().take(500).map(|n| n[8].as_str()).collect(),
                    12 => nums.iter().take(500).map(|n| n[9].as_str()).collect(),
                    13 => nums.iter().take(500).map(|n| n[10].as_str()).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                1 => table.fit_content(ui, col, part.connection_points.iter().map(|c| c.pin.as_str())),
                2 => table.fit_content(ui, col, nums.iter().map(|n| n[0].as_str())),
                3 => table.fit_content(ui, col, nums.iter().map(|n| n[1].as_str())),
                4 => table.fit_content(ui, col, nums.iter().map(|n| n[2].as_str())),
                5 => table.fit_content(ui, col, part.connection_points.iter().map(|c| exit_title(c.exit))),
                6 => table.fit_content(ui, col, nums.iter().map(|n| n[3].as_str())),
                7 => table.fit_content(ui, col, nums.iter().map(|n| n[4].as_str())),
                8 => table.fit_content(ui, col, nums.iter().map(|n| n[5].as_str())),
                9 => table.fit_content(ui, col, nums.iter().map(|n| n[6].as_str())),
                10 => table.fit_content(ui, col, nums.iter().map(|n| n[7].as_str())),
                11 => table.fit_content(ui, col, nums.iter().map(|n| n[8].as_str())),
                12 => table.fit_content(ui, col, nums.iter().map(|n| n[9].as_str())),
                13 => table.fit_content(ui, col, nums.iter().map(|n| n[10].as_str())),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..part.connection_points.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    1 => part.connection_points[i].pin.as_str(),
                    2 => nums[i][0].as_str(),
                    3 => nums[i][1].as_str(),
                    4 => nums[i][2].as_str(),
                    5 => exit_title(part.connection_points[i].exit),
                    6 => nums[i][3].as_str(),
                    7 => nums[i][4].as_str(),
                    8 => nums[i][5].as_str(),
                    9 => nums[i][6].as_str(),
                    10 => nums[i][7].as_str(),
                    11 => nums[i][8].as_str(),
                    12 => nums[i][9].as_str(),
                    13 => nums[i][10].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        table.hold_order(ui, &mut order);
        table.show(ui, order.len(), |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let c = &mut part.connection_points[i];
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    if ui.radio(*selected == Some(i), "").on_hover_text(tr("Place by clicking into the view")).clicked() {
                        *selected = Some(i);
                    }
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(egui::TextEdit::singleline(&mut c.pin).desired_width(w).font(egui::TextStyle::Monospace));
                });
            });
            for v in &mut c.pos {
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        ui.add(egui::DragValue::new(v).speed(0.5).range(0.0..=5000.0).clamp_existing_to_range(false).suffix(" mm"));
                    });
                });
            }
            row.col(|ui| {
                let w = ui.available_width().max(40.0);
                egui::ComboBox::from_id_salt(("cpx", i)).selected_text(exit_title(c.exit)).width(w).show_ui(ui, |ui| {
                    for e in Exit::ALL {
                        ui.selectable_value(&mut c.exit, e, exit_title(e));
                    }
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.turn).speed(1.0).range(-180.0..=180.0).clamp_existing_to_range(false).max_decimals(1).suffix("°"))
                        .on_hover_text(tr("A terminal entered at an angle: how far the wire is turned from this direction, clockwise seen from the front (from up for one to the front)"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.tilt).speed(1.0).range(-90.0..=90.0).clamp_existing_to_range(false).max_decimals(1).suffix("°"))
                        .on_hover_text(tr("How far the wire is tilted to the front (one to the front: to the side it is turned to); negative: to the mounting surface"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.min_cross_section).speed(0.05).range(0.0..=1000.0).clamp_existing_to_range(false).max_decimals(2))
                        .on_hover_text(tr("Smallest conductor the clamp takes (0: not known)"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.max_cross_section).speed(0.05).range(0.0..=1000.0).clamp_existing_to_range(false).max_decimals(2))
                        .on_hover_text(tr("Largest conductor the clamp takes (0: not known)"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.max_wires).range(0..=99).clamp_existing_to_range(false))
                        .on_hover_text(tr("Most wires the clamp takes (0: not known)"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.depth).speed(0.1).range(0.0..=200.0).clamp_existing_to_range(false).max_decimals(1).suffix(" mm"))
                        .on_hover_text(tr("How deep the opening for the conductor is from the connection point: a longer ferrule looks out of it (0: not known, taken as 8 mm)"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.strip).speed(0.1).range(0.0..=200.0).clamp_existing_to_range(false).max_decimals(1).suffix(" mm"))
                        .on_hover_text(tr("How far a conductor is stripped for the clamp (0: not known)"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        for torque in [&mut c.min_torque, &mut c.max_torque] {
                            ui.add(egui::DragValue::new(torque).speed(0.05).range(0.0..=1000.0).clamp_existing_to_range(false).max_decimals(2).suffix(" Nm"))
                                .on_hover_text(tr("Least and greatest tightening torque of the screw of the clamp (0: not known)"));
                        }
                    });
                });
            });
            row.col(|ui| {
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    remove = Some(i);
                }
            });
        });
        if let Some(i) = remove {
            part.connection_points.remove(i);
            *selected = None;
        }
    }
    if icons::text_button(ui, Icon::Plus, tr("Add connection point")).clicked() {
        let [w, _, d] = part.size().unwrap_or_default();
        part.connection_points.push(ConnectionPoint { pin: String::new(), pos: [w / 2.0, 0.0, d * 0.75], exit: Exit::Up, ..Default::default() });
        *selected = Some(part.connection_points.len() - 1);
    }
}

/// Front view of the part with its connection points. Returns the clicked position
/// in part coordinates (mm, rounded to 0.5 mm).
fn connection_preview(ui: &mut egui::Ui, part: &Part, front: Option<&Model2d>, points: &[ConnectionPoint], selected: Option<usize>, size: egui::Vec2) -> Option<[f32; 2]> {
    let (resp, painter) = ui.allocate_painter(size, Sense::click());
    let visuals = ui.visuals();
    painter.rect_filled(resp.rect, 4.0, visuals.extreme_bg_color);
    let Some([w, h, _]) = part.size() else {
        painter.text(resp.rect.center(), egui::Align2::CENTER_CENTER, tr("no mounting data"), egui::FontId::proportional(12.0), visuals.weak_text_color());
        return None;
    };
    let zoom = ((size.x - 24.0) / w).min((size.y - 24.0) / h);
    let origin = resp.rect.center() - vec2(w, h) * zoom / 2.0;
    let map = |q: [f32; 2]| origin + vec2(q[0], q[1]) * zoom;
    let ink = visuals.text_color();
    painter.rect_filled(egui::Rect::from_two_pos(map([0.0, 0.0]), map([w, h])), 0.0, visuals.widgets.inactive.bg_fill);
    if let Some(m) = front.filter(|m| m.width > 0.0 && m.height > 0.0) {
        // The front view is fitted to the mounting data, like in the panel layout.
        let (sx, sy) = (w / m.width, h / m.height);
        paint_model_2d(&painter, m, &|q| map([q[0] * sx, q[1] * sy]), zoom * sx.min(sy), Stroke::new(1.0, ink.gamma_multiply(0.6)));
    }
    painter.rect_stroke(egui::Rect::from_two_pos(map([0.0, 0.0]), map([w, h])), 0.0, Stroke::new(1.0, ink), egui::StrokeKind::Middle);
    paint_cutouts(&painter, part, &map, ink.gamma_multiply(0.5));
    let accent = Color32::from_rgb(40, 110, 230);
    let highlight = Color32::from_rgb(230, 40, 200);
    for (i, c) in points.iter().enumerate() {
        let color = if Some(i) == selected { highlight } else { accent };
        let at = map([c.pos[0], c.pos[1]]);
        let [x, y, _] = c.direction();
        let dir = vec2(x, y);
        painter.line_segment([at, at + dir * 10.0], Stroke::new(1.5, color));
        painter.circle_filled(at, if Some(i) == selected { 4.5 } else { 3.0 }, color);
        let label_at = if dir.length() < 0.5 { at + vec2(0.0, -9.0) } else { at - dir * 9.0 };
        painter.text(label_at, egui::Align2::CENTER_CENTER, &c.pin, egui::FontId::monospace(10.0), ink);
    }
    let pos = resp.interact_pointer_pos().filter(|_| resp.clicked())?;
    let q = (pos - origin) / zoom;
    let round = |v: f32, max: f32| ((v * 2.0).round() / 2.0).clamp(0.0, max);
    Some([round(q.x, w), round(q.y, h)])
}

/// Product picture of a part.
fn picture_section(ui: &mut egui::Ui, part: &mut Part) -> Option<ModelKind> {
    let mut request = None;
    ui.label(RichText::new(tr("Product picture")).strong());
    ui.horizontal(|ui| {
        part_picture(ui, part, 140.0);
        ui.vertical(|ui| {
            if ui.button(tr("Import PNG / JPG…")).clicked() {
                request = Some(ModelKind::Picture);
            }
            if !part.picture.is_empty() && icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
                part.picture.clear();
            }
        });
    });
    request
}

/// View and turn of the 2D front view a part has of its own, and its size against the mounting data.
fn front_view_controls(ui: &mut egui::Ui, part: &mut Part, offered: Option<&mut OfferedViews>) {
    let Some(m) = &mut part.model_2d else { return };
    ui.horizontal_wrapped(|ui| {
        if let Some(offered) = offered.filter(|o| o.part == part.number) {
            let before = offered.chosen;
            ui.label(tr("View of the drawing:"));
            egui::ComboBox::from_id_salt("front_view_of_drawing").selected_text(offered.views[before].0.title()).show_ui(ui, |ui| {
                for (i, (name, _)) in offered.views.iter().enumerate() {
                    ui.selectable_value(&mut offered.chosen, i, name.title());
                }
            });
            if offered.chosen != before {
                *m = offered.views[offered.chosen].1.clone();
            }
        }
        if ui.button(tr("Rotate 90°")).on_hover_text(tr("Turns the front view clockwise")).clicked() {
            m.make_mut().rotate90();
        }
    });
    let differs = |a: f32, b: f32| (a - b).abs() > 0.5;
    if !differs(m.width, part.width) && !differs(m.height, part.height) {
        return;
    }
    ui.colored_label(
        Color32::from_rgb(220, 140, 0),
        tr_fmt!(
            "The drawing ({} × {} mm) differs from the mounting data ({} × {} mm); it is stretched to the mounting data.",
            format!("{:.1}", m.width),
            format!("{:.1}", m.height),
            format!("{:.1}", part.width),
            format!("{:.1}", part.height)
        ),
    );
    ui.horizontal_wrapped(|ui| {
        // A drawing in another unit would be repeated along the part, as that of one terminal is along a strip.
        if part.width > 0.0 && m.width > 0.0 && differs(m.width, part.width) && ui.button(tr("Scale to the width of the part")).on_hover_text(tr("e.g. for a drawing in inch that names no unit")).clicked() {
            let factor = part.width / m.width;
            m.make_mut().scale(factor);
        }
        if ui.button(tr("Use drawing size as mounting data")).clicked() {
            part.width = (m.width * 10.0).round() / 10.0;
            part.height = (m.height * 10.0).round() / 10.0;
        }
    });
}

/// Draws the 2D front view of a part without one from its 3D model.
fn front_view_from_model(ui: &mut egui::Ui, part: &mut Part, state: &mut EditorState) {
    let (None, Some(mesh)) = (&part.model_2d, &part.model_3d) else { return };
    if ui.button(tr("Create from the 3D model")).on_hover_text(tr("Draws the edges of the 3D model that are visible from the front")).clicked() {
        state.views = None;
        state.no_front = None;
        match openecraft_parts::front_view(mesh) {
            Ok(front) => part.model_2d = Some(front.into()),
            Err(why) => state.no_front = Some((part.number.clone(), why)),
        }
    }
    if let Some((_, why)) = state.no_front.as_ref().filter(|(number, _)| *number == part.number) {
        let text = match why {
            NoFrontView::Empty => tr("The 3D model has no surface that is visible from the front."),
            NoFrontView::TooFine => tr("The 3D model has too many edges for a drawing."),
        };
        ui.colored_label(Color32::from_rgb(220, 140, 0), text);
    }
}

/// 2D front view and 3D model of a part.
fn graphics_tab(ui: &mut egui::Ui, part: &mut Part, state: &mut EditorState) -> Option<ModelKind> {
    let mut request = picture_section(ui, part);
    ui.separator();
    ui.weak(tr("The 2D front view is used in the panel front view and on mounting layout pages, the 3D model in the 3D panel view. Both are fitted to the mounting data (width × height × depth)."));
    ui.add_space(4.0);
    ui.label(RichText::new(tr("2D front view")).strong());
    ui.horizontal(|ui| {
        let front = front_view_of(part, state.front_view.as_ref());
        model_2d_preview(ui, front.as_deref(), vec2(180.0, 140.0));
        ui.vertical(|ui| {
            match (&part.model_2d, &front) {
                (Some(m), _) => ui.label(tr_fmt!("{} × {} mm, {} elements", format!("{:.1}", m.width), format!("{:.1}", m.height), m.prims.len())),
                (None, Some(m)) => ui.label(tr_fmt!("{} × {} mm, {} elements, from the EPLAN macro of the part", format!("{:.1}", m.width), format!("{:.1}", m.height), m.prims.len())),
                (None, None) => ui.weak(tr("none – a plain rectangle is drawn")),
            };
            if ui.button(tr("Import SVG / DXF…")).clicked() {
                request = Some(ModelKind::Front2d);
            }
            front_view_from_model(ui, part, state);
            if part.model_2d.is_some() && icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
                part.model_2d = None;
            }
        });
    });
    front_view_controls(ui, part, state.views.as_mut());
    ui.separator();
    ui.label(RichText::new(tr("3D model")).strong());
    ui.horizontal(|ui| {
        match &part.model_3d {
            Some(m) => mesh_preview(ui, m, vec2(180.0, 160.0)),
            None => {
                ui.allocate_space(vec2(180.0, 40.0));
            }
        }
        ui.vertical(|ui| {
            match &part.model_3d {
                Some(m) => {
                    let s = m.size();
                    ui.label(tr_fmt!("{} × {} × {} mm, {} triangles", format!("{:.1}", s[0]), format!("{:.1}", s[1]), format!("{:.1}", s[2]), m.triangles.len()));
                }
                None => {
                    ui.weak(tr("none – a box of the mounting dimensions is drawn"));
                }
            }
            if ui.button(tr("Import STL / OBJ / STEP / IGES / IFC / JT…")).clicked() {
                request = Some(ModelKind::Mesh3d);
            }
            if part.model_3d.is_some() && icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
                part.model_3d = None;
            }
        });
    });
    if let Some(m) = &mut part.model_3d {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Rotate 90°:"));
            for (axis, label) in [(0, "X"), (1, "Y"), (2, "Z")] {
                if ui.button(label).on_hover_text(tr("Turn the model so that its front faces the viewer (+Z) and its top is +Y")).clicked() {
                    m.make_mut().rotate90(axis);
                }
            }
            ui.separator();
            ui.label(tr("Scale ×"));
            ui.add(egui::DragValue::new(&mut state.model_scale).speed(0.01).range(0.001..=10000.0).clamp_existing_to_range(false));
            if ui.button(tr("Apply")).on_hover_text(tr("e.g. 25.4 for models in inch, 1000 for models in metres")).clicked() {
                m.make_mut().scale(state.model_scale);
            }
        });
        let s = m.size();
        let differs = [(s[0], part.width), (s[1], part.height), (s[2], part.depth)].iter().any(|(a, b)| (a - b).abs() > 0.5);
        if differs {
            ui.colored_label(
                Color32::from_rgb(220, 140, 0),
                tr_fmt!(
                    "The model ({} × {} × {}) differs from the mounting data ({} × {} × {}); it is stretched to the mounting data.",
                    format!("{:.1}", s[0]),
                    format!("{:.1}", s[1]),
                    format!("{:.1}", s[2]),
                    format!("{:.1}", part.width),
                    format!("{:.1}", part.height),
                    format!("{:.1}", part.depth)
                ),
            );
            if ui.button(tr("Use model size as mounting data")).clicked() {
                part.width = (s[0] * 10.0).round() / 10.0;
                part.height = (s[1] * 10.0).round() / 10.0;
                part.depth = (s[2] * 10.0).round() / 10.0;
            }
        }
    }
    ui.separator();
    ui.label(RichText::new(tr("Light distribution")).strong());
    ui.horizontal(|ui| {
        match &part.photometry {
            Some(p) => photometry_preview(ui, p, vec2(180.0, 160.0)),
            None => {
                ui.allocate_space(vec2(180.0, 40.0));
            }
        }
        ui.vertical(|ui| {
            match &part.photometry {
                Some(p) => {
                    if !p.name.is_empty() {
                        ui.label(p.name.as_str());
                    }
                    ui.label(tr_fmt!("{} lm, up to {} cd, {} planes × {} angles", format!("{:.0}", p.flux()), format!("{:.0}", p.max_intensity()), p.c.len(), p.gamma.len()));
                }
                None => {
                    ui.weak(tr("none – a luminaire is calculated from its luminous flux, shining evenly downwards"));
                }
            }
            if ui.button(tr("Import LDT / IES…")).on_hover_text(tr("The file of the manufacturer with the light a luminaire sends in every direction; the lighting calculation uses it")).clicked() {
                request = Some(ModelKind::Photometry);
            }
            if part.photometry.is_some() && icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
                part.photometry = None;
            }
        });
    });
    ui.separator();
    ui.label(RichText::new(tr("Macro")).strong()).on_hover_text(tr("The macro of the manufacturer: drawn when the part is placed on a page; the items of its panel layout come with the part into an enclosure"));
    ui.horizontal(|ui| {
        match &part.native_macro {
            Some(m) => ui.label(m["name"].as_str().unwrap_or_default()),
            None => ui.weak(tr("none – the symbol of its function is placed")),
        };
        if ui.button(tr("Import macro…")).clicked() {
            request = Some(ModelKind::Macro);
        }
        if part.native_macro.is_some() && icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
            part.native_macro = None;
        }
    });
    symbol_variants(ui, part, state);
    if openecraft_parts::is_enclosure_body(part) {
        ui.separator();
        ui.label(RichText::new(tr("Mounting plate")).strong());
        ui.horizontal_wrapped(|ui| {
            match part.tech_value("Mounting size") {
                Some(size) => ui.label(tr_fmt!("{} mm", size.trim_end_matches("mm").trim().replace(" x ", " × "))),
                None if part.tech_value("Mounting plate").is_some_and(|v| v.eq_ignore_ascii_case("no")) => ui.weak(tr("none – the enclosure has no mounting plate")),
                None => ui.weak(tr("no size given – the plate keeps 25 mm from the edges")),
            };
            if ui.button(tr("Import its model…")).on_hover_text(tr("A separate model of the mounting plate (such as the CAD_MPL file of Rittal's CAD models): its width and height become the size of the plate, centred in the enclosure")).clicked() {
                request = Some(ModelKind::MountingPlate);
            }
        });
    }
    request
}

/// The symbol variants an EPLAN import put on the part: which one is placed, and those not wanted.
fn symbol_variants(ui: &mut egui::Ui, part: &mut Part, state: &mut EditorState) {
    if part.eplan_variants.is_empty() {
        return;
    }
    ui.separator();
    ui.label(RichText::new(tr("Symbol variants")).strong()).on_hover_text(tr("The symbols of the EPLAN macro of the part. What is set or removed here stays when the part is imported again."));
    let (mut default, mut remove) = (None, None);
    for (i, (v, entry)) in eplan_variants::list(part).into_iter().zip(&part.eplan_variants).enumerate() {
        ui.push_id(("symbol_variant", i), |ui| {
            ui.horizontal(|ui| {
                if v.function_type.is_some() {
                    let drawing = state.variant_view.as_ref().and_then(|view| view(&part.number, entry));
                    model_2d_preview(ui, drawing.as_deref(), VARIANT_SIZE.into());
                }
                ui.vertical(|ui| {
                    if let Some(kind) = v.function_type {
                        let title = v.plc_channel.map_or_else(|| v.name.to_string(), |channel| format!("{} · {channel}", v.name));
                        ui.label(title).on_hover_text(v.description);
                        ui.label(RichText::new(v.key.as_ref()).monospace().weak());
                        ui.horizontal(|ui| {
                            ui.weak(tr_fmt!("Function type {}", kind));
                            if v.default {
                                ui.strong(tr("Default"));
                            }
                        });
                    } else {
                        ui.weak(v.error.unwrap_or(&v.key));
                    }
                    if !v.warnings.is_empty() {
                        ui.weak(v.warnings.join(", "));
                    }
                    ui.horizontal(|ui| {
                        if v.placeable && ui.add_enabled(!v.default, egui::Button::new(tr("Set as default"))).on_hover_text(tr("Makes it the main function, which is placed when no variant is chosen")).clicked() {
                            default = Some(v.key.to_string());
                        }
                        if let Some(symbols) = state.symbols.as_ref().filter(|_| v.placeable) {
                            let edit = ui.add_enabled(symbols.contains(v.key.as_ref()), egui::Button::new(tr("Edit symbol")));
                            let edit = edit.on_hover_text(tr("Opens it in the symbol editor; a change shows on every placement in the project"));
                            if edit.on_disabled_hover_text(tr("The project does not have this symbol yet: place the variant first")).clicked() {
                                state.edit_symbol = Some(v.key.to_string());
                            }
                        }
                        if icons::text_button(ui, Icon::Delete, tr("Remove")).on_hover_text(tr("Symbols already placed stay as they are; another import of the part does not bring the variant back")).clicked() {
                            remove = Some(v.key.to_string());
                        }
                    });
                    if !v.unresolved.is_empty() {
                        egui::CollapsingHeader::new(tr_fmt!("Unresolved placements ({})", v.unresolved.len())).id_salt("unresolved").show(ui, |ui| {
                            for r in v.unresolved {
                                let text = |key: &str| r[key].as_str().unwrap_or_default();
                                let designations: Vec<&str> = r["designations"].as_array().into_iter().flatten().filter_map(|d| d.as_str()).collect();
                                ui.label(format!("{}  {}  {}  {}", text("master"), text("object"), text("plug"), designations.join("; "))).on_hover_text(text("reason"));
                            }
                        });
                    }
                });
            });
        });
    }
    if let Some(key) = default {
        part.set_default_eplan_variant(&key);
    }
    if let Some(key) = remove {
        part.remove_eplan_variant(&key);
    }
}

/// Parses a model file and assigns it to the part. Returns a status message.
pub fn apply_model(part: &mut Part, kind: ModelKind, name: &str, bytes: &[u8]) -> Result<String, String> {
    Ok(assign_model(part, name, read_model(kind, name, bytes)?))
}

/// A model read from a file: a 2D front view, a 3D model, that of a mounting plate,
/// a light distribution, a macro or a product picture ([`Part::picture`]).
pub enum Model {
    Front2d(DxfViews),
    Mesh3d(Mesh3d, Missing),
    MountingPlate(Mesh3d, Missing),
    Photometry(Photometry),
    Macro(serde_json::Value),
    Picture(String),
}

/// The one window macro of a macro file, without the macros of the parts it brings.
fn parse_macro(bytes: &[u8]) -> Result<serde_json::Value, String> {
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(o) => {
                o.remove("native_macro");
                o.values_mut().for_each(strip);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut file: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut m = match file.get_mut("macros").and_then(|m| m.as_array_mut()) {
        Some(list) if list.len() == 1 => list.remove(0),
        Some(_) => serde_json::Value::Null,
        None => file,
    };
    if !m["clip"].is_object() || m["kind"] == "Page" {
        return Err(tr("The file does not hold exactly one window macro").into());
    }
    strip(&mut m);
    Ok(m)
}

/// Parses the model file `name` (STEP, IGES and Parasolid files are tessellated, which
/// can take long: the editor does it on another thread).
pub fn read_model(kind: ModelKind, name: &str, bytes: &[u8]) -> Result<Model, String> {
    match kind {
        ModelKind::Front2d if name.to_ascii_lowercase().ends_with(".dxf") => dxf_views::read(&openecraft_edz::decode_text(bytes)).map(Model::Front2d),
        ModelKind::Front2d => {
            let view = parse_svg(&String::from_utf8_lossy(bytes))?;
            Ok(Model::Front2d(DxfViews { views: vec![(ViewName::Drawing, view.into())], skipped: Vec::new() }))
        }
        ModelKind::Mesh3d => parse_model_3d(short_name(name), bytes).map(|(mesh, missing)| Model::Mesh3d(mesh, missing)),
        ModelKind::MountingPlate => parse_model_3d(short_name(name), bytes).map(|(mesh, missing)| Model::MountingPlate(mesh, missing)),
        ModelKind::Photometry => Ok(Model::Photometry(parse_photometry(short_name(name), bytes)?)),
        ModelKind::Macro => parse_macro(bytes).map(Model::Macro),
        ModelKind::Picture => openecraft_edz::picture::thumbnail(bytes).map(Model::Picture).ok_or_else(|| tr_fmt!("{} is not a PNG or JPEG image", short_name(name))),
    }
}

/// The number of faces a model lacks and the types of their entities, some of them if many.
fn left_out(missing: &Missing) -> Option<String> {
    const SHOWN: usize = 5;
    let mut types: Vec<&str> = missing.types.iter().map(String::as_str).take(SHOWN).collect();
    if missing.types.len() > SHOWN {
        types.push("…");
    }
    match missing.faces {
        0 => None,
        n if types.is_empty() => Some(n.to_string()),
        n => Some(format!("{n} ({})", types.join(", "))),
    }
}

/// Assigns a model read from the file `name` to the part. Returns a status message.
pub fn assign_model(part: &mut Part, name: &str, model: Model) -> String {
    let file = short_name(name);
    let number = &part.number;
    let left_out = match &model {
        Model::Mesh3d(_, missing) | Model::MountingPlate(_, missing) => left_out(missing),
        _ => None,
    };
    let msg = match model {
        Model::Front2d(read) => {
            let front = read.views.into_iter().next().map(|(_, m)| m);
            let msg = tr_fmt!("{}: 2D front view with {} elements assigned to {}", file, front.as_ref().map_or(0, |m| m.prims.len()), number);
            part.model_2d = front;
            if read.skipped.is_empty() { msg } else { tr_fmt!("{} – not imported: {}", msg, read.skipped.join(", ")) }
        }
        Model::Mesh3d(m, _) => {
            let s = m.size();
            let msg = tr_fmt!("{}: 3D model with {} triangles ({} × {} × {} mm) assigned to {}", file, m.triangles.len(), format!("{:.1}", s[0]), format!("{:.1}", s[1]), format!("{:.1}", s[2]), number);
            // Parts without mounting data take the model size.
            if part.width <= 0.0 || part.height <= 0.0 {
                part.width = s[0];
                part.height = s[1];
                part.depth = s[2];
            }
            part.model_3d = Some(m.into());
            msg
        }
        Model::MountingPlate(m, _) => {
            let (s, number) = (m.size(), part.number.clone());
            match openecraft_parts::set_mounting_plate(part, s) {
                Some([w, h]) => tr_fmt!("{}: mounting plate of {} × {} mm for {}", file, w, h, number),
                None => tr_fmt!("{}: the model ({} × {} × {} mm) does not fit into {} as its mounting plate", file, format!("{:.1}", s[0]), format!("{:.1}", s[1]), format!("{:.1}", s[2]), number),
            }
        }
        Model::Photometry(p) => {
            let msg = tr_fmt!("{}: light distribution with {} lm assigned to {}", file, format!("{:.0}", p.flux()), number);
            part.photometry = Some(p.into());
            msg
        }
        Model::Macro(m) => {
            let msg = tr_fmt!("{}: macro {} assigned to {}", file, m["name"].as_str().unwrap_or_default(), number);
            part.native_macro = Some(m.into());
            msg
        }
        Model::Picture(picture) => {
            part.picture = picture;
            tr_fmt!("{}: product picture assigned to {}", file, number)
        }
    };
    match left_out {
        Some(faces) => tr_fmt!("{} – unreadable faces left out: {}", msg, faces),
        None => msg,
    }
}

/// Scaled drawing of a 2D front view.
pub fn model_2d_preview(ui: &mut egui::Ui, model: Option<&Model2d>, size: egui::Vec2) {
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let visuals = ui.visuals();
    painter.rect_filled(resp.rect, 4.0, visuals.extreme_bg_color);
    let Some(m) = model.filter(|m| m.width > 0.0 && m.height > 0.0) else {
        painter.text(resp.rect.center(), egui::Align2::CENTER_CENTER, tr("no 2D model"), egui::FontId::proportional(12.0), visuals.weak_text_color());
        return;
    };
    let zoom = ((size.x - 12.0) / m.width).min((size.y - 12.0) / m.height);
    let origin = resp.rect.center() - vec2(m.width, m.height) * zoom / 2.0;
    let map = |q: [f32; 2]| origin + vec2(q[0], q[1]) * zoom;
    painter.rect_filled(egui::Rect::from_two_pos(map([0.0, 0.0]), map([m.width, m.height])), 0.0, visuals.widgets.inactive.bg_fill);
    paint_model_2d(&painter, m, &map, zoom, Stroke::new(1.0, visuals.text_color()));
}

/// Draws the elements of a 2D front view; `map` turns model mm into screen positions.
fn paint_model_2d(painter: &egui::Painter, m: &Model2d, map: &dyn Fn([f32; 2]) -> Pos2, zoom: f32, line: Stroke) {
    let ink = line.color;
    for prim in &m.prims {
        match prim {
            Prim2d::Line { a, b } => {
                painter.line_segment([map(*a), map(*b)], line);
            }
            Prim2d::Rect { min, max, fill } => {
                let r = egui::Rect::from_two_pos(map(*min), map(*max));
                if *fill {
                    painter.rect_filled(r, 0.0, ink);
                } else {
                    painter.rect_stroke(r, 0.0, line, egui::StrokeKind::Middle);
                }
            }
            Prim2d::Circle { c, r, fill } => {
                let r = (r * zoom).max(1.0);
                if *fill {
                    painter.circle_filled(map(*c), r, ink);
                } else {
                    painter.circle_stroke(map(*c), r, line);
                }
            }
            Prim2d::Polyline { pts, closed, fill } => {
                let v: Vec<Pos2> = pts.iter().map(|q| map(*q)).collect();
                painter.add(match (*closed, *fill) {
                    (true, true) => Shape::convex_polygon(v, ink, Stroke::NONE),
                    (true, false) => Shape::closed_line(v, line),
                    _ => Shape::line(v, line),
                });
            }
            Prim2d::Text { pos, text, size } => {
                let px = openecraft_base::text_height::em(*size, openecraft_base::text_height::UBUNTU_LIGHT_CAP) * zoom;
                if px >= 3.0 {
                    painter.text(map(*pos), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(px), ink);
                }
            }
        }
    }
}

/// Starting yaw and pitch of [`mesh_preview`].
const PREVIEW_VIEW: (f32, f32) = (0.6, 0.35);

/// Steepest view of [`mesh_preview`], short of straight down.
const PREVIEW_PITCH: f32 = 1.5;

/// Small shaded view of a mesh; drag to rotate, the view cube in the corner turns it to
/// a side, an edge or a corner.
pub fn mesh_preview(ui: &mut egui::Ui, mesh: &Mesh3d, size: egui::Vec2) {
    let (resp, painter) = ui.allocate_painter(size, Sense::drag());
    let id = resp.id.with("angles");
    let goal_id = resp.id.with("goal");
    let (mut yaw, mut pitch): (f32, f32) = ui.data(|d| d.get_temp(id)).unwrap_or(PREVIEW_VIEW);
    let mut goal: Option<(f32, f32)> = ui.data(|d| d.get_temp(goal_id));
    let orbit = |(yaw, pitch): (f32, f32), dl: egui::Vec2| (yaw - dl.x * 0.01, (pitch + dl.y * 0.01).clamp(-PREVIEW_PITCH, PREVIEW_PITCH));
    if resp.dragged() {
        (yaw, pitch) = orbit((yaw, pitch), resp.drag_delta());
        goal = None;
    }
    if let Some(g) = goal {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        (yaw, pitch, goal) = glide_angles((yaw, pitch), g, dt);
        ui.ctx().request_repaint();
    }
    let dark = ui.visuals().dark_mode;
    painter.rect_filled(resp.rect, 4.0, if dark { Color32::from_rgb(30, 32, 36) } else { Color32::from_rgb(232, 235, 240) });
    let s = mesh.size();
    let (min, _) = mesh.bounds();
    let c = [min[0] + s[0] / 2.0, min[1] + s[1] / 2.0, min[2] + s[2] / 2.0];
    let (eye, right, up, fwd) = Orbit { yaw, pitch, dist: 1.0, target: c }.basis();
    let view = sub(eye, c); // direction towards the viewer
    let radius = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1e-3) / 2.0;
    let scale = size.x.min(size.y) * 0.45 / radius;
    let center = resp.rect.center();
    let light = norm([0.35, 0.75, 0.55]);
    // Painted back to front (depth: distance along `fwd`, larger is farther): small
    // pieces keep large faces from covering what is in front of them, nearer faces
    // are a little lighter, and the sharp edges are drawn over their faces.
    let limit = radius * 0.12;
    let depth_of = |q: [f32; 3]| dot(sub(q, c), fwd);
    let screen = |q: [f32; 3]| {
        let d = sub(q, c);
        center + vec2(dot(d, right), -dot(d, up)) * scale
    };
    let normals: Vec<[f32; 3]> = mesh.triangles.iter().map(|t| {
        let v = t.map(|i| mesh.vertices[i as usize]);
        norm(cross(sub(v[1], v[0]), sub(v[2], v[0])))
    }).collect();
    let facing: Vec<bool> = normals.iter().map(|n| dot(*n, view) > 1e-6).collect();
    let mut items: Vec<(f32, [Pos2; 3], Option<Color32>)> = Vec::new();
    let mut pieces = Vec::new();
    for (k, t) in mesh.triangles.iter().enumerate() {
        if !facing[k] {
            continue;
        }
        let shade = 0.5 + 0.5 * dot(normals[k], light).max(0.0);
        pieces.clear();
        split_triangle(t.map(|i| mesh.vertices[i as usize]), limit, &mut pieces);
        for v in &pieces {
            let depth = v.iter().map(|q| depth_of(*q)).sum::<f32>() / 3.0;
            let near = 14.0 * (0.5 - depth / (2.0 * radius));
            let color = match mesh.color(k) {
                // A painted mesh in its colours, shaded the same way.
                Some(rgb) => {
                    let [r, g, b] = rgb.map(|v| (v as f32 * (0.35 + 0.75 * shade) + near).clamp(0.0, 255.0) as u8);
                    Color32::from_rgb(r, g, b)
                }
                None => {
                    let g = (180.0 * shade + near).clamp(0.0, 240.0) as u8;
                    Color32::from_rgb(g, g.saturating_add(6), g.saturating_add(14))
                }
            };
            items.push((depth, v.map(screen), Some(color)));
        }
    }
    for (a, b, faces) in sharp_edges(mesh, &normals) {
        if !faces.iter().any(|&f| facing[f]) {
            continue;
        }
        let n = ((dot(sub(a, b), sub(a, b)).sqrt() / limit).ceil() as usize).clamp(1, 64);
        for i in 0..n {
            let at = |t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            let (p, q) = (at(i as f32 / n as f32), at((i + 1) as f32 / n as f32));
            let (sp, sq) = (screen(p), screen(q));
            items.push(((depth_of(p) + depth_of(q)) / 2.0 - limit * 0.6, [sp, sq, sq], None));
        }
    }
    items.sort_by(|a, b| b.0.total_cmp(&a.0));
    let ink = if dark { Color32::from_rgba_unmultiplied(10, 12, 16, 220) } else { Color32::from_rgba_unmultiplied(40, 46, 58, 200) };
    // One mesh without feathering: the pieces of a face meet without seams; edges are
    // thin quads in the same order.
    let mut out = egui::Mesh::default();
    for (_, pts, color) in items {
        let base = out.vertices.len() as u32;
        match color {
            Some(color) => {
                for q in pts {
                    out.colored_vertex(q, color);
                }
                out.add_triangle(base, base + 1, base + 2);
            }
            None if (pts[1] - pts[0]).length() > 1e-3 => {
                let d = pts[1] - pts[0];
                let n = vec2(-d.y, d.x).normalized() * 0.6;
                for q in [pts[0] - n, pts[0] + n, pts[1] + n, pts[1] - n] {
                    out.colored_vertex(q, ink);
                }
                out.add_triangle(base, base + 1, base + 2);
                out.add_triangle(base, base + 2, base + 3);
            }
            None => {}
        }
    }
    painter.add(Shape::mesh(out));
    if resp.hovered() {
        painter.text(resp.rect.left_bottom() + vec2(4.0, -4.0), egui::Align2::LEFT_BOTTOM, tr("Drag to turn the model"), egui::FontId::proportional(10.0), Color32::GRAY);
    }
    let cube = ViewCube::compact();
    let centre = resp.rect.right_top() + vec2(-cube.size().x / 2.0 - 2.0, cube.size().y / 2.0 + 2.0);
    let aim = goal.unwrap_or((yaw, pitch));
    match cube.show(ui, resp.id.with("view_cube"), centre, yaw, pitch) {
        Some(Action::Look(d)) => {
            let (y, p) = view_from(d, aim.0);
            goal = Some((y, p.clamp(-PREVIEW_PITCH, PREVIEW_PITCH)));
        }
        Some(Action::Turn(q)) => goal = Some((quarter_turn(aim.0, q), aim.1)),
        Some(Action::Home) => goal = Some(PREVIEW_VIEW),
        Some(Action::Orbit(dl)) => {
            (yaw, pitch) = orbit((yaw, pitch), dl);
            goal = None;
        }
        Some(Action::Fit) | None => {}
    }
    if goal.is_some() {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| {
        d.insert_temp(id, (yaw, pitch));
        match goal {
            Some(g) => {
                d.insert_temp(goal_id, g);
            }
            None => {
                d.remove::<(f32, f32)>(goal_id);
            }
        }
    });
}

/// Yaw and pitch a step of `dt` seconds on the way to `goal` (the shorter way round);
/// no goal once there.
fn glide_angles((yaw, pitch): (f32, f32), goal: (f32, f32), dt: f32) -> (f32, f32, Option<(f32, f32)>) {
    use std::f32::consts::{PI, TAU};
    let t = 1.0 - (-dt * 10.0).exp();
    let turn = (goal.0 - yaw + PI).rem_euclid(TAU) - PI;
    let (yaw, pitch) = (yaw + turn * t, pitch + (goal.1 - pitch) * t);
    if (turn * (1.0 - t)).abs() < 1e-3 && (goal.1 - pitch).abs() < 1e-3 {
        (goal.0, goal.1, None)
    } else {
        (yaw, pitch, Some(goal))
    }
}

/// An edge of a mesh: both ends and the triangles it belongs to.
type Edge = ([f32; 3], [f32; 3], Vec<usize>);

/// Sharp edges of a mesh with the triangles they belong to: at the border or between
/// faces at more than 20°, found by position so that meshes without shared vertices
/// (STL) work too; none for very large meshes.
fn sharp_edges(mesh: &Mesh3d, normals: &[[f32; 3]]) -> Vec<Edge> {
    if mesh.triangles.len() > 20_000 {
        return Vec::new();
    }
    let key = |v: [f32; 3]| v.map(|x| (x * 100.0).round() as i64);
    let mut edges: std::collections::HashMap<([i64; 3], [i64; 3]), Edge> = std::collections::HashMap::new();
    for (k, t) in mesh.triangles.iter().enumerate() {
        for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (a, b) = (mesh.vertices[i as usize], mesh.vertices[j as usize]);
            let (ka, kb) = (key(a), key(b));
            let id = if ka < kb { (ka, kb) } else { (kb, ka) };
            edges.entry(id).or_insert_with(|| (a, b, Vec::new())).2.push(k);
        }
    }
    edges.into_values().filter(|(_, _, f)| f.len() != 2 || dot(normals[f[0]], normals[f[1]]) < 0.94).collect()
}

/// Splits a triangle at the middle of its longest edge until no edge is longer than
/// `limit` (at most 64 pieces).
fn split_triangle(v: [[f32; 3]; 3], limit: f32, out: &mut Vec<[[f32; 3]; 3]>) {
    fn go(v: [[f32; 3]; 3], limit: f32, depth: u32, out: &mut Vec<[[f32; 3]; 3]>) {
        let len = |a: [f32; 3], b: [f32; 3]| dot(sub(a, b), sub(a, b));
        let edges = [len(v[0], v[1]), len(v[1], v[2]), len(v[2], v[0])];
        let k = (0..3).max_by(|&a, &b| edges[a].total_cmp(&edges[b])).unwrap_or(0);
        if depth >= 6 || edges[k] <= limit * limit {
            out.push(v);
            return;
        }
        let (a, b, c) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
        let m = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.0);
        go([a, m, c], limit, depth + 1, out);
        go([m, b, c], limit, depth + 1, out);
    }
    go(v, limit, 0, out);
}

/// The quantity unit as shown: the default unit (pieces) in the user's language.
pub fn quantity_unit(unit: &str) -> &str {
    if unit == "pcs" { tr("pcs") } else { unit }
}

/// Most product pictures kept as textures; the ones shown longest ago are freed.
const PICTURES_KEPT: usize = 16;

/// The decoded product picture of a part as a texture, kept while it is among the last
/// [`PICTURES_KEPT`] shown.
fn picture_texture(ctx: &egui::Context, picture: &str) -> Option<egui::TextureHandle> {
    use std::hash::{Hash, Hasher};
    type Kept = Vec<(u64, Option<egui::TextureHandle>)>;
    let mut h = std::hash::DefaultHasher::new();
    picture.hash(&mut h);
    let key = h.finish();
    let id = egui::Id::unique("openecraft_part_pictures");
    let mut kept: Kept = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let texture = match kept.iter().position(|(k, _)| *k == key) {
        Some(i) => kept.remove(i).1,
        None => {
            let image = openecraft_parts::base64::decode(picture).and_then(|bytes| crate::pictures::decode(&bytes, crate::pictures::max_side(ctx)));
            image.map(|img| ctx.load_texture("part_picture", img, egui::TextureOptions::LINEAR))
        }
    };
    kept.push((key, texture.clone()));
    if kept.len() > PICTURES_KEPT {
        kept.remove(0);
    }
    ctx.data_mut(|d| d.insert_temp(id, kept));
    texture
}

/// The product picture of a part ([`Part::picture`]), at most `max` points wide and
/// high; nothing for parts without one.
pub fn part_picture(ui: &mut egui::Ui, part: &Part, max: f32) {
    if part.picture.is_empty() {
        return;
    }
    if let Some(texture) = picture_texture(ui.ctx(), &part.picture) {
        let size = texture.resolution_vec2();
        let scale = (max / size.x.max(size.y)).min(1.0);
        ui.add(egui::Image::new((texture.id(), size * scale)));
    }
}

/// The wires the connection points of a part take, e.g. `0.2 – 1.5 mm², 1 wire per
/// connection point`; empty without such data.
pub fn wire_summary(p: &Part) -> String {
    let limited: Vec<&ConnectionPoint> = p.connection_points.iter().filter(|c| c.has_wire_limits()).collect();
    if limited.is_empty() {
        return String::new();
    }
    let smallest = limited.iter().map(|c| c.min_cross_section).filter(|v| *v > 0.0).fold(f32::INFINITY, f32::min);
    let largest = limited.iter().map(|c| c.max_cross_section).fold(0.0, f32::max);
    let wires = limited.iter().map(|c| c.max_wires).max().unwrap_or(0);
    let mm2 = |v: f32| openecraft_i18n::decimal(v.into(), 2).trim_end_matches('0').trim_end_matches(['.', ',']).to_string();
    let range = match (smallest.is_finite(), largest > 0.0) {
        (true, true) => tr_fmt!("{} – {} mm²", mm2(smallest), mm2(largest)),
        (true, false) => tr_fmt!("from {} mm²", mm2(smallest)),
        (false, true) => tr_fmt!("up to {} mm²", mm2(largest)),
        (false, false) => String::new(),
    };
    match (range.is_empty(), wires) {
        (_, 0) => range,
        (true, n) => tr_fmt!("{} wires per connection point", n),
        (false, n) => tr_fmt!("{}, {} wires per connection point", range, n),
    }
}

/// The clearances of a part, e.g. `25 mm above, 25 mm below`; empty without any.
fn clearance_summary(md: &MountingData) -> String {
    let n = |v: f32| openecraft_i18n::decimal(v.into(), 1).trim_end_matches('0').trim_end_matches(['.', ',']).to_string();
    let mut sides = Vec::new();
    if md.clearance_top > 0.0 {
        sides.push(tr_fmt!("{} mm above", n(md.clearance_top)));
    }
    if md.clearance_bottom > 0.0 {
        sides.push(tr_fmt!("{} mm below", n(md.clearance_bottom)));
    }
    if md.clearance_left > 0.0 {
        sides.push(tr_fmt!("{} mm left", n(md.clearance_left)));
    }
    if md.clearance_right > 0.0 {
        sides.push(tr_fmt!("{} mm right", n(md.clearance_right)));
    }
    if md.clearance_front > 0.0 {
        sides.push(tr_fmt!("{} mm in front", n(md.clearance_front)));
    }
    sides.join(", ")
}

/// The links of a part or a catalog to edit: kind, address, archived copy and name; a
/// new address without a kind gets the kind it suggests ([`LinkKind::guess`]).
pub fn links_editor(ui: &mut egui::Ui, id: &str, links: &mut Vec<PartLink>) {
    let hint = "https://…";
    let mut remove = None;
    if !links.is_empty() {
        let cols = [
            Column::new("kind", tr("Kind")),
            Column::new("url", tr("Address")),
            Column::new("archive", tr("Archived copy")),
            Column::new("title", tr("Name")),
            Column::new("actions", "").fixed(200.0),
        ];
        let mut table = Table::new(ui, ("links_editor", id), &cols).max_height(240.0);
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => links.iter().take(500).map(|l| tr(l.kind.title())).collect(),
                    1 => links.iter().take(500).map(|l| l.url.as_str()).collect(),
                    2 => links.iter().take(500).map(|l| l.archive_url.as_deref().unwrap_or("")).collect(),
                    3 => links.iter().take(500).map(|l| l.title.as_str()).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, links.iter().map(|l| tr(l.kind.title()))),
                1 => table.fit_content(ui, col, links.iter().map(|l| l.url.as_str())),
                2 => table.fit_content(ui, col, links.iter().map(|l| l.archive_url.as_deref().unwrap_or(""))),
                3 => table.fit_content(ui, col, links.iter().map(|l| l.title.as_str())),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..links.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => tr(links[i].kind.title()),
                    1 => links[i].url.as_str(),
                    2 => links[i].archive_url.as_deref().unwrap_or(""),
                    3 => links[i].title.as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        table.hold_order(ui, &mut order);
        table.show(ui, order.len(), |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let l = &mut links[i];
            row.col(|ui| {
                let w = ui.available_width().max(40.0);
                egui::ComboBox::from_id_salt((id, i)).selected_text(tr(l.kind.title())).width(w).show_ui(ui, |ui| {
                    for k in LinkKind::ALL {
                        ui.selectable_value(&mut l.kind, k, tr(k.title()));
                    }
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    if ui.add(crate::ui_kit::text_field(ui, &mut l.url, w).hint_text(hint)).changed() && l.kind == LinkKind::Other {
                        l.kind = LinkKind::guess(&l.url);
                    }
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let mut archive = l.archive_url.clone().unwrap_or_default();
                    let w = ui.available_width().max(40.0);
                    if ui.add(crate::ui_kit::text_field(ui, &mut archive, w).hint_text(hint)).changed() {
                        l.archive_url = if archive.trim().is_empty() { None } else { Some(archive) };
                    }
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(crate::ui_kit::text_field(ui, &mut l.title, w).hint_text(tr(l.kind.title())));
                });
            });
            row.col(|ui| {
                ui.horizontal(|ui| {
                    if let Some(r) = crate::links::link(ui, "🔗", &l.url) {
                        r.on_hover_text(if l.is_web() { tr("Open in the browser") } else { tr("Open link") });
                    } else if !l.url.trim().is_empty() {
                        ui.colored_label(ui.visuals().warn_fg_color, "⚠").on_hover_text(tr("Only web and e-mail addresses (http, https, mailto) are links"));
                    }
                    if let Some(archive) = l.archive() {
                        if openecraft_parts::is_http_url(archive) {
                            ui.hyperlink_to(tr("Archived copy"), archive).on_hover_text(archive);
                        } else {
                            ui.colored_label(ui.visuals().warn_fg_color, "⚠").on_hover_text(tr("The archived copy needs a web address (http, https)"));
                        }
                    }
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        remove = Some(i);
                    }
                });
            });
        });
    }
    if let Some(i) = remove {
        links.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Add link")).clicked() {
        links.push(PartLink::default());
    }
}

/// Links to open: kind, then the name or the site of each.
pub fn links_list(ui: &mut egui::Ui, links: &[PartLink]) {
    let ctx = ui.ctx().clone();
    for l in links.iter().filter(|l| crate::links::opens(&ctx, &l.url)) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr(l.kind.title())).weak());
            let text = if l.title.trim().is_empty() { l.site().to_string() } else { l.title.trim().to_string() };
            crate::links::link(ui, &text, &l.url).map(|r| r.on_hover_text(l.url.trim()));
            if let Some(archive) = l.archive().filter(|u| openecraft_parts::is_http_url(u)) {
                ui.hyperlink_to(tr("Archived copy"), archive).on_hover_text(archive);
            }
        });
    }
}

/// Conflicting source claims of a part, read only: the field, why its value is kept,
/// and what each source says.
pub fn discrepancies_list(ui: &mut egui::Ui, discrepancies: &[Discrepancy]) {
    if discrepancies.is_empty() {
        return;
    }
    ui.strong(tr("Source discrepancies"));
    for d in discrepancies {
        ui.add_space(4.0);
        ui.label(RichText::new(d.field.trim()).monospace().weak());
        if !d.reason.trim().is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Reason")).weak());
                ui.add(egui::Label::new(d.reason.trim()).wrap());
            });
        }
        if !d.sources.is_empty() {
            ui.label(RichText::new(tr("Sources")).weak());
            for s in &d.sources {
                ui.horizontal_wrapped(|ui| {
                    ui.label(s.value.trim());
                    if !s.source.trim().is_empty() {
                        ui.label(RichText::new(s.source.trim()).weak());
                    }
                    let url = s.url.trim();
                    if openecraft_parts::is_http_url(url) {
                        ui.hyperlink_to(url, url).on_hover_text(url);
                    } else if !url.is_empty() {
                        ui.label(RichText::new(url).weak());
                    }
                    if let Some(archive) = s.archive().filter(|u| openecraft_parts::is_http_url(u)) {
                        ui.hyperlink_to(tr("Archived copy"), archive).on_hover_text(archive);
                    }
                    if !s.retrieved.trim().is_empty() {
                        ui.label(RichText::new(s.retrieved.trim()).weak());
                    }
                });
            }
        }
    }
}

/// Read only summary of a part, top down whatever the layout of `ui` (in a row, its
/// texts would not wrap and widen the window).
pub fn part_summary(ui: &mut egui::Ui, p: &Part) {
    ui.vertical(|ui| {
        ui.label(RichText::new(&p.number).monospace().strong());
        ui.label(&p.description);
        part_picture(ui, p, 200.0);
        egui::Grid::new("sum").num_columns(2).show(ui, |ui| {
            for (k, v) in [
                (tr("Manufacturer"), p.manufacturer.clone()),
                (tr("Type number"), p.type_number.clone()),
                (tr("Order number"), p.order_number.clone()),
                (tr("Product group"), format!("{} / {}", group_text(&p.group), group_text(&p.subgroup))),
                (tr("Voltage / current"), format!("{} {}", p.voltage, p.current)),
                (tr("Price"), if p.price > 0.0 { format!("{} {} / {} {}", openecraft_i18n::decimal(p.price.into(), 2), p.currency, p.price_unit, quantity_unit(&p.quantity_unit)) } else { String::new() }),
                (tr("Further prices"), p.prices.iter().filter(|(_, l)| l.price > 0.0).map(|(c, l)| format!("{} {c} / {}", openecraft_i18n::decimal(l.price.into(), 2), l.price_unit)).collect::<Vec<_>>().join(", ")),
                (tr("Dimensions"), if p.width > 0.0 || p.height > 0.0 || p.depth > 0.0 { tr_fmt!("{} × {} × {} mm", p.width, p.height, p.depth) } else { String::new() }),
                (tr("Functions"), p.template_summary()),
                (tr("Accessories"), p.accessories.iter().filter(|n| !n.starts_with(openecraft_parts::accessory::LIST_KEY)).cloned().collect::<Vec<_>>().join(", ")),
                (tr("Fits"), p.fits.join(", ")),
                (tr("Lifecycle"), if p.lifecycle.is_active() { String::new() } else { tr(p.lifecycle.title()).to_string() }),
                (tr("Successor"), p.successor.clone()),
                (tr("Wall mounting"), if p.wall_mountable() { tr("yes").to_string() } else { String::new() }),
                (tr("Floor mounting"), if p.floor_standing() { tr("yes").to_string() } else { String::new() }),
                (tr("Mounting"), p.mounting.clone()),
                (tr("Mounting holes"), p.data_value("Mounting holes").unwrap_or_default()),
                (tr("Cutout"), p.data_value("Cutout").unwrap_or_default()),
                (tr("Door cutout"), p.data_value("Door cutout").unwrap_or_default()),
                (tr("Front cutout"), p.data_value("Front cutout").unwrap_or_default()),
                (tr("Clearances"), clearance_summary(&p.mounting_data)),
                (tr("Wire connection"), wire_summary(p)),
            ] {
                if !v.trim().is_empty() && v.trim() != "/" {
                    ui.label(RichText::new(k).weak());
                    // A grid lays text out on one line: long values widened the window (#774).
                    ui.add(egui::Label::new(v).wrap());
                    ui.end_row();
                }
            }
        });
        let links = p.all_links();
        if links.iter().any(|l| crate::links::opens(ui.ctx(), &l.url)) {
            ui.add_space(4.0);
            ui.strong(tr("Links"));
            links_list(ui, &links);
        }
        if !p.discrepancies.is_empty() {
            ui.add_space(4.0);
            discrepancies_list(ui, &p.discrepancies);
        }
    });
}

/// Polar diagram of a light distribution: the light in the plane C0-C180 (strong line)
/// and in the plane C90-C270 (thin line) around the luminaire, straight down at the
/// bottom, the largest intensity on the outer circle.
pub fn photometry_preview(ui: &mut egui::Ui, p: &Photometry, size: egui::Vec2) {
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let visuals = ui.visuals();
    painter.rect_filled(resp.rect, 4.0, visuals.extreme_bg_color);
    let centre = resp.rect.center();
    let radius = size.x.min(size.y) / 2.0 - 8.0;
    let grid = Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.5));
    painter.circle_stroke(centre, radius, grid);
    painter.circle_stroke(centre, radius / 2.0, grid);
    painter.line_segment([centre - vec2(radius, 0.0), centre + vec2(radius, 0.0)], grid);
    painter.line_segment([centre - vec2(0.0, radius), centre + vec2(0.0, radius)], grid);
    for (c, stroke) in [(90.0, Stroke::new(1.0, visuals.text_color())), (0.0, Stroke::new(2.0, visuals.strong_text_color()))] {
        let outline: Vec<Pos2> = p.polar(c).into_iter().map(|q| centre + vec2(q[0], q[1]) * radius).collect();
        painter.add(Shape::closed_line(outline, stroke));
    }
}

#[cfg(test)]
mod tests;
