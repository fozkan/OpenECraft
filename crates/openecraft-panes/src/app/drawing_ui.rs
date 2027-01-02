//! Schematic editing beyond symbols and wires: drawing tools, layers, dimensions,
//! images, connection and cable definitions, property placement, and the
//! connection / cable / layer navigators.

use super::plugins_ui::{move_args, run_named};
use super::properties_panel::PropertiesState;
use super::{edit_step, Message};
use crate::editor::Editor;
use crate::session::Session;
use crate::style::Level;
use openecraft_api::Plugins;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_core::model::Project;
use openecraft_core::engine::Object;
use openecraft_core::graphics::{self, DefaultLayers};
use openecraft_core::index::{Index, Loc};
use openecraft_core::model::*;
use openecraft_core::symbols::Anchor;
use openecraft_core::render::{self, Draw, Ink};
use openecraft_core::netlist::{junctions, pin_designation, PinRef};
use openecraft_core::parts::PartsDb;
use openecraft_core::unplaced::{self, NewDevices};
use openecraft_core::{conndef, forms, potentials, properties, props, references, structure, translation};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table};
use super::attrs::{Attr, PlaceRows};
use super::xref_ui::interruption_title;
use egui::RichText;
use std::collections::BTreeSet;

mod attrs;
mod cable_def;
pub use attrs::layer_step;
pub mod steps;
use steps::{drawing_step, same, Done, Step};

/// The field of the name of a point, or (`all`) of all points with it.
fn name_id(point: u64, all: bool) -> egui::Id {
    egui::Id::unique(("interruption_name", point, all))
}

/// A name that is handed over with Enter or when the field is left (Escape gives it up), and whether Enter was pressed.
fn name_field(ui: &mut egui::Ui, point: u64, all: bool, current: &str, hint: &str) -> (Option<String>, bool) {
    let id = name_id(point, all);
    let kept = id.with("typed");
    let mut text = ui.data(|d| d.get_temp::<String>(kept)).unwrap_or_else(|| current.to_string());
    let field = ui.add(egui::TextEdit::singleline(&mut text).id(id).hint_text(hint).desired_width(120.0));
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(kept, text));
    }
    if !field.lost_focus() {
        // What was typed into a field that went away is not for the points selected next.
        if !field.has_focus() {
            ui.data_mut(|d| d.remove::<String>(kept));
        }
        return (None, false);
    }
    let typed = ui.data_mut(|d| d.remove_temp::<String>(kept));
    let (escape, enter) = ui.input(|i| (i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::Enter)));
    (typed.filter(|t| !escape && t.trim() != current), enter)
}

/// A word as a label. The catalogs have "Incoming" as the infeed of a board, so the types are translated in lower case.
fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// The types of the interruption point in one row, each with its picture and name: the one that was clicked.
fn point_types(ui: &mut egui::Ui, selected: impl Fn(bool) -> bool) -> Option<bool> {
    let mut clicked = None;
    for outgoing in [false, true] {
        let picture = point_preview(ui, Some(outgoing), selected(outgoing));
        let name = ui.selectable_label(selected(outgoing), capitalized(if outgoing { tr("outgoing") } else { tr("incoming") }));
        if picture.clicked() || name.clicked() {
            clicked = Some(outgoing);
        }
    }
    clicked
}

/// The type of the interruption points `syms` of a page in one row, with a button that takes it away, and what the points
/// of the project refer to: the step to do.
pub fn interruption_direction(ui: &mut egui::Ui, prj: &Project, plugins: &Plugins, pi: usize, syms: &[usize]) -> Option<Step> {
    let page = &prj.pages[pi];
    let directions: Vec<Option<bool>> = syms.iter().map(|&i| references::chain_direction(prj, &page.symbols[i])).collect();
    let all = |d: Option<bool>| directions.iter().all(|own| *own == d);
    let row = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let chosen = point_types(ui, |outgoing| all(Some(outgoing)));
        if !all(None) && icons::button(ui, Icon::Undo, tr("From the arrow")).clicked() {
            return Some("");
        }
        chosen.map(|outgoing| if outgoing { "Outgoing" } else { "Incoming" })
    });
    row.response.on_hover_text(tr("In a chain an incoming point refers to the previous page, an outgoing one to the next. From the arrow: to the right or down is outgoing."));
    let rows: Vec<(usize, u64)> = syms.iter().map(|&i| (i, page.symbols[i].id)).collect();
    let sources = syms.iter().filter(|&&i| references::star_source(&page.symbols[i])).count();
    let some = sources > 0 && sources < syms.len();
    let mut source = sources == syms.len();
    let star = ui.add_enabled(plugins.command("set_star_source").is_some(), egui::Checkbox::new(&mut source, tr("Star source")).indeterminate(some));
    let star = star.on_hover_text(tr("All other points of this name refer to the source and the source to them, whatever the project sets below.")).changed();
    let mode = interruption_mode(ui, prj, plugins);
    let direction = row.inner.map(|value| Step::InterruptionDirection(pi, rows.clone(), value.into()));
    direction.or_else(|| star.then_some(Step::StarSource(pi, rows, source))).or(mode)
}

/// What the interruption points of the project refer to, as in the cross reference settings, below their type, which only
/// counts in a chain: the step to do.
fn interruption_mode(ui: &mut egui::Ui, prj: &Project, plugins: &Plugins) -> Option<Step> {
    let mode = prj.xref.interruptions;
    if mode != InterruptionMode::Chain {
        ui.weak(tr("The direction only counts with Chain"));
    }
    let can = plugins.command("set_cross_references").is_some();
    let mut chosen = mode;
    ui.label(tr("Interruption points refer to"));
    ui.add_enabled_ui(can, |ui| {
        let title = interruption_title(mode);
        let combo = egui::ComboBox::from_id_salt("intr_mode").selected_text(title).width(ui.available_width()).truncate().show_ui(ui, |ui| {
            for m in InterruptionMode::ALL {
                ui.selectable_value(&mut chosen, m, interruption_title(m));
            }
        });
        combo.response.on_hover_text(title);
    });
    if !can {
        ui.weak(tr("The plugin of this command is switched off"));
    }
    ui.weak(tr("Applies to the whole project, as in Connections › Cross references"));
    (chosen != mode).then_some(Step::InterruptionMode(chosen))
}

/// A type of the interruption point as a button: its arrow to the right, with a dot at the connection point and the
/// conductor from it.
fn point_preview(ui: &mut egui::Ui, outgoing: Option<bool>, selected: bool) -> egui::Response {
    use openecraft_core::symbols::Prim;
    let side = ui.spacing().interact_size.y + 4.0;
    let k = side / 6.0;
    let (resp, painter) = ui.allocate_painter(egui::vec2(9.0 * k, side), egui::Sense::click());
    let stroke = if selected { ui.visuals().selection.stroke } else { ui.visuals().widgets.inactive.fg_stroke };
    painter.rect_stroke(resp.rect, 3.0, stroke, egui::StrokeKind::Inside);
    let Some(def) = openecraft_core::interruption::point_def(outgoing != Some(false)) else { return resp };
    // The symbol runs down from its connection point; an incoming one lies left of it.
    let along = if outgoing == Some(false) { -1.0 } else { 1.0 };
    let at = |x: f32, y: f32| resp.rect.center() + egui::vec2(along * y * k, x * k);
    let line = egui::Stroke::new(1.5, stroke.color);
    painter.line_segment([at(0.0, -3.5), at(0.0, 0.0)], line);
    for prim in &def.prims {
        match prim {
            Prim::Line { a, b, .. } => {
                painter.line_segment([at(a.x, a.y), at(b.x, b.y)], line);
            }
            Prim::Poly { pts, .. } => {
                painter.add(egui::Shape::convex_polygon(pts.iter().map(|q| at(q.x, q.y)).collect(), stroke.color, egui::Stroke::NONE));
            }
            _ => {}
        }
    }
    painter.circle_filled(at(0.0, 0.0), 0.55 * k, stroke.color);
    resp
}

/// A small T with the diagonal of a variant and the targets numbered as in the
/// connection symbols of EPLAN (the source port has no number).
pub fn junction_preview(ui: &mut egui::Ui, j: &Junction, selected: bool) -> egui::Response {
    use openecraft_core::geom::{p, P};
    let side = crate::style::large_row(ui.spacing());
    let (resp, painter) = ui.allocate_painter(egui::Vec2::splat(side), egui::Sense::click());
    let rect = resp.rect;
    let stroke = if selected { ui.visuals().selection.stroke } else { ui.visuals().widgets.inactive.fg_stroke };
    painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
    let c = rect.center();
    let k = 1.6 * side / 44.0;
    let at = |q: P| egui::pos2(c.x + q.x * k, c.y + q.y * k);
    struct Painter<'a>(&'a egui::Painter, &'a dyn Fn(P) -> egui::Pos2, egui::Color32);
    impl Draw for Painter<'_> {
        fn line(&mut self, a: P, b: P, width: f32, _ink: Ink, _dashed: bool) {
            self.0.line_segment([(self.1)(a), (self.1)(b)], egui::Stroke::new(width * 4.0, self.2));
        }
        fn poly(&mut self, _pts: &[P], _closed: bool, _width: f32, _ink: Ink, _fill: bool) {}
        fn circle(&mut self, c: P, r: f32, _width: f32, _ink: Ink, _fill: bool) {
            self.0.circle_filled((self.1)(c), r * 1.6, self.2);
        }
        fn text(&mut self, pos: P, text: &str, size: f32, _h: openecraft_core::symbols::Anchor, _v: openecraft_core::render::VAnchor, _ink: Ink) {
            self.0.text((self.1)(pos), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(size * 3.0), self.2);
        }
    }
    let color = stroke.color;
    let mut d = Painter(&painter, &at, color);
    let reach = render::JUNCTION_R * 4.0;
    let flat = Junction { pos: p(0.0, 0.0), dot: false, ..j.clone() };
    for (a, b) in render::junction_arms(&flat, reach) {
        d.line(a, b, render::WIRE_W, Ink::Wire, false);
    }
    if j.is_corner() {
        return resp;
    }
    render::junction_symbol(&mut d, &flat, Ink::Wire, true, false);
    // The targets numbered: of a T-junction and a bridge from their source; a crossing
    // has none, every end is a source.
    if j.kind != JunctionKind::Crossing {
        for (i, (_, target)) in j.links().into_iter().enumerate() {
            let v = target.vector();
            let side = p(-v.y, v.x) * 2.6;
            d.text(v * (reach - 2.0) + side, &(i + 1).to_string(), 2.2, openecraft_core::symbols::Anchor::Center, openecraft_core::render::VAnchor::Middle, Ink::Text);
        }
    }
    resp
}

/// Selection of the layer of an item ("" is the default layer).
pub fn layer_combo(ui: &mut egui::Ui, id_source: &str, layer: &mut String, names: &[String]) {
    let shown = if layer.is_empty() { tr("(default)").to_string() } else { layer.clone() };
    egui::ComboBox::from_id_salt(id_source).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(layer, String::new(), tr("(default)"));
        for n in names.iter().filter(|n| !n.is_empty()) {
            ui.selectable_value(layer, n.clone(), n);
        }
    });
}

/// The layers of the items of `selection` that are on one ("" is the default layer).
pub fn selected_layers(page: &Page, selection: &BTreeSet<u64>) -> BTreeSet<String> {
    selection.iter().filter_map(|id| graphics::item_layer(page, *id)).map(String::from).collect()
}

/// The entries of a menu with the layers of the project; gives the one clicked. The layer of the selected items has a
/// check mark, unless they are on several (`current`).
pub fn layer_choices(ui: &mut egui::Ui, prj: &Project, current: &BTreeSet<String>) -> Option<String> {
    let mut chosen = None;
    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
        let names = graphics::layer_names(prj).into_iter().filter(|n| !n.is_empty());
        for name in std::iter::once(String::new()).chain(names) {
            let on = current.len() == 1 && current.contains(&name);
            let title = if name.is_empty() { tr("(default)") } else { &name };
            let entry = egui::Button::selectable(on, (icons::room(ui), title));
            let r = ui.add_enabled(on || crate::editor::layer_usable(prj, &name), entry).on_disabled_hover_text(tr("A hidden or locked layer cannot take new items"));
            if on {
                icons::before_text(ui, &r, Icon::Check, true);
            }
            if r.clicked() {
                chosen = Some(name);
                ui.close();
            }
        }
    });
    chosen
}

/// The name of a point of the segment table of `s`.
fn point_title(s: &Shape, role: graphics::segments::Role) -> String {
    use graphics::segments::Role;
    match role {
        Role::Start => tr("Start point").to_string(),
        Role::End => tr("End point").to_string(),
        Role::Corner(i) if s.kind == ShapeKind::Rect => openecraft_i18n::tr_fmt!("Corner {}", i + 1),
        Role::Corner(i) => openecraft_i18n::tr_fmt!("Point {}", i + 1),
        Role::Centre => tr("Centre").to_string(),
        Role::ArcStart => tr("Start of the arc").to_string(),
        Role::ArcEnd => tr("End of the arc").to_string(),
    }
}

/// The size of a shape that cannot be given: that of its points.
pub fn shape_size_rows(ui: &mut egui::Ui, s: &Shape, scale: f32) {
    let (extent, length) = graphics::shape_size(s);
    if matches!(s.kind, ShapeKind::Polyline | ShapeKind::Polygon | ShapeKind::Other(_)) {
        ui.label(tr("Size"));
        ui.label(format!("{:.1} × {:.1} mm", extent.x * scale, extent.y * scale));
        ui.end_row();
    } else if s.kind != ShapeKind::Arc {
        return;
    }
    ui.label(tr("Length"));
    ui.label(format!("{:.1} mm", length * scale));
    ui.end_row();
}

/// The segment table of a shape ([`graphics::segments`]): its points with coordinates from
/// `origin` (the base point of the page), the straight segments between them with their
/// length at the drawing scale `scale` and their angle, all typed; points of polylines,
/// polygons and splines are inserted and removed. Nothing for a shape without points.
#[allow(clippy::too_many_lines)]
pub fn segment_table(ui: &mut egui::Ui, s: &mut Shape, origin: openecraft_core::geom::P, scale: f32) {
    use graphics::segments;
    let points = segments::points(s);
    if points.is_empty() {
        return;
    }
    let segs = segments::segments(s);
    let free = matches!(s.kind, ShapeKind::Polyline | ShapeKind::Polygon);
    enum Act {
        Point(usize, openecraft_core::geom::P),
        Segment(usize, Option<f32>, Option<f32>),
        Insert(usize),
        Remove(usize),
    }
    let mut act = None;
    egui::CollapsingHeader::new(tr("Segment table")).id_salt("segment_table").default_open(true).show(ui, |ui| {
        if origin != openecraft_core::geom::P::default() {
            ui.weak(tr("Coordinates from the base point of the page"));
        }
        let pt_cols = [
            Column::new("point", tr("Point")),
            Column::new("x", tr("X (mm)")),
            Column::new("y", tr("Y (mm)")),
            Column::new("actions", "").fixed(32.0),
        ];
        let mut pt_table = Table::new(ui, "segment_points", &pt_cols).max_height(200.0);
        let pt_titles: Vec<String> = points.iter().map(|(role, _)| point_title(s, *role)).collect();
        let pt_xs: Vec<String> = points.iter().map(|(_, q)| format!("{:.3}", q.x - origin.x)).collect();
        let pt_ys: Vec<String> = points.iter().map(|(_, q)| format!("{:.3}", q.y - origin.y)).collect();
        if pt_table.fit_all_requested() {
            pt_table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => pt_titles.iter().take(500).map(String::as_str).collect(),
                    1 => pt_xs.iter().take(500).map(String::as_str).collect(),
                    2 => pt_ys.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = pt_table.auto_size_column() {
            match col {
                0 => pt_table.fit_content(ui, col, pt_titles.iter().map(String::as_str)),
                1 => pt_table.fit_content(ui, col, pt_xs.iter().map(String::as_str)),
                2 => pt_table.fit_content(ui, col, pt_ys.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut pt_order: Vec<usize> = (0..points.len()).collect();
        if let Some(sort) = pt_table.sort() {
            pt_order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => pt_titles[i].as_str(),
                    1 => pt_xs[i].as_str(),
                    2 => pt_ys[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        pt_table.hold_order(ui, &mut pt_order);
        pt_table.show(ui, pt_order.len(), |_, _| {}, |_, mut row| {
            let i = pt_order[row.index()];
            let (_, q) = points[i];
            row.col(|ui| {
                ui.add(egui::Label::new(&pt_titles[i]).truncate()).on_hover_text(&pt_titles[i]);
            });
            let (mut x, mut y) = (q.x - origin.x, q.y - origin.y);
            let mut changed = false;
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    changed |= ui.add(egui::DragValue::new(&mut x).speed(0.5).max_decimals(3)).changed();
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    changed |= ui.add(egui::DragValue::new(&mut y).speed(0.5).max_decimals(3)).changed();
                });
            });
            if changed {
                act = Some(Act::Point(i, openecraft_core::geom::p(x + origin.x, y + origin.y)));
            }
            row.col(|ui| {
                if free && ui.add_enabled_ui(segments::removable(s, i), |ui| icons::button(ui, Icon::Delete, tr("Removes the point"))).inner.clicked() {
                    act = Some(Act::Remove(i));
                }
            });
        });
        if segs.is_empty() {
            return;
        }
        ui.add_space(4.0);
        let seg_cols = [
            Column::new("segment", tr("Segment")),
            Column::new("length", tr("Length")),
            Column::new("angle", tr("Angle")),
            Column::new("actions", "").fixed(32.0),
        ];
        let mut seg_table = Table::new(ui, "segment_lengths", &seg_cols).max_height(200.0);
        let seg_names: Vec<String> = segs.iter().map(|g| {
            let (from, to) = if s.kind == ShapeKind::Rect { (g.from, g.to) } else { (g.from + 1, g.to + 1) };
            format!("{from} – {to}")
        }).collect();
        let seg_lens: Vec<String> = segs.iter().map(|g| format!("{:.2} mm", g.length * scale)).collect();
        let seg_angs: Vec<String> = segs.iter().map(|g| format!("{:.2} °", g.angle)).collect();
        if seg_table.fit_all_requested() {
            seg_table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => seg_names.iter().take(500).map(String::as_str).collect(),
                    1 => seg_lens.iter().take(500).map(String::as_str).collect(),
                    2 => seg_angs.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = seg_table.auto_size_column() {
            match col {
                0 => seg_table.fit_content(ui, col, seg_names.iter().map(String::as_str)),
                1 => seg_table.fit_content(ui, col, seg_lens.iter().map(String::as_str)),
                2 => seg_table.fit_content(ui, col, seg_angs.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut seg_order: Vec<usize> = (0..segs.len()).collect();
        if let Some(sort) = seg_table.sort() {
            seg_order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => seg_names[i].as_str(),
                    1 => seg_lens[i].as_str(),
                    2 => seg_angs[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        seg_table.hold_order(ui, &mut seg_order);
        seg_table.show(ui, seg_order.len(), |_, _| {}, |_, mut row| {
            let i = seg_order[row.index()];
            let g = &segs[i];
            row.col(|ui| {
                ui.label(&seg_names[i]);
            });
            if g.editable {
                let (mut l, mut a) = (g.length * scale, g.angle);
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        if ui.add(egui::DragValue::new(&mut l).range(0.0..=1_000_000.0).clamp_existing_to_range(false).speed(0.5 * scale).max_decimals(3).suffix(" mm")).changed() {
                            act = Some(Act::Segment(i, Some(l / scale), None));
                        }
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        if ui.add(egui::DragValue::new(&mut a).range(0.0..=360.0).clamp_existing_to_range(false).speed(1.0).max_decimals(3).suffix(" °")).changed() {
                            act = Some(Act::Segment(i, None, Some(a)));
                        }
                    });
                });
            } else {
                row.col(|ui| {
                    ui.label(&seg_lens[i]);
                });
                row.col(|ui| {
                    ui.label(&seg_angs[i]);
                });
            }
            row.col(|ui| {
                if free && icons::button(ui, Icon::Plus, tr("Inserts a point in the middle of the segment")).clicked() {
                    act = Some(Act::Insert(i));
                }
            });
        });
    });
    match act {
        Some(Act::Point(i, q)) => {
            segments::set_point(s, i, q);
        }
        Some(Act::Segment(i, l, a)) => {
            segments::set_segment(s, i, l, a);
        }
        Some(Act::Insert(i)) => {
            segments::insert_point(s, i);
        }
        Some(Act::Remove(i)) => {
            segments::remove_point(s, i);
        }
        None => {}
    }
}

/// The colour of an item (none: `inherited`, the colour of its layer, or the normal colour).
pub fn color_field(ui: &mut egui::Ui, color: &mut Option<[u8; 3]>, inherited: Option<[u8; 3]>) {
    ui.horizontal(|ui| {
        ui.label(tr("Colour"));
        color_button(ui, color, inherited);
    });
}

/// The button of [`color_field`] without its label.
pub fn color_button(ui: &mut egui::Ui, color: &mut Option<[u8; 3]>, inherited: Option<[u8; 3]>) {
    paint_button(ui, None, None, color, (inherited, tr("Default")), false);
}

/// [`color_button`] of an outline or a fill, which can be switched off (`on`) unless `locked` says why not; gives whether
/// it changed (`openecraft_ui::ui_kit::paint_button`).
pub fn paint_button(ui: &mut egui::Ui, on: Option<&mut bool>, locked: Option<&str>, color: &mut Option<[u8; 3]>, (inherited, name): (Option<[u8; 3]>, &str), varies: bool) -> bool {
    let drawn = inherited.map_or_else(|| crate::editor::Palette::new(ui.visuals().dark_mode).line, |[r, g, b]| egui::Color32::from_rgb(r, g, b));
    openecraft_ui::ui_kit::paint_button(ui, on, locked, color, (drawn, name), varies)
}

pub fn corner_title(c: structure::BoxCorner) -> &'static str {
    match c {
        structure::BoxCorner::TopLeft => tr("Top left"),
        structure::BoxCorner::TopRight => tr("Top right"),
        structure::BoxCorner::BottomLeft => tr("Bottom left"),
        structure::BoxCorner::BottomRight => tr("Bottom right"),
    }
}

pub fn box_line_title(l: structure::BoxLine) -> &'static str {
    match l {
        structure::BoxLine::DashDot => tr("Dash-dot"),
        structure::BoxLine::Dashed => tr("Dashed"),
        structure::BoxLine::Solid => tr("Solid"),
    }
}

/// The name of a line type: a built-in one translated, one of the table as it is named.
pub fn line_type_title(name: &str) -> String {
    match name {
        "solid" => tr("Solid"),
        "dashed" => tr("Dashed"),
        "dash_dot" => tr("Dash-dot"),
        "dotted" => tr("Dotted"),
        "dash_dot_dot" => tr("Dash-dot-dot"),
        _ => name,
    }
    .to_string()
}

/// The name of a projection of a line type.
pub fn projection_title(p: graphics::Projection) -> &'static str {
    match p {
        graphics::Projection::Segment => tr("Anew at every corner"),
        graphics::Projection::Continuous => tr("Continuous"),
    }
}

/// The name of an arrow head at the end of a shape; an end of a later version by its
/// stored name.
pub fn arrow_title(e: LineEnd) -> &'static str {
    match e {
        LineEnd::None => tr("No arrow"),
        LineEnd::Open => tr("Open arrow"),
        LineEnd::Closed => tr("Closed arrow"),
        LineEnd::Filled => tr("Filled arrow"),
        LineEnd::Other(name) => name,
    }
}

pub fn anchor_title(a: Anchor) -> &'static str {
    match a {
        Anchor::Left => tr("Left"),
        Anchor::Center => tr("Centred"),
        Anchor::Right => tr("Right"),
    }
}

pub fn valign_title(v: VAnchor) -> &'static str {
    match v {
        VAnchor::Top => tr("Top"),
        VAnchor::Middle => tr("Middle"),
        VAnchor::Bottom => tr("Bottom"),
    }
}

/// Properties of a free text: content with placeholders, height, rotation,
/// alignment, wrapping, style, frame, hyperlink, layer and path function text. Gives the
/// suggestion of the dictionaries chosen under the content, which `t` has taken.
pub fn text_properties(ui: &mut egui::Ui, prj: &crate::session::Prj, t: &mut TextItem) -> Option<translation::Suggestion> {
    let title = if t.rungs.is_some() { tr("Ladder rungs") } else if t.path_function { tr("Path function text") } else { tr("Text") };
    ui.label(RichText::new(title).strong());
    if let Some(rungs) = &mut t.rungs {
        rung_rows(ui, rungs);
    }
    let r = ui.add(egui::TextEdit::multiline(&mut t.text).desired_rows(3));
    let chosen = super::languages_ui::suggestion_popup(&r, prj, &t.text).map(|(text, chosen)| {
        t.text = text;
        chosen
    });
    egui::ComboBox::from_id_salt("tph")
        .selected_text(tr("Insert placeholder…"))
        .width(200.0)
        .show_ui(ui, |ui| {
            for (ph, meaning) in forms::PLACEHOLDERS.iter().filter(|(ph, _)| *ph != "{{ }}") {
                if ui.button(format!("{}  {}", tr(meaning), ph)).clicked() {
                    t.text.push_str(ph);
                }
            }
        })
        .response
        .on_hover_text(tr("Special text: project and page properties such as {page} or {prop:Name} are filled in when the page is drawn"));
    egui::Grid::new("txtprops").num_columns(2).show(ui, |ui| {
        ui.label(tr("Link"));
        ui.horizontal(|ui| {
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut t.link, 150.0));
            if openecraft_ui::links::opens(ui.ctx(), &t.link) {
                if ui.button(tr("Open link")).on_hover_text(tr("Ctrl + click on the text opens it as well")).clicked() {
                    openecraft_ui::links::open(ui.ctx(), &t.link);
                }
            } else if !t.link.trim().is_empty() {
                ui.colored_label(crate::style::warning(), tr("Only web and e-mail addresses (http, https, mailto) are links"));
            }
        });
        ui.end_row();
    });
    ui.checkbox(&mut t.path_function, tr("Path function text"))
        .on_hover_text(tr("Function text of the functions in this column that have none of their own (device list, terminal, plug and PLC diagrams)"));
    chosen
}

/// The numbers of a placed ladder and the distance between them.
fn rung_rows(ui: &mut egui::Ui, r: &mut frame::Rungs) {
    egui::Grid::new("rungs").num_columns(2).show(ui, |ui| {
        ui.label(tr("First rung"));
        ui.add(egui::DragValue::new(&mut r.first).range(0..=99_999).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Number of rungs"));
        ui.add(egui::DragValue::new(&mut r.count).range(1..=frame::Rungs::MOST).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Distance between rungs (mm)"));
        ui.add(egui::DragValue::new(&mut r.distance).range(1.0..=500.0).clamp_existing_to_range(false).speed(0.5));
        ui.end_row();
    });
    ui.checkbox(&mut r.page_prefix, tr("After the page (page 20: 2001)"));
    ui.weak(tr("{rung} in the text is the number of the rung."));
}

/// What the context menu of a device in the navigator asks for.
#[derive(Clone, Copy)]
pub enum DeviceAction {
    Select,
    Place,
    /// Its open functions, one click each.
    PlaceAll,
    StopPlacing,
    Rename,
    SelectPart,
    /// Of a device without a symbol: the device goes with its data.
    Delete,
}

/// Why working sections keep a device as it is: what none of its functions may be placed for, its name and its data.
#[derive(Default)]
pub struct MenuKeeps<'a> {
    pub place: Option<&'a str>,
    pub name: Option<&'a str>,
    pub data: Option<&'a str>,
}

/// Context menu of a device in the device navigator; `placed`: a symbol of it is on a page.
pub fn device_menu(ui: &mut egui::Ui, placing: bool, placed: bool, keeps: &MenuKeeps<'_>) -> Option<DeviceAction> {
    let item = |ui: &mut egui::Ui, text: &str, why: Option<&str>| ui.add_enabled(why.is_none(), egui::Button::new(text)).on_disabled_hover_text(why.unwrap_or_default());
    let mut a = None;
    if placed && ui.button(tr("Select on this page")).clicked() {
        a = Some(DeviceAction::Select);
    }
    let (place, hint) = if placed {
        (tr("Place functions of this device"), tr("Symbols placed next get this device tag (contacts are numbered on)"))
    } else {
        (tr("Place this device"), tr("Click into the page to place the main function of its part; without a part choose a symbol in the Insert center, which gets this device tag"))
    };
    if item(ui, place, keeps.place).on_hover_text(hint).clicked() {
        a = Some(DeviceAction::Place);
    }
    if item(ui, tr("Place all open functions in sequence"), keeps.place).on_hover_text(tr("Each click into the page places the next one; Esc ends it")).clicked() {
        a = Some(DeviceAction::PlaceAll);
    }
    if placing && ui.button(tr("Stop placing for this device")).clicked() {
        a = Some(DeviceAction::StopPlacing);
    }
    if item(ui, tr("Rename…"), keeps.name).clicked() {
        a = Some(DeviceAction::Rename);
    }
    if item(ui, tr("Select part…"), keeps.data).clicked() {
        a = Some(DeviceAction::SelectPart);
    }
    if !placed && item(ui, tr("Delete device"), keeps.data).on_hover_text(tr("Removes the device with its data, its parts and its place in the panel layout")).clicked() {
        a = Some(DeviceAction::Delete);
    }
    if a.is_some() {
        ui.close();
    }
    a
}

/// The dialog for new devices without a symbol.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewDevice {
    pub spec: NewDevices,
    /// The structure of a tag offered.
    structure: String,
    /// The tag last offered: one typed is kept when a part is chosen.
    offered: String,
    /// The part selection is open for this dialog.
    pub picking: bool,
}

/// What the dialog asks the window to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NewDeviceAsk {
    Nothing,
    SelectPart,
    Create,
    Cancel,
}

impl NewDevice {
    pub fn new(prj: &Project, db: &PartsDb, structure: String) -> Self {
        let offered = unplaced::next_tag(prj, Some(db), &structure, "");
        NewDevice { spec: NewDevices { first: offered.clone(), count: 1, ..Default::default() }, structure, offered, picking: false }
    }

    /// The part `number` was chosen: a tag not typed takes the letters of the part.
    pub fn take_part(&mut self, prj: &Project, db: &PartsDb, number: &str) {
        self.picking = false;
        self.spec.part = number.to_string();
        if self.spec.first == self.offered {
            self.offered = unplaced::next_tag(prj, Some(db), &self.structure, number);
            self.spec.first.clone_from(&self.offered);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, prj: &Project) -> NewDeviceAsk {
        let mut ask = NewDeviceAsk::Nothing;
        let mut enter = false;
        egui::Grid::new("new_device").num_columns(2).show(ui, |ui| {
            ui.label(tr("Device tag"));
            let tag = ui.text_edit_singleline(&mut self.spec.first);
            enter |= tag.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
            ui.label(tr("Number of devices"));
            ui.add(egui::DragValue::new(&mut self.spec.count).range(1..=unplaced::MAX_NEW).clamp_existing_to_range(false)).on_hover_text(tr("The number at the end of the tag is counted on"));
            ui.end_row();
            ui.label(tr("Part"));
            ui.horizontal(|ui| {
                if !self.spec.part.is_empty() {
                    ui.monospace(&self.spec.part);
                    if icons::button(ui, Icon::Close, tr("Without a part")).clicked() {
                        self.spec.part.clear();
                    }
                }
                if ui.add_enabled(!self.picking, egui::Button::new(tr("Select part…"))).clicked() {
                    ask = NewDeviceAsk::SelectPart;
                }
            });
            ui.end_row();
            ui.label(tr("Description"));
            ui.text_edit_singleline(&mut self.spec.description);
            ui.end_row();
        });
        let tags = unplaced::new_tags(prj, &self.spec.first, self.spec.count);
        match &tags {
            Ok(t) if t.len() > 1 => _ = ui.weak(format!("{} … {}", t[0], t[t.len() - 1])),
            Ok(_) => {}
            Err(e) => _ = ui.colored_label(crate::style::error(), e),
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(tags.is_ok(), egui::Button::new(tr("Create"))).clicked() || (enter && tags.is_ok()) {
                ask = NewDeviceAsk::Create;
            }
            if ui.button(tr("Cancel")).clicked() {
                ask = NewDeviceAsk::Cancel;
            }
        });
        ask
    }
}

/// Creates the devices of the dialog as the step `create_devices` of the command line, with the
/// parts of the editor's database. Gives their tags.
pub fn create_devices(session: &mut Session, db: &PartsDb, new: &NewDevices) -> Result<Vec<String>, String> {
    edit_step(session, "create_devices", |prj| {
        let required = !openecraft_core::settings::get_bool(prj, openecraft_core::settings::SKIP_REQUIRED_ACCESSORIES);
        unplaced::create_devices(prj, db, new, required)
    })
}

pub fn shape_title(s: &Shape) -> &'static str {
    match s.kind {
        ShapeKind::Line => tr("Graphic line"),
        ShapeKind::Rect => tr("Graphic rectangle"),
        ShapeKind::Circle => tr("Circle"),
        ShapeKind::Ellipse => tr("Ellipse"),
        ShapeKind::Arc if s.pie => tr("Sector"),
        ShapeKind::Arc => tr("Arc"),
        ShapeKind::Polyline | ShapeKind::Polygon if s.spline => tr("Spline"),
        ShapeKind::Polyline => tr("Polyline"),
        ShapeKind::Polygon => tr("Polygon"),
        ShapeKind::Other(_) => tr("Shape"),
    }
}

pub fn dim_title(kind: DimKind) -> &'static str {
    match kind {
        DimKind::Aligned => tr("Aligned"),
        DimKind::Horizontal => tr("Horizontal"),
        DimKind::Vertical => tr("Vertical"),
        DimKind::Radius => tr("Radius"),
        DimKind::Diameter => tr("Diameter"),
        DimKind::Angle => tr("Angle"),
    }
}

pub fn side_title(side: Option<LabelSide>) -> &'static str {
    match side {
        None => tr("Automatic"),
        Some(LabelSide::Left) => tr("Left"),
        Some(LabelSide::Right) => tr("Right"),
        Some(LabelSide::Above) => tr("Above"),
        Some(LabelSide::Below) => tr("Below"),
    }
}

/// Side of each connection point designation of a symbol (as seen on the page) and
/// the reset to automatic placement.
/// Place of the contact image of a coil or another main function.
pub fn contact_image_placement(ui: &mut egui::Ui, s: &mut SymbolInst) {
    use super::xref_ui::contact_image_place_title;
    ui.horizontal(|ui| {
        ui.label(tr("Contact image"));
        let title = s.contact_image_place.map_or(tr("As set for the project"), contact_image_place_title);
        egui::ComboBox::from_id_salt("contact_image_place").selected_text(title).show_ui(ui, |ui| {
            let mut place = s.contact_image_place;
            ui.selectable_value(&mut place, None, tr("As set for the project"));
            for p in ContactImagePlace::ALL {
                ui.selectable_value(&mut place, Some(p), contact_image_place_title(p));
            }
            if place != s.contact_image_place {
                s.contact_image_place = place;
                s.contact_image_offset = None;
            }
        });
    });
    ui.horizontal(|ui| {
        if s.contact_image_offset.is_some() {
            ui.weak(tr("Contact image placed by hand"));
            if ui.small_button(tr("Reset")).on_hover_text(tr("Back to its automatic place")).clicked() {
                s.contact_image_offset = None;
            }
        } else {
            ui.weak(tr("Drag the contact image of the selected symbol to place it."));
        }
    });
}

/// The places of the designations `stacks` ([`render::pin_label_stacks`]), each stored on
/// the first pin of its point.
pub fn pin_label_placement(ui: &mut egui::Ui, s: &mut SymbolInst, stacks: &[(usize, String)]) {
    ui.label(tr("Connection point designations"));
    ui.weak(tr("Drag a connection point designation of the selected symbol to place it."));
    egui::Grid::new("pinlabels").num_columns(3).show(ui, |ui| {
        for &(i, ref text) in stacks {
            let label = s.pin_placement(i);
            let shown = label.side.map(|x| x.on_page(s.rot, s.mirror));
            let mut side = shown;
            ui.label(text);
            egui::ComboBox::from_id_salt(("pinside", i)).selected_text(side_title(side)).show_ui(ui, |ui| {
                ui.selectable_value(&mut side, None, side_title(None));
                for x in LabelSide::ALL {
                    ui.selectable_value(&mut side, Some(x), side_title(Some(x)));
                }
            });
            if side != shown {
                s.set_pin_placement(i, PinPlacement { side: side.map(|x| x.in_symbol(s.rot, s.mirror)), offset: Default::default() });
            }
            if ui.add_enabled(!label.is_auto(), egui::Button::new(tr("Reset")).small()).on_hover_text(tr("Automatic placement")).clicked() {
                s.set_pin_placement(i, PinPlacement::default());
            }
            ui.end_row();
        }
    });
}

/// What the Layers pane asks of the window.
#[derive(Default)]
pub struct LayersOut {
    /// A settings scheme to take layers from.
    pub import: bool,
    /// The layers as a settings scheme to save.
    pub export: Option<String>,
    pub errors: Vec<String>,
}

/// The Layers pane: the layers of the project, the one of `editor` new items go onto, the line types.
#[allow(clippy::too_many_lines)]
pub fn layers_pane(session: &mut Session, plugins: &Plugins, editor: &mut Editor, ui: &mut egui::Ui) -> LayersOut {
    let mut out = LayersOut::default();
    let mut clicks = Vec::new();
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("Layer")).clicked() {
                clicks.push(Step::AddLayer);
            }
            if icons::text_button(ui, Icon::FolderOpen, tr("Import…")).on_hover_text(tr("Takes over the layers of a settings scheme, e.g. exported from another project")).clicked() {
                out.import = true;
            }
            if ui.add_enabled_ui(!graphics::layer_rows(&session.prj).is_empty(), |ui| icons::text_button(ui, Icon::Save, tr("Export…"))).inner.on_hover_text(tr("Saves the layers with their settings as a settings scheme for other projects")).clicked() {
                let mut shown = (*session.prj).clone();
                shown.layers = graphics::layer_rows(&shown);
                out.export = Some(openecraft_core::settings_scheme::export_layers(&shown));
            }
        });
    });
    ui.add(egui::Label::new(RichText::new(tr("Layers of graphics, texts, dimensions and images")).weak()).wrap());
    // Layers only used by items are shown with a definition so they can be switched; it is kept when one is edited.
    let mut rows = graphics::layer_rows(&session.prj);
    let shown = rows.clone();
    let counts: Vec<usize> = rows.iter().map(|l| graphics::layer_count(&session.prj, &l.name)).collect();
    let default_count = graphics::layer_count(&session.prj, "");
    let names: Vec<String> = rows.iter().map(|l| l.name.clone()).collect();
    let error = crate::style::error();
    let mut rename: Option<(String, String)> = None;
    let mut refused: Option<&'static str> = None;
    let mut remove: Option<String> = None;
    let mut moved: Option<(usize, bool)> = None;
    let table = session.prj.line_types.clone();
    let type_names = graphics::line_type_names(&table);
    let mut type_edit = (None, Vec::new());
    let mut defaults = None;
    egui::ScrollArea::vertical().id_salt("layers_list").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut editor.active_layer, String::new(), "").on_hover_text(tr("New items go onto this layer"));
                ui.label(RichText::new(tr("(default)")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(default_count.to_string()).on_hover_text(tr("Items on the layer"));
                });
            });
        });
        for (i, l) in rows.iter_mut().enumerate() {
            let menu = row_menu::begin(ui, ("layer", &l.name));
            // Hidden or locked layers cannot take new items.
            let usable = l.visible && !l.locked;
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(usable, |ui| ui.radio_value(&mut editor.active_layer, l.name.clone(), ""))
                        .inner
                        .on_hover_text(tr("New items go onto this layer"))
                        .on_disabled_hover_text(tr("A hidden or locked layer cannot take new items"));
                    if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                        moved = Some((i, true));
                    }
                    if ui.add_enabled_ui(i + 1 < names.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                        moved = Some((i, false));
                    }
                    // The name is edited in a scratch copy and renamed once on Enter or
                    // when the field is left.
                    let buffer = ui.make_persistent_id(("layer_name", &l.name));
                    let mut name = ui.data(|d| d.get_temp::<String>(buffer)).unwrap_or_else(|| l.name.clone());
                    let problem = graphics::layer_rename_problem(&names, &l.name, &name);
                    let mut edit = openecraft_ui::ui_kit::text_field(ui, &mut name, 110.0);
                    if problem.is_some() {
                        edit = edit.text_color(error);
                    }
                    let r = ui.add(edit);
                    let r = match problem {
                        Some(p) => r.on_hover_text(tr(p)),
                        None => r,
                    };
                    if r.lost_focus() {
                        ui.data_mut(|d| d.remove::<String>(buffer));
                        match problem {
                            None if name != l.name => rename = Some((l.name.clone(), name)),
                            None => {}
                            Some(p) => refused = Some(p),
                        }
                    } else if r.has_focus() {
                        ui.data_mut(|d| d.insert_temp(buffer, name));
                    }
                    let _ = ui.checkbox(&mut l.visible, tr("Visible")).offered_switch(tr("Visible"), &mut l.visible);
                    let _ = ui.checkbox(&mut l.locked, tr("Locked")).offered_switch(tr("Locked"), &mut l.locked);
                    let _ = ui.checkbox(&mut l.print, tr("Print")).offered_switch(tr("Print"), &mut l.print);
                    let mut c = l.color.is_some();
                    if ui.checkbox(&mut c, "").on_hover_text(tr("Colour of the items without their own")).changed() {
                        l.color = c.then_some([0, 120, 200]);
                    }
                    if let Some(col) = &mut l.color {
                        ui.color_edit_button_srgb(col);
                    }
                    ui.weak(counts[i].to_string()).on_hover_text(tr("Items on the layer"));
                    if icons::button(ui, Icon::Delete, tr("Delete the layer; its items move to the default layer")).clicked() {
                        remove = Some(l.name.clone());
                    }
                });
                openecraft_ui::ui_kit::hairline(ui);
                ui.horizontal_wrapped(|ui| {
                    let key = l.line_type_key().to_string();
                    let mut chosen = key.clone();
                    egui::ComboBox::from_id_salt(("layer_line_type", i)).selected_text(line_type_title(&key)).width(80.0).show_ui(ui, |ui| {
                        for name in &type_names {
                            ui.selectable_value(&mut chosen, name.clone(), line_type_title(name));
                        }
                    }).response.on_hover_text(tr("Line type of the shapes and dimensions that are not dashed themselves"));
                    if chosen != key {
                        l.set_line_type(&chosen, &table);
                    }
                    ui.add(egui::DragValue::new(&mut l.weight).range(0.0..=2.0).clamp_existing_to_range(false).speed(0.05).suffix(" mm")).on_hover_text(tr("Line weight of the shapes without their own; 0 = the normal one"));
                    ui.add(egui::DragValue::new(&mut l.text_size).range(0.0..=50.0).clamp_existing_to_range(false).speed(0.1).suffix(" mm")).on_hover_text(tr("Height of the texts of the layer; 0 = the height of the text"));
                    ui.toggle_value(&mut l.text_bold, tr("Bold"));
                    ui.toggle_value(&mut l.text_italic, tr("Italic"));
                    ui.add(egui::DragValue::new(&mut l.transparency).range(0..=graphics::MAX_TRANSPARENCY).clamp_existing_to_range(false).suffix(" %")).on_hover_text(tr("Transparency: how much of the paper shows through"));
                    ui.add(egui::TextEdit::singleline(&mut l.plot_style).desired_width(70.0).hint_text(tr("Plot style"))).on_hover_text(tr("Name of the plot style of the layer"));
                });
            });
            menu.end(ui);
        }
        openecraft_ui::ui_kit::card(ui, |ui| {
            defaults = default_layers(ui, &session.prj.default_layers, &names);
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            type_edit = line_type_table(ui, &table);
        });
    });
    // The edits of the frame first, then the clicks.
    let mut steps = Vec::new();
    if !same(&rows, &shown) {
        steps.push(Step::OpenLayers(rows));
    }
    steps.extend(type_edit.0);
    steps.extend(defaults);
    steps.extend(clicks);
    if let Some(e) = steps.into_iter().find_map(|step| drawing_step(session, plugins, step).err()) {
        out.errors.push(e);
    }
    out.errors.extend(refused.map(|p| tr(p).to_string()));
    for (name, args) in layer_commands(&names, rename, remove, moved) {
        if let Err(e) = run_named(session, plugins, name, args.clone()) {
            out.errors.push(e);
            break;
        }
        let active = args["layer"] == editor.active_layer.as_str();
        match name {
            "rename_layer" if active => editor.active_layer = args["name"].as_str().unwrap_or_default().into(),
            "remove_layer" if active => editor.active_layer.clear(),
            _ => {}
        }
    }
    out.errors.extend(type_edit.1.into_iter().find_map(|(name, args)| run_named(session, plugins, name, args).err()));
    // Selected items on hidden or locked layers are deselected.
    let page = &session.prj.pages[session.page];
    let prj = &session.prj;
    editor.selection.retain(|id| graphics::item_layer(page, *id).is_none_or(|l| graphics::shown(prj, l, false) && !graphics::locked(prj, l)));
    out
}

/// The layers new items go onto, as drawn: the edit when one was made.
fn default_layers(ui: &mut egui::Ui, current: &DefaultLayers, names: &[String]) -> Option<Step> {
    ui.label(RichText::new(tr("New items go onto these layers")).strong());
    let mut defaults = current.clone();
    egui::Grid::new("default_layers").num_columns(2).show(ui, |ui| {
        let d = &mut defaults;
        for (label, layer) in [(tr("Shapes"), &mut d.shape), (tr("Texts"), &mut d.text), (tr("Dimensions"), &mut d.dimension), (tr("Images"), &mut d.image)] {
            ui.label(label);
            layer_combo(ui, &format!("default_layer_{label}"), layer, names);
            ui.end_row();
        }
    });
    (!same(&defaults, current)).then_some(Step::OpenDefaultLayers(defaults))
}

/// The commands the Layers pane runs after a frame (`names` the layers as drawn), in order:
/// the rename first, then the move and the delete with the names after it, as the click on
/// a row's button also ends the editing of a name in the same frame.
fn layer_commands(names: &[String], rename: Option<(String, String)>, remove: Option<String>, moved: Option<(usize, bool)>) -> Vec<(&'static str, serde_json::Value)> {
    let (mut names, mut remove, mut out) = (names.to_vec(), remove, Vec::new());
    if let Some((old, new)) = rename {
        names.iter_mut().filter(|n| **n == old).for_each(|n| n.clone_from(&new));
        remove = remove.map(|r| if r == old { new.clone() } else { r });
        out.push(("rename_layer", serde_json::json!({ "layer": old, "name": new })));
    }
    if let Some((layer, before)) = moved.and_then(|(i, up)| list_step(&names, i, up)) {
        out.push(("move_layer", move_args(serde_json::json!({ "layer": layer }), before)));
    }
    if let Some(name) = remove {
        out.push(("remove_layer", serde_json::json!({ "layer": name })));
    }
    out
}

/// The pattern of the line type in row `i`, edited as text and taken while it reads as numbers.
fn pattern_field(ui: &mut egui::Ui, i: usize, pattern: &mut Vec<f32>) {
    let buffer = ui.make_persistent_id(("line_type_pattern", i));
    let mut text = ui.data(|d| d.get_temp::<String>(buffer)).unwrap_or_else(|| graphics::pattern_text(pattern));
    let parsed = graphics::parse_pattern(&text);
    let w = ui.available_width().max(40.0);
    let mut edit = openecraft_ui::ui_kit::text_field(ui, &mut text, w);
    if parsed.is_none() {
        edit = edit.text_color(ui.visuals().error_fg_color);
    }
    let r = ui.add(edit).on_hover_text(tr("One pattern in mm: above 0 a stroke, below 0 a gap, 0 a dot"));
    if r.changed() {
        if let Some(p) = graphics::parse_pattern(&text) {
            *pattern = p;
        }
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(buffer, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(buffer));
    }
}

/// The line-type table of the project: the edit of its rows as a step, and the commands of
/// its names and buttons (a new line type, one renamed, one removed).
fn line_type_table(ui: &mut egui::Ui, table: &[graphics::LineTypeDef]) -> (Option<Step>, Vec<(&'static str, serde_json::Value)>) {
    let mut out = Vec::new();
    let mut rows = table.to_vec();
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Line types")).strong());
        if icons::text_button(ui, Icon::Plus, tr("Line type")).on_hover_text(tr("Adds a line type to the line-type table of the project")).clicked() {
            let names = graphics::line_type_names(table);
            let name = (1..).map(|n| tr_fmt!("Line type {}", n)).find(|n| !names.contains(n)).unwrap_or_default();
            out.push(("set_line_type", serde_json::json!({ "name": name, "pattern": "3 -1.5" })));
        }
    });
    if rows.is_empty() {
        ui.weak(tr("Solid, dashed, dash-dot, dotted and dash-dot-dot are built in"));
        return (None, out);
    }
    let lt_cols = [
        Column::new("name", tr("Name")),
        Column::new("pattern", tr("Pattern")),
        Column::new("length", tr("Pattern length")),
        Column::new("color", tr("Colour index")),
        Column::new("projection", tr("Projection")),
        Column::new("actions", "").fixed(32.0),
    ];
    let mut lt_table = Table::new(ui, "line_types", &lt_cols).max_height(260.0);
    let patterns: Vec<String> = rows.iter().map(|t| graphics::pattern_text(&t.pattern)).collect();
    let lengths: Vec<String> = rows.iter().map(|t| format!("{:.1} mm", if t.length == 0.0 { t.own_length() } else { t.length })).collect();
    let colors: Vec<String> = rows.iter().map(|t| t.color_index.to_string()).collect();
    if lt_table.fit_all_requested() {
        lt_table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => rows.iter().take(500).map(|t| t.name.as_str()).collect(),
                1 => patterns.iter().take(500).map(String::as_str).collect(),
                2 => lengths.iter().take(500).map(String::as_str).collect(),
                3 => colors.iter().take(500).map(String::as_str).collect(),
                4 => rows.iter().take(500).map(|t| projection_title(t.projection)).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = lt_table.auto_size_column() {
        match col {
            0 => lt_table.fit_content(ui, col, rows.iter().map(|t| t.name.as_str())),
            1 => lt_table.fit_content(ui, col, patterns.iter().map(String::as_str)),
            2 => lt_table.fit_content(ui, col, lengths.iter().map(String::as_str)),
            3 => lt_table.fit_content(ui, col, colors.iter().map(String::as_str)),
            4 => lt_table.fit_content(ui, col, rows.iter().map(|t| projection_title(t.projection))),
            _ => {}
        }
    }
    let mut lt_order: Vec<usize> = (0..rows.len()).collect();
    if let Some(sort) = lt_table.sort() {
        lt_order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => rows[i].name.as_str(),
                1 => patterns[i].as_str(),
                2 => lengths[i].as_str(),
                3 => colors[i].as_str(),
                4 => projection_title(rows[i].projection),
                _ => "",
            };
            sort.compare(cell(a), cell(b))
        });
    }
    lt_table.hold_order(ui, &mut lt_order);
    lt_table.show(ui, lt_order.len(), |_, _| {}, |row_ui, mut row| {
        let i = lt_order[row.index()];
        let t = &mut rows[i];
        let menu = row_menu::begin(row_ui, ("line type", &t.name));
        let mut renamed = None;
        row.col(|ui| {
            // The name is edited in a scratch copy and renamed once on Enter or when the field is left.
            let buffer = ui.make_persistent_id(("line_type_name", &t.name));
            let typed = ui.data(|d| d.get_temp::<String>(buffer));
            let pending = typed.is_some();
            let mut name = typed.unwrap_or_else(|| t.name.clone());
            let problem = graphics::line_type_rename_problem(table, &t.name, &name);
            let w = ui.available_width().max(40.0);
            let mut edit = openecraft_ui::ui_kit::text_field(ui, &mut name, w);
            if problem.is_some() {
                edit = edit.text_color(ui.visuals().error_fg_color);
            }
            let r = ui.add(edit);
            let r = match problem {
                Some(p) => r.on_hover_text(p),
                None => r,
            };
            // Left, or scrolled out of the table while it was typed.
            if r.lost_focus() || (pending && !r.has_focus()) {
                ui.data_mut(|d| d.remove::<String>(buffer));
                renamed = (name.trim() != t.name).then_some(name);
            } else if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(buffer, name));
            }
        });
        row.col(|ui| {
            pattern_field(ui, i, &mut t.pattern);
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut t.length).range(0.0..=graphics::MAX_PATTERN).clamp_existing_to_range(false).speed(0.1).suffix(" mm"));
                    if t.length == 0.0 {
                        ui.weak(tr_fmt!("{} mm", t.own_length()));
                    }
                });
            });
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut t.color_index).range(0..=255).clamp_existing_to_range(false)).on_hover_text(tr("AutoCAD colour index of the lines without a colour of their own; 0 = none"));
                    if t.color_index > 0 {
                        let [r, g, b] = graphics::aci_rgb(t.color_index);
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
                    }
                });
            });
        });
        row.col(|ui| {
            let w = ui.available_width().max(40.0);
            egui::ComboBox::from_id_salt(("line_type_projection", i)).width(w).selected_text(projection_title(t.projection)).show_ui(ui, |ui| {
                for p in graphics::Projection::ALL {
                    ui.selectable_value(&mut t.projection, p, projection_title(p));
                }
            });
        });
        row.col(|ui| {
            if icons::button(ui, Icon::Delete, tr("Delete the line type; its shapes and layers keep the look older versions draw")).clicked() {
                // The click also ends the editing of the name, which goes with the line type.
                out.push(("remove_line_type", serde_json::json!({ "name": t.name })));
            } else if let Some(name) = renamed {
                out.push(("rename_line_type", serde_json::json!({ "line_type": t.name, "name": name })));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    let edited = !same(&rows.as_slice(), &table);
    (edited.then_some(Step::OpenLineTypes(rows)), out)
}

/// Runs the steps a frame of a drawing property collected, in order; the first one that fails is told in `messages` and
/// ends the run (what it asked stays as drawn). Gives what the steps made.
pub fn drawing_steps(session: &mut Session, plugins: &Plugins, steps: Vec<Step>, messages: &mut Vec<Message>) -> Vec<Done> {
    let mut made = Vec::new();
    for step in steps {
        match drawing_step(session, plugins, step) {
            Ok(Done::Assigned(text, true)) => messages.push(Message { text, level: Level::Warning, ..Default::default() }),
            Ok(Done::Assigned(text, false)) => messages.push(Message { text, ..Default::default() }),
            Ok(done) => made.push(done),
            Err(text) => {
                messages.push(Message { text, level: Level::Error, ..Default::default() });
                break;
            }
        }
    }
    made
}

/// The connections [`conndef::existing`] offers a wire, for an analysis.
type ExistingList = (u64, u64, std::sync::Arc<Vec<conndef::Existing>>);

/// A menu of the connections whose data the connection of the wire `wire` can take, those between its own connection points
/// first; gives the one chosen, by its id for [`conndef::place`].
pub fn existing_connection(ui: &mut egui::Ui, session: &Session, wire: u64) -> Option<u64> {
    let mut chosen = None;
    ui.menu_button(tr("Data of an existing connection"), |ui| {
        let (key, typed) = (egui::Id::unique("existing_connections"), egui::Id::unique("existing_connections_filter"));
        let kept = ui.data(|d| d.get_temp::<ExistingList>(key)).filter(|o| o.0 == session.analysis.id && o.1 == wire);
        let all = kept.map_or_else(|| std::sync::Arc::new(conndef::existing(&session.prj, &session.analysis.connections, wire)), |o| o.2);
        let mut filter = ui.data(|d| d.get_temp::<String>(typed)).unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut filter).hint_text(tr("Filter connections…")).desired_width(300.0));
        let words = filter.to_lowercase();
        let title = |e: &conndef::Existing| {
            let data = [&e.number, &e.color, &e.cross_section].into_iter().filter(|v| !v.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" · ");
            format!("{} – {}  {data}", e.ends[0], e.ends[1])
        };
        let shown: Vec<(&conndef::Existing, String)> = all.iter().map(|e| (e, title(e))).filter(|(_, t)| t.to_lowercase().contains(&words)).collect();
        if shown.is_empty() {
            ui.weak(tr("(no entries)"));
        }
        let row = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().max_height(320.0).show_rows(ui, row, shown.len(), |ui, range| {
            for (e, title) in &shown[range] {
                let text = RichText::new(title.trim_end()).monospace();
                let text = match e.fit {
                    conndef::Fit::Both => text.strong(),
                    _ if e.planned => text.italics(),
                    _ => text,
                };
                let r = ui.button(text);
                let r = match e.fit {
                    conndef::Fit::Both => r.on_hover_text(tr("Between the same two connection points")),
                    conndef::Fit::One => r.on_hover_text(tr("One connection point in common")),
                    _ => r,
                };
                let r = if e.planned { r.on_hover_text(tr("Unplaced: not drawn yet")) } else { r };
                if r.clicked() {
                    chosen = Some(e.id);
                    ui.close();
                }
            }
        });
        ui.data_mut(|d| {
            d.insert_temp(key, (session.analysis.id, wire, all.clone()));
            d.insert_temp(typed, filter);
        });
    })
    .response
    .on_hover_text(tr("This connection takes what is set on another one. An unplaced connection is drawn then; a drawn one keeps its number and its length."));
    chosen
}

/// The wire type and the part the wire `wire` has, with where they come from, looked for once per analysis: a potential runs
/// over many pages.
fn wire_data(ui: &egui::Ui, session: &Session, wire: u64) -> potentials::WireData {
    let (id, now) = (egui::Id::unique("wire_data"), (session.analysis.id, wire));
    if let Some((_, known)) = ui.data(|d| d.get_temp::<((u64, u64), potentials::WireData)>(id)).filter(|k| k.0 == now) {
        return known;
    }
    let found = potentials::data_of_wire(&session.prj, &session.analysis.netlist, &session.analysis.open, wire);
    ui.data_mut(|d| d.insert_temp(id, (now, found.clone())));
    found
}

/// Whether the connection of the wire `wire` has definition points to merge ([`conndef::merged`]), looked for once per analysis.
fn points_to_merge(ui: &egui::Ui, session: &Session, wire: u64) -> bool {
    let (id, now) = (egui::Id::unique("points_to_merge"), (session.analysis.id, wire));
    if let Some((_, known)) = ui.data(|d| d.get_temp::<((u64, u64), bool)>(id)).filter(|k| k.0 == now) {
        return known;
    }
    let found = !conndef::merged(&session.prj, &session.analysis.open, Some(&[wire])).is_empty();
    ui.data_mut(|d| d.insert_temp(id, (now, found)));
    found
}

/// How the net of the wire `wire` is wired, for a net of three or more connection points: their order to change, one after
/// the other or all from the first. Gives the command that changes it, with its arguments.
pub fn wiring_order(ui: &mut egui::Ui, session: &Session, wire: u64) -> Option<(&'static str, serde_json::Value)> {
    use openecraft_core::netlist::order;
    let (prj, an) = (&session.prj, &session.analysis);
    let net = an.open.net_of_wire(wire)?;
    // Long nets of potentials are not ordered by hand.
    if net.fluid || !(3..=60).contains(&net.pins.len()) || order::joined(prj, net).len() < 3 {
        return None;
    }
    const SET: &str = "set_wiring_order";
    let mut out = None;
    egui::CollapsingHeader::new(tr("Wiring order")).id_salt("wiring_order").show(ui, |ui| {
        let index = openecraft_core::model::connection::Index::new(prj, net.wires.iter().map(|w| w.0));
        let own = order::point_of(prj, &index, net).is_some();
        if order::drawn(prj, &an.open, net) {
            ui.weak(tr("The targets of the net are drawn: its connection symbols say how it is wired"));
            if own && ui.button(tr("As drawn")).clicked() {
                out = Some((SET, serde_json::json!({ "wire": wire })));
            }
            return;
        }
        let (mut points, star) = order::current(prj, &an.connections, net);
        let mut now = star;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut now, false, tr("One after the other"));
            ui.selectable_value(&mut now, true, tr("All from the first"));
        });
        let mut moved = None;
        for (i, p) in points.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                    moved = Some((i, i - 1));
                }
                if ui.add_enabled_ui(i + 1 < points.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                    moved = Some((i, i + 1));
                }
                ui.label(RichText::new(pin_designation(prj, *p)).monospace());
            });
        }
        let reset = own && ui.button(tr("As drawn")).on_hover_text(tr("The net is wired as the drawing and its connection symbols say again")).clicked();
        let said = egui::Id::unique("shortest_wiring");
        let button = if prj.wire_settings.wiring_rules.is_empty() {
            ui.button(tr("Shortest in the panel layout")).on_hover_text(tr("One after the other, with the shortest wires between the devices as they are placed"))
        } else {
            ui.button(tr("By the rules")).on_hover_text(tr("As the first rule for this net in Connections › Wire crossings… says; without one the shortest wires between the devices as they are placed"))
        };
        if button.clicked() {
            let found = openecraft_core::panel::shorten::shorter(prj, &an.open, &an.connections, Some(&[wire]));
            let text = match (found.shorter.first(), found.left.first()) {
                (Some(s), _) => {
                    out = Some(("order_wiring", serde_json::json!({ "wires": [wire] })));
                    match (s.lengths, s.rule) {
                        (Some([before, after]), _) if after < before => tr_fmt!("{} mm less wire", (before - after).round()),
                        (_, Some(rule)) => tr_fmt!("Ordered by rule {}", rule + 1),
                        _ => String::new(),
                    }
                }
                (None, Some((_, why))) => tr_fmt!("Not ordered: {}", tr(why)),
                (None, None) => tr("There is no order with shorter wires").to_string(),
            };
            ui.data_mut(|d| d.insert_temp(said, (wire, text)));
        }
        if let Some((_, text)) = ui.data(|d| d.get_temp::<(u64, String)>(said)).filter(|t| t.0 == wire) {
            ui.weak(text);
        }
        if !own {
            ui.weak(tr("As drawn; a change is kept at a connection definition point on the net."));
        }
        if let Some((from, to)) = moved {
            points.swap(from, to);
        }
        if reset {
            out = Some((SET, serde_json::json!({ "wire": wire })));
        } else if moved.is_some() || now != star {
            let keys: Vec<String> = points.iter().map(|p| format!("{}:{}", prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
            out = Some((SET, serde_json::json!({ "wire": wire, "points": keys, "star": now })));
        }
    });
    out
}

impl PropertiesState<'_> {
    /// Runs the steps of a frame ([`drawing_steps`]), their messages for the window.
    pub fn drawing_steps(&mut self, steps: Vec<Step>) -> Vec<Done> {
        drawing_steps(self.session, self.plugins, steps, &mut self.asked.messages)
    }

    /// The object `after` (drawn from `before`) as an edit that stays open, when it differs.
    pub fn open_object(&mut self, page: usize, before: Object, after: Object) {
        if !same(&before, &after) {
            self.drawing_steps(vec![Step::OpenObject { page, before, after }]);
        }
    }

    /// The free text `after` (drawn from `before`): with a suggestion of the dictionaries chosen under it a step of its
    /// own, otherwise an edit that stays open.
    fn text_object(&mut self, page: usize, before: TextItem, after: TextItem, chosen: Option<openecraft_core::translation::Suggestion>) {
        let (before, after) = (Object::Text(Box::new(before)), Object::Text(Box::new(after)));
        match chosen {
            Some(chosen) => _ = self.drawing_steps(vec![Step::Suggestion { page, before, after, chosen }]),
            None => self.open_object(page, before, after),
        }
    }

    /// Properties of texts, graphics, dimensions, images, definitions and structure
    /// boxes. Returns false if `id` is none of them.
    pub fn graphic_properties(&mut self, ui: &mut egui::Ui, id: u64) -> bool {
        let pi = self.session.page;
        if self.session.prj.pages[pi].structure_boxes.iter().any(|b| b.id == id) {
            self.structure_box_properties(ui, pi, id);
            return true;
        }
        if self.session.prj.pages[pi].regions.iter().any(|r| r.id == id) {
            self.region_properties(ui, pi, id);
            return true;
        }
        let cables: Vec<(String, Vec<String>)> = self.session.prj.cables.iter().map(|c| (c.tag.clone(), c.core_list())).collect();
        let scale = graphics::page_scale(&self.session.prj.pages[pi]);
        let origin = self.editor.coords.origin(self.session.prj.pages[pi].id);
        let pg = &self.session.prj.pages[pi];
        if let Some(before) = pg.texts.iter().find(|t| t.id == id).cloned() {
            let mut t = before.clone();
            let chosen = text_properties(ui, &self.session.prj, &mut t);
            if same(&t, &before) {
                self.object_cards(ui, pi, vec![Object::Text(Box::new(before))], &[Attr::Text(String::new())], None);
            } else {
                self.text_object(pi, before, t, chosen);
            }
            return true;
        }
        if let Some(before) = pg.graphics_ready().and_then(|g| g.shapes().iter().find(|s| s.id == id).cloned()) {
            let mut drawn = before.clone();
            let s = &mut drawn;
            ui.label(RichText::new(shape_title(s)).strong());
            let rows: PlaceRows<'_> = Box::new(|ui: &mut egui::Ui| {
                spline_closed_row(ui, s);
                shape_size_rows(ui, s, scale);
            });
            self.object_cards(ui, pi, vec![Object::Shape(Box::new(before.clone()))], &[], Some(rows));
            let s = &mut drawn;
            if matches!(s.kind, ShapeKind::Polyline | ShapeKind::Polygon) {
                ui.weak(if s.spline { tr_fmt!("Runs through {} points", s.pts.len()) } else { tr_fmt!("{} corner points", s.pts.len()) });
            }
            if scale != 1.0 {
                ui.weak(tr_fmt!("Sizes at the scale of the page, {}", graphics::scale_text(scale)));
            }
            segment_table(ui, s, origin, scale);
            if !same(&drawn, &before) {
                self.open_object(pi, Object::Shape(Box::new(before)), Object::Shape(Box::new(drawn)));
            }
            return true;
        }
        if let Some(before) = pg.graphics_ready().and_then(|g| g.dimensions().iter().find(|d| d.id == id).cloned()) {
            ui.label(RichText::new(tr("Dimension")).strong());
            ui.weak(format!("{} {:.2} {}", tr("Measured"), graphics::dim_length(&before).abs(), if before.kind == DimKind::Angle { "°" } else { "mm" }));
            self.object_cards(ui, pi, vec![Object::Dimension(Box::new(before))], &[], None);
            return true;
        }
        if let Some(before) = pg.graphics_ready().and_then(|g| g.images().iter().find(|i| i.id == id).cloned()) {
            ui.label(RichText::new(tr("Image")).strong());
            ui.label(RichText::new(&before.file.name).monospace());
            ui.weak(tr_fmt!("{} × {} pixels, {}", before.px[0], before.px[1], openecraft_core::document::size_text(before.file.size())));
            self.object_cards(ui, pi, vec![Object::Image(Box::new(before))], &[], None);
            ui.weak(tr("The aspect ratio is kept."));
            return true;
        }
        if pg.conn_defs.iter().any(|c| c.id == id) {
            self.conn_def_properties(ui, id, &cables);
            return true;
        }
        if pg.cable_defs.iter().any(|c| c.id == id) {
            self.cable_def_properties(ui, id, &cables);
            return true;
        }
        if pg.junctions.iter().any(|j| j.id == id) {
            self.junction_properties(ui, id);
            return true;
        }
        false
    }

    /// Structure box: the identifiers it sets (empty aspects are inherited), its
    /// label and outline, its size and the devices in it.
    fn structure_box_properties(&mut self, ui: &mut egui::Ui, pi: usize, id: u64) {
        use structure::{Aspect, BoxCorner, BoxLine};
        let prj = &self.session.prj;
        let pg = &prj.pages[pi];
        let Some(b) = pg.structure_boxes.iter().find(|b| b.id == id) else { return };
        // What the box inherits: the structure around it without the box itself.
        let inherited = structure::around_box(pg, b);
        let symbols = prj.symbol_table();
        let devices: Vec<String> = pg
            .symbols
            .iter()
            .filter(|s| !s.tag.is_empty() && b.contains(s.pos) && matches!(symbols.get(&s.sym).map(|d| s.func(&d)), Some(openecraft_core::symbols::Func::Main { .. })))
            .filter(|s| structure::listed_under(pg, s.pos) == Some(structure::Giver::Box(id)))
            .map(|s| prj.structures.notation.show(&structure::relative_at(pg, s.pos, &s.tag)))
            .collect();
        let used = prj.structures.page_aspects();
        let aspects: Vec<Aspect> = Aspect::ALL.into_iter().filter(|a| used.contains(a) || !b.structure.get(*a).is_empty()).collect();
        let effective = structure::box_scope(pg, b).structure();
        let before = b.clone();
        let mut drawn = before.clone();
        let b = &mut drawn;
        ui.label(RichText::new(tr("Structure box")).strong());
        ui.add(egui::Label::new(RichText::new(tr("Devices whose main function lies in the box take the identifiers set here; empty aspects are inherited from the page or an enclosing box.")).weak()).wrap());
        egui::Grid::new("sbprops").num_columns(2).show(ui, |ui| {
            for a in aspects {
                ui.label(format!("{} ({})", a.title(), a.prefix()));
                let around = inherited.get(a);
                let hint = if around.is_empty() { tr("inherited").to_string() } else { tr_fmt!("inherited: {}", a.format(around)) };
                let value = b.structure.get_mut(a);
                if ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(120.0).font(egui::TextStyle::Monospace)).changed() {
                    *value = structure::clean_aspect(value);
                }
                ui.end_row();
            }
            ui.label(tr("Description"));
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut b.description, 160.0));
            ui.end_row();
            ui.label(tr("Structure in the box"));
            ui.label(RichText::new(if effective.is_empty() { "–".to_string() } else { effective.clone() }).monospace());
            ui.end_row();
            ui.label(tr("Identifiers"));
            egui::ComboBox::from_id_salt("sbcorner").selected_text(corner_title(b.label)).show_ui(ui, |ui| {
                for c in [BoxCorner::TopLeft, BoxCorner::TopRight, BoxCorner::BottomLeft, BoxCorner::BottomRight] {
                    ui.selectable_value(&mut b.label, c, corner_title(c));
                }
            });
            ui.end_row();
            ui.label(tr("Text offset"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut b.label_offset.x).speed(0.5).prefix("x ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut b.label_offset.y).speed(0.5).prefix("y ").suffix(" mm"));
            });
            ui.end_row();
            ui.label(tr("Outline"));
            egui::ComboBox::from_id_salt("sbline").selected_text(box_line_title(b.line)).show_ui(ui, |ui| {
                for l in [BoxLine::DashDot, BoxLine::Dashed, BoxLine::Solid] {
                    ui.selectable_value(&mut b.line, l, box_line_title(l));
                }
            });
            ui.end_row();
            let (mut w, mut h) = (b.b.x - b.a.x, b.b.y - b.a.y);
            ui.label(tr("Width"));
            if ui.add(egui::DragValue::new(&mut w).range(4.0..=2000.0).clamp_existing_to_range(false).speed(1.0).suffix(" mm")).changed() {
                b.b.x = b.a.x + w;
            }
            ui.end_row();
            ui.label(tr("Height"));
            if ui.add(egui::DragValue::new(&mut h).range(4.0..=2000.0).clamp_existing_to_range(false).speed(1.0).suffix(" mm")).changed() {
                b.b.y = b.a.y + h;
            }
            ui.end_row();
        });
        color_field(ui, &mut b.color, None);
        ui.separator();
        if devices.is_empty() {
            ui.weak(tr("No device has its main function in the box."));
        } else {
            ui.label(tr_fmt!("Devices in the box: {}", devices.join(", ")));
        }
        self.open_object(pi, Object::StructureBox(Box::new(before)), Object::StructureBox(Box::new(drawn)));
    }

    /// Region: its name, type and the identifiers it gives (empty aspects are inherited) as an
    /// open edit like a structure box; the values of the properties that take region values,
    /// each through `update_region` when its field is left; its outline and the devices in it.
    fn region_properties(&mut self, ui: &mut egui::Ui, pi: usize, id: u64) {
        use structure::{Aspect, Giver};
        let prj = &self.session.prj;
        let pg = &prj.pages[pi];
        let Some(r) = pg.regions.iter().find(|r| r.id == id) else { return };
        let symbols = prj.symbol_table();
        let devices: Vec<String> = pg
            .symbols
            .iter()
            .filter(|s| !s.tag.is_empty() && r.contains(s.pos) && matches!(symbols.get(&s.sym).map(|d| s.func(&d)), Some(openecraft_core::symbols::Func::Main { .. })))
            .filter(|s| structure::listed_under(pg, s.pos) == Some(Giver::Region(id)))
            .map(|s| prj.structures.notation.show(&structure::relative_at(pg, s.pos, &s.tag)))
            .collect();
        let used = prj.structures.page_aspects();
        let aspects: Vec<Aspect> = Aspect::ALL.into_iter().filter(|a| used.contains(a) || !r.assigns.get(*a).is_empty()).collect();
        let effective = structure::region_scope(pg, r).structure();
        let defs: Vec<(String, String, bool)> = properties::all_defs(prj)
            .filter(|d| d.inherit_from_region && properties::inherits_from_regions(d) && d.indices == 0)
            .filter(|d| !d.deprecated || r.values.contains_key(&d.key))
            .map(|d| (d.key.clone(), d.title(), d.locked()))
            .collect();
        let before = r.clone();
        let mut drawn = before.clone();
        let mut values: Vec<Step> = Vec::new();
        let r = &mut drawn;
        ui.label(RichText::new(tr("Region")).strong());
        ui.add(egui::Label::new(RichText::new(tr("Devices whose main function lies in the region take the identifiers set here; empty aspects are inherited from the page or an enclosing region or box.")).weak()).wrap());
        egui::Grid::new("regprops").num_columns(2).show(ui, |ui| {
            ui.label(tr("Name"));
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut r.name, 160.0));
            ui.end_row();
            ui.label(tr("Type"));
            let mut kinds: Vec<&str> = REGION_KINDS.iter().map(|(k, _)| *k).collect();
            if !kinds.contains(&r.kind()) {
                kinds.push(r.kind());
            }
            let kinds: Vec<String> = kinds.into_iter().map(str::to_string).collect();
            let mut kind = r.kind().to_string();
            egui::ComboBox::from_id_salt("regkind").selected_text(region_kind_title(&kind)).show_ui(ui, |ui| {
                for k in &kinds {
                    ui.selectable_value(&mut kind, k.clone(), region_kind_title(k));
                }
            });
            r.kind = if kind == openecraft_core::model::region::STRUCTURE_BOX { String::new() } else { kind };
            ui.end_row();
            for a in aspects {
                ui.label(format!("{} ({})", a.title(), a.prefix()));
                let value = r.assigns.get_mut(a);
                if ui.add(egui::TextEdit::singleline(value).hint_text(tr("inherited")).desired_width(120.0).font(egui::TextStyle::Monospace)).changed() {
                    *value = structure::clean_aspect(value);
                }
                ui.end_row();
            }
            ui.label(tr("Structure in the region"));
            ui.label(RichText::new(if effective.is_empty() { "–".to_string() } else { effective.clone() }).monospace());
            ui.end_row();
            for (key, title, locked) in &defs {
                ui.label(title);
                let stored = r.values.get(key).cloned().unwrap_or_default();
                // Typed into a copy kept only while the field has the focus, like the tag of a
                // device: a focus lost in a frame without the panel leaves no stale copy.
                let typed = region_value_id(id, key);
                let mut text = ui.data(|m| m.get_temp::<String>(typed)).unwrap_or_else(|| stored.clone());
                let resp = ui.add_enabled(!locked, egui::TextEdit::singleline(&mut text).hint_text(tr("none")).desired_width(120.0));
                if resp.lost_focus() && text.trim() != stored {
                    values.push(Step::RegionValue { page: pi, id, key: key.clone(), value: text.trim().to_string() });
                }
                if resp.has_focus() {
                    ui.data_mut(|m| m.insert_temp(typed, text));
                } else {
                    ui.data_mut(|m| m.remove::<String>(typed));
                }
                ui.end_row();
            }
            ui.label(tr("Corners"));
            ui.label(r.polygon.len().to_string());
            ui.end_row();
        });
        if defs.is_empty() {
            ui.weak(tr("Properties defined with inherit_from_region (command define_property) take their values here."));
        }
        ui.separator();
        if devices.is_empty() {
            ui.weak(tr("No device takes its identifiers from the region."));
        } else {
            ui.label(tr_fmt!("Devices in the region: {}", devices.join(", ")));
        }
        self.open_object(pi, Object::Region(Box::new(before)), Object::Region(Box::new(drawn)));
        if !values.is_empty() {
            self.drawing_steps(values);
        }
    }

    /// The routing the connection symbol tool places next where the wires do not
    /// decide it, with a preview of each to pick from.
    pub fn junction_tool_properties(&mut self, ui: &mut egui::Ui) {
        let mut j = self.editor.symbol_proto.clone();
        ui.label(RichText::new(junctions::kind_name(j.kind)).strong());
        if j.is_break() {
            ui.weak(junctions::describe(&j));
            return;
        }
        let mut tool = Object::Junction(Box::new(j.clone()));
        let (chosen, _) = self.attr_cards(ui, self.session.page, std::slice::from_ref(&tool), &[], None);
        attrs::visit(&mut tool, &attrs::On::default(), &mut super::attrs::take_from(&chosen));
        if let Object::Junction(new) = tool {
            if new.dot != j.dot {
                self.editor.dots = Some(new.dot);
            }
            j = *new;
        }
        let keys = &self.editor.shortcuts;
        ui.weak(tr_fmt!(
            "The next symbol is placed with this routing; placed symbols keep theirs · {} next routing · {} turns it",
            keys.text(crate::shortcuts::Action::NextRouting.id()),
            keys.cmd_text(crate::commands::Cmd::Rotate)
        ));
        self.editor.symbol_proto = j;
    }

    /// The type of the interruption points the Place tool places next.
    pub fn point_tool_properties(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Interruption point")).strong());
        if let Some(outgoing) = ui.horizontal_wrapped(|ui| point_types(ui, |outgoing| self.editor.place_outgoing == outgoing)).inner {
            self.editor.place_outgoing = outgoing;
        }
        let mode = interruption_mode(ui, &self.session.prj, self.plugins);
        self.drawing_steps(mode.into_iter().collect());
        let keys = &self.editor.shortcuts;
        ui.weak(tr_fmt!(
            "The next point is placed with this type; placed points keep theirs · {} other type · {} turns it",
            keys.text(crate::shortcuts::Action::NextRouting.id()),
            keys.cmd_text(crate::commands::Cmd::Rotate)
        ));
    }

    /// Direction, variant (with a preview of each) and representation of a T-junction,
    /// the orientation of a corner, and the wires of their connection.
    fn junction_properties(&mut self, ui: &mut egui::Ui, id: u64) {
        let pi = self.session.page;
        let pg = &self.session.prj.pages[pi];
        let Some(before) = pg.junctions.iter().find(|j| j.id == id).cloned() else { return };
        ui.label(RichText::new(junctions::kind_name(before.kind)).strong());
        let fits = junctions::fits(&self.session.prj, pg, &before);
        if before.is_break() {
            ui.weak(junctions::describe(&before));
            if !fits {
                ui.colored_label(crate::style::warning(), tr("It lies on a wire: the connection is not interrupted."));
            }
            return;
        }
        self.object_cards(ui, pi, vec![Object::Junction(Box::new(before.clone()))], &[], None);
        if !fits {
            ui.colored_label(
                crate::style::warning(),
                match before.kind {
                    JunctionKind::Tee => tr("Three wires must meet here: one in its direction and two across. Until then the connection is chained in schematic order."),
                    JunctionKind::Corner => tr("Two wires must meet here at a right angle. With Auto-connect on, connection points facing its arms are wired to it."),
                    JunctionKind::Crossing | JunctionKind::Bridge | JunctionKind::Break => tr("Wires must leave here in all four directions. Until then the connection is chained in schematic order."),
                },
            );
        }
        let an = &self.session.analysis;
        let conns = junctions::connections_of(&self.session.prj, &an.open, &an.connections, pi, &before);
        if !conns.is_empty() {
            ui.separator();
            ui.label(tr("Wires of the connection"));
            for i in conns {
                let c = &an.connections[i];
                ui.label(RichText::new(format!("{} – {}", pin_designation(&self.session.prj, c.a), pin_designation(&self.session.prj, c.b))).monospace());
            }
        }
    }

    fn conn_def_properties(&mut self, ui: &mut egui::Ui, id: u64, cables: &[(String, Vec<String>)]) {
        let pi = self.session.page;
        ui.label(RichText::new(tr("Connection definition point")).strong());
        let pg = &self.session.prj.pages[pi];
        let Some(before) = pg.conn_defs.iter().find(|c| c.id == id).cloned() else { return };
        let on_wire = conndef::wire_of(pg, &before).map(|w| w.id);
        if let Some(net) = on_wire.and_then(|w| self.session.analysis.open.net_of_wire(w)) {
            let mut v: Vec<String> = net.pins.iter().map(|p| pin_designation(&self.session.prj, *p)).collect();
            v.sort_by(|a, b| natural_cmp(a, b));
            v.dedup();
            ui.label(tr("Connection:"));
            ui.label(RichText::new(v.join(" – ")).monospace());
        } else if let Some(ends) = planned_ends(&self.session.prj, &before) {
            ui.label(tr("Connection:"));
            ui.label(RichText::new(ends).monospace());
        } else {
            ui.colored_label(crate::style::lock(), tr("Not on a wire"));
        }
        self.object_cards(ui, pi, vec![Object::ConnDef(Box::new(before.clone()))], &[], None);
        let mut cd = before.clone();
        egui::Grid::new("cdprops").num_columns(2).show(ui, |ui| {
            ui.label(tr("Wire number"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut cd.number).hint_text(tr("not numbered")).desired_width(90.0));
                super::properties_panel::next_number_button(ui, &self.session.prj, &self.session.analysis.open, &mut cd.number);
            });
            ui.end_row();
            ui.label("");
            let hint = tr("The point gives the wire number only: its other values are taken off it, the wires keep theirs");
            if ui.checkbox(&mut cd.number_only, tr("Only the wire number")).on_hover_text(hint).changed() {
                if cd.number_only {
                    cd.keep_number_only();
                } else {
                    conndef::adopt_core(&self.session.prj, &self.session.analysis.open, pi, &mut cd);
                }
            }
            ui.end_row();
            if cd.number_only {
                return;
            }
            ui.label(tr("Cable"));
            let shown = if cd.cable.is_empty() { "(none)".to_string() } else { cd.cable.clone() };
            egui::ComboBox::from_id_salt("cdcable").selected_text(shown).show_ui(ui, |ui| {
                if ui.selectable_label(cd.cable.is_empty(), "(none)").clicked() {
                    cd.set_cable("");
                    cd.core.clear();
                }
                for (tag, _) in cables {
                    if ui.selectable_label(cd.cable == *tag, tag).clicked() && cd.cable != *tag {
                        cd.set_cable(tag.clone());
                        cd.core.clear();
                    }
                }
            });
            ui.end_row();
            if let Some((_, cores)) = cables.iter().find(|(t, _)| *t == cd.cable) {
                ui.label(tr("Core"));
                egui::ComboBox::from_id_salt("cdcore").selected_text(cd.core.clone()).show_ui(ui, |ui| {
                    for c in cores {
                        ui.selectable_value(&mut cd.core, c.clone(), c);
                    }
                });
                ui.end_row();
            }
            ui.label(tr("Core pair"));
            let r = ui.add(egui::TextEdit::singleline(&mut cd.pair).hint_text(tr("any")).desired_width(90.0));
            r.on_hover_text(tr("Pair index of the cable cores the connection may be on: Reassign cores keeps to it, and the check reports a core of another pair"));
            cd.pair.retain(|c| !c.is_whitespace() && c != '-');
            ui.end_row();
            ui.label(tr("Part"));
            let data = on_wire.map(|w| wire_data(ui, self.session, w)).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut cd.part).hint_text(potentials::WireProps::hint(&data.part, &data.part_source))).on_hover_text(tr("Part number of the wire"));
            ui.end_row();
            ui.label(tr("Length"));
            ui.add(egui::DragValue::new(&mut cd.length).speed(0.1).range(0.0..=conndef::MAX_LENGTH).clamp_existing_to_range(false).max_decimals(3).suffix(" m")).on_hover_text(tr("Length of the connection in metres (0: not set)"));
            ui.end_row();
            ui.label(tr("Description"));
            ui.text_edit_singleline(&mut cd.description);
            ui.end_row();
            ui.label(tr("Grouping"));
            ui.text_edit_singleline(&mut cd.group).on_hover_text(tr("Grouping of the connection (empty = none): a group of the wire numbering can take all connections with one value"));
            ui.end_row();
        });
        let taken = on_wire.and_then(|w| Some((existing_connection(ui, self.session, w)?, w)));
        let order = on_wire.and_then(|w| wiring_order(ui, self.session, w));
        let several = on_wire.filter(|w| points_to_merge(ui, self.session, *w));
        let merge = several.filter(|_| ui.button(tr("Merge the points of the connection")).on_hover_text(tr("The point that counts first takes the values of the others, which are deleted; the connection keeps its values")).clicked());
        let reapply = ui.button(tr("Apply to the connection")).on_hover_text(tr("The wires of the connection take these values again")).clicked();
        let mut steps = Vec::new();
        if let Some((connection, line)) = taken {
            steps.push(Step::UseConnection { connection, page: pi, line, t: before.t });
        }
        steps.extend(order.map(|(name, args)| Step::Run(name, args)));
        steps.extend(merge.map(|w| Step::Run("merge_definition_points", serde_json::json!({ "wires": [w] }))));
        if !same(&cd, &before) {
            steps.push(Step::OpenConnDef { page: pi, before: Box::new(before), after: Box::new(cd) });
        }
        if reapply {
            steps.push(Step::ReapplyConnDef(pi, id));
        }
        self.drawing_steps(steps);
    }

    /// The names of several interruption points: one field for all of them and one for each, from the top and from the
    /// left. Enter goes on to the next.
    pub fn interruption_names(&mut self, ui: &mut egui::Ui, pi: usize, syms: &[usize]) {
        let page = &self.session.prj.pages[pi];
        let mut points: Vec<(usize, &openecraft_core::model::SymbolInst)> = syms.iter().map(|&i| (i, &page.symbols[i])).collect();
        points.sort_by(|(_, a), (_, b)| a.pos.y.total_cmp(&b.pos.y).then(a.pos.x.total_cmp(&b.pos.x)));
        let names: Vec<String> = points.iter().map(|(_, s)| self.session.prj.function_of(s).label.clone()).collect();
        let same = names.iter().all(|n| *n == names[0]);
        let rows: Vec<(usize, u64)> = points.iter().map(|&(i, s)| (i, s.id)).collect();
        let can = self.plugins.command("rename_interruption_points").is_some();
        let mut step = None;
        ui.label(RichText::new(tr("Name")).strong()).on_hover_text(tr("Points with the same name are connected"));
        ui.add_enabled_ui(can, |ui| {
            egui::Grid::new("point_names").num_columns(2).show(ui, |ui| {
                ui.label(tr("All"));
                let all = if same { names[0].as_str() } else { "" };
                if let Some(name) = name_field(ui, rows[0].1, true, all, if same { "" } else { tr("(several)") }).0 {
                    step = Some(Step::InterruptionName(pi, rows.clone(), name));
                }
                ui.end_row();
                for (n, (row, name)) in rows.iter().zip(&names).enumerate() {
                    ui.label((n + 1).to_string());
                    let (typed, entered) = name_field(ui, row.1, false, name, "");
                    if let Some(name) = typed {
                        step = Some(Step::InterruptionName(pi, vec![*row], name));
                    }
                    if let Some(next) = rows.get(n + 1).filter(|_| entered) {
                        ui.memory_mut(|m| m.request_focus(name_id(next.1, false)));
                    }
                    ui.end_row();
                }
            });
        });
        self.drawing_steps(step.into_iter().collect());
    }

    /// Side of the name and cross reference of interruption points (`syms`: their
    /// indices on the page), and a reset of the texts placed by hand.
    pub fn interruption_texts(&mut self, ui: &mut egui::Ui, pi: usize, syms: &[usize]) {
        // Only the texts of a vertical point can be turned along its conductor.
        let vertical = syms.iter().all(|&i| {
            let s = &self.session.prj.pages[pi].symbols[i];
            self.session.prj.symbol(&s.sym).is_some_and(|d| render::is_vertical_point(&d, s))
        });
        let page = &self.session.prj.pages[pi];
        let first = page.symbols[syms[0]].text_side;
        let same = syms.iter().all(|&i| page.symbols[i].text_side == first);
        let by_hand = syms.iter().any(|&i| page.symbols[i].label_place.is_some() || page.symbols[i].xref_place.is_some());
        let placed = syms.iter().any(|&i| page.symbols[i].texts_placed());
        let mut chosen = None;
        let mut reset = false;
        let mut turned = syms.iter().all(|&i| page.symbols[i].text_along);
        let mut turn = false;
        let can = self.plugins.command("place_interruption_texts").is_some();
        ui.separator();
        ui.add_enabled_ui(can, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Name and cross reference"));
                egui::ComboBox::from_id_salt("intr_side").selected_text(if same { first.title() } else { tr("(several)") }).show_ui(ui, |ui| {
                    for side in TextSide::ALL {
                        if ui.selectable_label(same && side == first, side.title()).clicked() {
                            chosen = Some(side);
                        }
                    }
                });
                if placed && icons::button(ui, Icon::Undo, tr("Reset to automatic placement")).clicked() {
                    chosen = Some(TextSide::Auto);
                    reset = true;
                }
            });
            let can_turn = vertical || turned;
            if ui.add_enabled(can_turn, egui::Checkbox::new(&mut turned, tr("Turn along a vertical conductor"))).changed() {
                turn = true;
            }
        });
        if !can {
            ui.weak(tr("The plugin of this command is switched off"));
        }
        if by_hand {
            ui.weak(tr("Placed by hand; choosing a side places them anew."));
        } else if syms.len() == 1 {
            ui.weak(tr("Drag the name or the cross reference of the selected point to place it."));
        }
        let rows: Vec<(usize, u64)> = syms.iter().map(|&i| (i, page.symbols[i].id)).collect();
        let mut steps = Vec::new();
        if let Some(side) = chosen {
            steps.push(Step::InterruptionSide(pi, rows.clone(), side, reset));
        }
        if turn {
            steps.push(Step::InterruptionAlong(pi, rows, turned));
        }
        self.drawing_steps(steps);
    }

    /// The interruption points with the name of `id` in their order, each to show, and moved up and
    /// down where the order decides what refers to what.
    pub fn interruption_order(&mut self, ui: &mut egui::Ui, idx: &Index, pi: usize, id: u64) {
        let prj = &self.session.prj;
        let Some(s) = prj.pages[pi].symbols.iter().find(|s| s.id == id && !s.label.is_empty()) else { return };
        let key = s.interruption_key();
        let all = idx.interruption_points(prj, &key);
        let keyed = |l: &Loc| prj.pages[l.page].symbols.iter().any(|s| s.id == l.sym_id && !s.sort_key.is_empty());
        let sorted = all.iter().any(keyed);
        // In a star of its own source the order is that of the references listed at the source.
        let decides = prj.xref.interruptions != InterruptionMode::All || idx.star_sources.contains_key(&key);
        // A new order can write to every point of the name.
        let kept = all.iter().find_map(|l| {
            let page = &prj.pages[l.page];
            if page.locked {
                return Some(tr("Released page – read only").to_string());
            }
            super::remote_ui::page_holder(prj, self.limits.shared, l.page).map(|user| tr_fmt!("Locked by {} – read only", user)).or_else(|| super::remote_ui::kept(&self.limits.sections, |r| r.page(page.id)).map(Into::into))
        });
        let can = self.plugins.command("sort_interruption_points").is_some() && kept.is_none();
        let kept = kept.unwrap_or_default();
        let (mut jump, mut order) = (None, None);
        ui.collapsing(tr_fmt!("Points with this name: {}", all.len()), |ui| {
            for (i, l) in all.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.selectable_label(l.sym_id == id, l.reference(prj)).on_hover_text(tr("Show")).clicked() {
                        jump = Some((l.page, l.sym_id));
                    }
                    if idx.star_sources.get(&key).is_some_and(|v| v.iter().any(|x| x.sym_id == l.sym_id)) {
                        ui.weak(tr("Star source"));
                    }
                    if !decides {
                        return;
                    }
                    for (icon, tip, to) in [(Icon::ChevronUp, tr("Move up"), i.checked_sub(1)), (Icon::ChevronDown, tr("Move down"), (i + 1 < all.len()).then_some(i + 1))] {
                        if ui.add_enabled_ui(can && to.is_some(), |ui| icons::button(ui, icon, tip).on_disabled_hover_text(&kept)).inner.clicked() {
                            let mut ids: Vec<u64> = all.iter().map(|l| l.sym_id).collect();
                            ids.swap(i, to.unwrap_or(i));
                            order = Some((ids, false));
                        }
                    }
                });
            }
            if !decides {
                ui.weak(tr("Each point refers to all others; pairs, a star or a chain in Connections › Cross references… follow this order."));
            } else if sorted && ui.add_enabled(can, egui::Button::new(tr("Schematic order"))).on_disabled_hover_text(&kept).clicked() {
                order = Some((vec![id], true));
            }
        });
        if jump.is_some() {
            self.asked.jump = jump;
        }
        if let Some((ids, schematic)) = order {
            self.drawing_steps(vec![Step::InterruptionOrder(ids, schematic)]);
        }
    }

    /// Tag position, placed properties and placement scheme of a symbol.
    pub fn placement_properties(&mut self, ui: &mut egui::Ui, pi: usize, si: usize) {
        let symbols = self.session.prj.symbol_table();
        let s = &self.session.prj.pages[pi].symbols[si];
        let values: Vec<String> = s.props.iter().map(|pp| props::text(&self.session.prj, pi, s, pp)).collect();
        let titles: Vec<String> = s.props.iter().map(|pp| properties::def(&self.session.prj, &pp.key).map(|d| d.title_of(&pp.key)).unwrap_or_else(|| pp.key.clone())).collect();
        let schemes = props::choices(&self.session.prj);
        // A symbol of an older file names its scheme: the ID it resolves to picks the row.
        let current = props::id_of(&self.session.prj, &s.scheme).unwrap_or_else(|| s.scheme.clone());
        let classes = properties::Object::Function(s.id).classes(&self.session.prj);
        let classes: Vec<properties::ObjectClass> =
            [properties::ObjectClass::Device, properties::ObjectClass::Part].into_iter().filter(|_| !s.tag.is_empty()).chain(classes).chain([properties::ObjectClass::Page, properties::ObjectClass::Project]).collect();
        let pins = symbols.get(&s.sym).filter(|d| d.show_pin_labels).map_or(0, |d| d.pins.len().min(s.pins.len()));
        let layer_names: Vec<String> = self.session.prj.layers.iter().map(|l| l.name.clone()).collect();
        let language_codes = self.session.prj.languages.all();
        let base_pins = symbols.get(&s.sym).map_or(0, |d| d.pins.len());
        // One row per designation place: the poles of a single-line symbol share one.
        let stacks = symbols.get(&s.sym).filter(|_| pins > 1).map_or_else(Vec::new, |d| render::pin_label_stacks(&d, s));
        let tag_block = symbols.get(&s.sym).is_some_and(|d| d.show_tag);
        let contact_image = symbols.get(&s.sym).is_some_and(|d| render::shows_contact_image(&self.session.prj, &d, s));
        let unused: Vec<String> = props::unused_schemes(&self.session.prj).into_iter().map(|x| x.name.clone()).collect();
        let open = !s.props.is_empty() || s.tag_offset.is_some() || !s.pin_placements.is_empty() || s.contact_image_offset.is_some() || s.contact_image_place.is_some() || s.own(&self.session.prj, openecraft_core::references::DISPLAY_PROPERTY).is_some();
        let before = s.clone();
        let mut drawn = before.clone();
        let (mut steps, mut click, mut list_error) = (Vec::new(), None, None);
        egui::CollapsingHeader::new(tr("Property placement")).id_salt("placement").default_open(open).show(ui, |ui| {
            let added = super::properties_ui::key_picker(ui, &self.session.prj, &classes, false, tr("➕ Place property"));
            let whole_list = super::properties_ui::whole_list_row(ui, &props::lists_at(&self.session.prj, pi, &before));
            let s = &mut drawn;
            ui.horizontal(|ui| {
                if !tag_block {
                    return;
                }
                if s.tag_offset.is_some() {
                    ui.weak(tr("Tag placed by hand"));
                    if ui.small_button(tr("Reset")).clicked() {
                        s.tag_offset = None;
                        click = Some("reset_tag_position");
                    }
                } else {
                    ui.weak(tr("Drag the tag of the selected symbol to place it."));
                }
            });
            if contact_image {
                contact_image_placement(ui, s);
            }
            if !s.tag.is_empty() {
                use openecraft_core::references::DISPLAY_PROPERTY;
                let own = s.own(&self.session.prj, DISPLAY_PROPERTY).map(|v| v.into_owned()).unwrap_or_default();
                if let Some(value) = super::xref_ui::display_row(ui, "symxref", &own, tr("As set for the device")) {
                    steps.push(Step::SymbolValue(s.id, DISPLAY_PROPERTY.into(), value));
                }
            }
            // A single connection point is placed freely (device connection points).
            if pins > 1 {
                pin_label_placement(ui, s, &stacks);
            }
            let mut remove = None;
            egui::Grid::new("pprops").num_columns(4).show(ui, |ui| {
                for (i, pp) in s.props.iter_mut().enumerate() {
                    ui.label(&titles[i]).on_hover_text(&pp.key);
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut pp.size).range(1.0..=10.0).clamp_existing_to_range(false).speed(0.1).suffix(" mm"));
                        super::properties_ui::anchor_combo(ui, ("ppanchor", i), &mut pp.anchor);
                        ui.checkbox(&mut pp.name, "").on_hover_text(tr("Shown as \"Name: value\""));
                    });
                    let v = values.get(i).cloned().unwrap_or_default();
                    if v.is_empty() {
                        ui.weak(tr("(empty)"));
                    } else {
                        ui.add(egui::Label::new(v).truncate());
                    }
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                s.props.remove(i);
                click = Some("remove_placed_property");
            }
            let keys: Vec<String> = s.props.iter().map(|pp| pp.key.clone()).collect();
            let mut to_all = None;
            for (i, pp) in s.props.iter_mut().enumerate().filter(|_| remove.is_none()) {
                let others: Vec<String> = keys.iter().enumerate().filter(|(j, k)| *j != i && **k != pp.key).map(|(_, k)| k.clone()).collect();
                let cx = super::arrangement_ui::Context { others: &others, layers: &layer_names, languages: &language_codes, pins: base_pins };
                super::arrangement_ui::settings(ui, i, &titles[i], pp, &cx);
                if ui.small_button(tr_fmt!("Apply settings of {} to all schemes", titles[i])).on_hover_text(tr("Sets the text, format, box, value and unit settings of this property in every scheme of the project that places it and places the schemes again")).clicked() {
                    to_all = Some(pp.clone());
                }
            }
            if pins > 0 {
                super::arrangement_ui::arranged(ui, "pin_labels", tr("Connection point designations"), &mut s.pin_text, true, &layer_names);
            }
            if contact_image {
                super::arrangement_ui::arranged(ui, "contact_image", tr("Contact image"), &mut s.contact_text, false, &layer_names);
            }
            if let Some(k) = added {
                props::add(&symbols, s, &k);
                click = Some("add_placed_property");
            }
            if let Some((key, distance)) = &whole_list {
                match props::place_list(&self.session.prj, pi, s, key, &[], *distance) {
                    Ok(_) => click = Some("place_list_property"),
                    Err(e) => list_error = Some(e),
                }
            }
            let (apply_scheme, save_scheme) = scheme_row(ui, self.plugins, s, &current, &schemes);
            let make_default = default_button(ui, self.plugins, s);
            let mut drop_scheme = None;
            if !unused.is_empty() {
                egui::CollapsingHeader::new(tr_fmt!("Unused schemes: {}", unused.len())).id_salt("unused schemes").show(ui, |ui| {
                    for name in &unused {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                                drop_scheme = Some(name.clone());
                            }
                        });
                    }
                });
            }
            // The schemes come after the symbol: they take it as drawn.
            if make_default {
                steps.push(Step::DefaultScheme(s.library_key().to_string(), s.scheme.clone()));
            }
            if let Some(name) = drop_scheme {
                steps.push(Step::DropScheme(name));
            }
            if let Some(from) = to_all {
                steps.push(Step::TakeSettings(Box::new(from)));
            }
            if let Some(name) = apply_scheme {
                steps.push(Step::ApplyScheme(s.id, name));
            }
            if let Some(name) = save_scheme {
                steps.push(Step::SaveScheme(s.id, name));
            }
        });
        if !same(&before, &drawn) {
            props::mark_changes(&before, &mut drawn);
            let (before, after) = (Object::Symbol(Box::new(before)), Object::Symbol(Box::new(drawn)));
            steps.insert(0, match click {
                Some(name) => Step::Replace { page: pi, name, before, after },
                None => Step::OpenObject { page: pi, before, after },
            });
        }
        self.drawing_steps(steps);
        if let Some(text) = list_error {
            self.asked.messages.push(Message { text, level: Level::Error, ..Default::default() });
        }
    }
}

/// A control whose command lives in a plugin: greyed out saying why when the plugin is switched off.
pub fn command_hint(r: egui::Response, available: bool) -> egui::Response {
    if available { r } else { r.on_disabled_hover_text(tr("The plugin of this command is switched off")) }
}

/// The row of the scheme of a symbol (`current`: the ID of its scheme): the scheme picked (by ID) to be placed again at it, and the name typed to save the
/// properties placed at it under.
fn scheme_row(ui: &mut egui::Ui, plugins: &openecraft_api::Plugins, s: &SymbolInst, current: &str, schemes: &[(String, String)]) -> (Option<String>, Option<String>) {
    let can = |name: &str| plugins.command(name).is_some();
    let (can_apply, can_save) = (can("apply_property_scheme"), can("save_property_scheme"));
    let (mut apply, mut save) = (None, None);
    ui.horizontal(|ui| {
        ui.label(tr("Scheme"));
        let shown = schemes.iter().find(|x| x.0 == current).map(|x| x.1.clone()).unwrap_or_else(|| tr("(none)").into());
        ui.add_enabled_ui(can_apply, |ui| {
            egui::ComboBox::from_id_salt("ppscheme").selected_text(shown).show_ui(ui, |ui| {
                for (name, title) in schemes {
                    if ui.selectable_label(*name == current, title).clicked() {
                        apply = Some(name.clone());
                    }
                }
            })
            .response
        });
        let id = ui.scope_id().with("new_scheme");
        let mut name: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut name).hint_text(tr("Scheme name")).desired_width(90.0));
        let button = ui
            .add_enabled((!s.props.is_empty() || s.pin_text.is_some() || s.contact_text.is_some()) && !name.trim().is_empty() && can_save, egui::Button::new(tr("Save as scheme")))
            .on_hover_text(tr("Saves the placed properties as a placement scheme of the project"));
        if command_hint(button, can_save).clicked() {
            save = Some(name.clone());
            name.clear();
        }
        ui.data_mut(|d| d.insert_temp(id, name));
    });
    (apply, save)
}

/// The button that makes the scheme of a symbol the default of its kind; whether it was clicked.
fn default_button(ui: &mut egui::Ui, plugins: &openecraft_api::Plugins, s: &SymbolInst) -> bool {
    let can = plugins.command("set_default_property_scheme").is_some();
    ui.horizontal(|ui| {
        let button = ui.add_enabled(!s.scheme.is_empty() && can, egui::Button::new(tr("Default for this symbol kind"))).on_hover_text(tr("New symbols of this kind get the properties of this scheme"));
        command_hint(button, can).clicked()
    })
    .inner
}

/// A menu of the names of the interruption points, those without a counterpart first; the one
/// clicked.
pub fn interruption_names(ui: &mut egui::Ui, prj: &Project, idx: &Index) -> Option<String> {
    let mut names: Vec<(bool, String)> = Vec::new();
    for locs in idx.interruptions.values() {
        let label = prj.pages[locs[0].page].symbols.iter().find(|s| s.id == locs[0].sym_id).map(|s| s.label.clone()).unwrap_or_default();
        if !label.is_empty() {
            names.push((locs.len() > 1, label));
        }
    }
    names.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| natural_cmp(&a.1, &b.1)));
    names.dedup();
    let mut chosen = None;
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for (paired, name) in names {
            let text = if paired { name.clone() } else { tr_fmt!("{} (no counterpart)", name) };
            if ui.button(text).clicked() {
                chosen = Some(name);
                ui.close();
            }
        }
    });
    chosen
}

/// The two connection points a pre-planned definition point connects, by their designations;
/// one that is gone by its key.
fn planned_ends(prj: &Project, cd: &ConnDef) -> Option<String> {
    let (a, b) = cd.planned()?;
    let name = |e: conndef::PinKey| conndef::locate(prj, e).map_or_else(|| e.to_string(), |(page, sym)| pin_designation(prj, PinRef { page, sym, pin: e.1 }));
    Some(format!("{} – {}", name(a), name(b)))
}

/// Where the typed copy of a region's property value is kept while its field has the focus.
pub fn region_value_id(region: u64, key: &str) -> egui::Id {
    egui::Id::unique(("region_value", region, key))
}

/// The region types the properties offer (`kind`, as the help of the region commands lists them).
const REGION_KINDS: [(&str, &str); 4] = [
    (openecraft_core::model::region::STRUCTURE_BOX, tr_const!("Structure box")),
    ("device_box", tr_const!("Device box")),
    ("macro_box", tr_const!("Macro box")),
    ("mounting_panel", tr_const!("Mounting panel")),
];

/// The title of a region type; a key of a company's own is shown as it is.
fn region_kind_title(kind: &str) -> String {
    REGION_KINDS.iter().find(|(k, _)| *k == kind).map_or_else(|| kind.to_string(), |(_, t)| tr(t).to_string())
}

/// The row that closes a spline (a polygon) or opens it (a polyline); a closed curve
/// needs three points.
fn spline_closed_row(ui: &mut egui::Ui, s: &mut Shape) {
    if !graphics::is_spline(s) {
        return;
    }
    ui.label(tr("Closed curve"));
    let mut closed = s.kind == ShapeKind::Polygon;
    if ui.add_enabled(closed || s.pts.len() > 2, egui::Checkbox::without_text(&mut closed)).changed() {
        s.kind = if closed { ShapeKind::Polygon } else { ShapeKind::Polyline };
    }
    ui.end_row();
}

#[cfg(test)]
mod tests;
