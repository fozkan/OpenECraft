//! Schematic editing beyond symbols and wires: drawing tools, layers, dimensions,
//! images, connection and cable definitions, property placement, and the
//! connection / cable / layer navigators.

use super::plugins_ui::{move_args, run_named};
use crate::editor::Editor;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_core::graphics::{self, DefaultLayers};
use openecraft_core::model::*;
use openecraft_core::symbols::Anchor;
use openecraft_core::render::{self, Draw, Ink};
use openecraft_core::{forms, structure, translation};
use openecraft_ui::icons::{self, Icon};
use egui::RichText;

pub mod steps;
use steps::{drawing_step, same, Step};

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

/// Sizes of a shape at the drawing scale `scale` of its page: width and height of
/// rectangles and ellipses, the length of lines and the radius of circles, arcs and
/// sectors can be changed; the outline length of arcs, sectors, polylines, polygons and
/// splines is shown.
pub fn shape_size_rows(ui: &mut egui::Ui, s: &mut Shape, scale: f32) {
    use openecraft_core::geom::{p, R};
    let size = |ui: &mut egui::Ui, v: &mut f32| ui.add(egui::DragValue::new(v).range(0.01..=1_000_000.0).clamp_existing_to_range(false).speed(0.5 * scale).suffix(" mm")).changed();
    let (extent, length) = graphics::shape_size(s);
    match s.kind {
        ShapeKind::Rect | ShapeKind::Ellipse => {
            let r = R::from_points(s.a, s.b);
            let (mut w, mut h) = (r.width() * scale, r.height() * scale);
            ui.label(tr("Width"));
            let cw = size(ui, &mut w);
            ui.end_row();
            ui.label(tr("Height"));
            let ch = size(ui, &mut h);
            ui.end_row();
            if cw || ch {
                // A turned shape keeps its middle.
                let size = p(w / scale, h / scale);
                let min = if s.angle == 0.0 { r.min } else { r.center() - size * 0.5 };
                (s.a, s.b) = (min, min + size);
            }
            angle_row(ui, &mut s.angle);
        }
        ShapeKind::Line => {
            let mut l = length * scale;
            ui.label(tr("Length"));
            if size(ui, &mut l) && length > 0.0 {
                s.b = s.a + (s.b - s.a) * (l / scale / length);
            }
            ui.end_row();
        }
        ShapeKind::Circle => {
            let mut r = s.a.dist(s.b) * scale;
            ui.label(tr("Radius"));
            if size(ui, &mut r) {
                s.b = s.a + p(r / scale, 0.0);
            }
            ui.end_row();
        }
        ShapeKind::Arc => {
            let mut r = s.a.dist(s.b) * scale;
            ui.label(tr("Radius"));
            if size(ui, &mut r) {
                graphics::set_radius(s, r / scale);
            }
            ui.end_row();
            ui.label(tr("Length"));
            ui.label(format!("{:.1} mm", length * scale));
            ui.end_row();
        }
        ShapeKind::Polyline | ShapeKind::Polygon | ShapeKind::Other(_) => {
            ui.label(tr("Size"));
            ui.label(format!("{:.1} × {:.1} mm", extent.x * scale, extent.y * scale));
            ui.end_row();
            ui.label(tr("Length"));
            ui.label(format!("{:.1} mm", length * scale));
            ui.end_row();
        }
    }
}

/// The angle an item is turned by, counter-clockwise.
pub fn angle_row(ui: &mut egui::Ui, angle: &mut f32) {
    ui.label(tr("Rotation"));
    if ui.add(egui::DragValue::new(angle).range(-360.0..=360.0).clamp_existing_to_range(false).speed(1.0).suffix(" °")).changed() {
        *angle = openecraft_core::grips::normal_angle(*angle);
    }
    ui.end_row();
}

/// The start and the end angle of an arc or a sector, typed; the centre, the radius and
/// the direction stay.
pub fn arc_angle_rows(ui: &mut egui::Ui, s: &mut Shape) {
    use graphics::segments;
    let Some((mut start, mut end)) = segments::arc_angles(s) else { return };
    let angle = |ui: &mut egui::Ui, v: &mut f32| ui.add(egui::DragValue::new(v).range(0.0..=360.0).clamp_existing_to_range(false).speed(1.0).suffix(" °")).changed();
    ui.label(tr("Start angle"));
    if angle(ui, &mut start) {
        segments::set_arc_angles(s, Some(start), None);
    }
    ui.end_row();
    ui.label(tr("End angle"));
    if angle(ui, &mut end) {
        segments::set_arc_angles(s, None, Some(end));
    }
    ui.end_row();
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

/// The segment table of a shape ([`graphics::segments`]): its points with coordinates from
/// `origin` (the base point of the page), the straight segments between them with their
/// length at the drawing scale `scale` and their angle, all typed; points of polylines,
/// polygons and splines are inserted and removed. Nothing for a shape without points.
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
        egui::Grid::new("segment_points").num_columns(4).striped(true).show(ui, |ui| {
            for h in [tr("Point"), tr("X (mm)"), tr("Y (mm)"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (i, (role, q)) in points.iter().enumerate() {
                ui.label(point_title(s, *role));
                let (mut x, mut y) = (q.x - origin.x, q.y - origin.y);
                let cx = ui.add(egui::DragValue::new(&mut x).speed(0.5).max_decimals(3)).changed();
                let cy = ui.add(egui::DragValue::new(&mut y).speed(0.5).max_decimals(3)).changed();
                if cx || cy {
                    act = Some(Act::Point(i, openecraft_core::geom::p(x + origin.x, y + origin.y)));
                }
                if free && ui.add_enabled_ui(segments::removable(s, i), |ui| icons::button(ui, Icon::Delete, tr("Removes the point"))).inner.clicked() {
                    act = Some(Act::Remove(i));
                }
                ui.end_row();
            }
        });
        if segs.is_empty() {
            return;
        }
        ui.add_space(4.0);
        egui::Grid::new("segment_lengths").num_columns(4).striped(true).show(ui, |ui| {
            for h in [tr("Segment"), tr("Length"), tr("Angle"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (i, g) in segs.iter().enumerate() {
                let (from, to) = if s.kind == ShapeKind::Rect { (g.from, g.to) } else { (g.from + 1, g.to + 1) };
                ui.label(format!("{from} – {to}"));
                if g.editable {
                    let (mut l, mut a) = (g.length * scale, g.angle);
                    if ui.add(egui::DragValue::new(&mut l).range(0.0..=1_000_000.0).clamp_existing_to_range(false).speed(0.5 * scale).max_decimals(3).suffix(" mm")).changed() {
                        act = Some(Act::Segment(i, Some(l / scale), None));
                    }
                    if ui.add(egui::DragValue::new(&mut a).range(0.0..=360.0).clamp_existing_to_range(false).speed(1.0).max_decimals(3).suffix(" °")).changed() {
                        act = Some(Act::Segment(i, None, Some(a)));
                    }
                } else {
                    ui.label(format!("{:.2} mm", g.length * scale));
                    ui.label(format!("{:.2} °", g.angle));
                }
                if free && icons::button(ui, Icon::Plus, tr("Inserts a point in the middle of the segment")).clicked() {
                    act = Some(Act::Insert(i));
                }
                ui.end_row();
            }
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
    paint_button(ui, None, None, color, inherited);
}

/// [`color_button`] of an outline or a fill, which can be switched off (`on`) unless `locked` says why not.
pub fn paint_button(ui: &mut egui::Ui, on: Option<&mut bool>, locked: Option<&str>, color: &mut Option<[u8; 3]>, inherited: Option<[u8; 3]>) {
    let drawn = inherited.map_or_else(|| crate::editor::Palette::new(ui.visuals().dark_mode).line, |[r, g, b]| egui::Color32::from_rgb(r, g, b));
    openecraft_ui::ui_kit::paint_button(ui, on, locked, color, drawn);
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
pub fn text_properties(ui: &mut egui::Ui, prj: &crate::session::Prj, t: &mut TextItem, names: &[String]) -> Option<translation::Suggestion> {
    ui.label(RichText::new(if t.path_function { tr("Path function text") } else { tr("Text") }).strong());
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
        ui.label(tr("Height (mm)"));
        ui.add(egui::DragValue::new(&mut t.size).range(1.0..=50.0).clamp_existing_to_range(false).speed(0.1));
        ui.end_row();
        ui.label(tr("Angle"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut t.angle).range(0.0..=359.9).clamp_existing_to_range(false).speed(1.0).suffix(" °"));
            for a in [0.0, 90.0, 180.0, 270.0] {
                ui.selectable_value(&mut t.angle, a, format!("{a:.0}°"));
            }
        });
        ui.end_row();
        ui.label(tr("Alignment"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("talign").selected_text(anchor_title(t.align)).show_ui(ui, |ui| {
                for a in [Anchor::Left, Anchor::Center, Anchor::Right] {
                    ui.selectable_value(&mut t.align, a, anchor_title(a));
                }
            });
            egui::ComboBox::from_id_salt("tvalign").selected_text(valign_title(t.valign)).show_ui(ui, |ui| {
                for v in [VAnchor::Top, VAnchor::Middle, VAnchor::Bottom] {
                    ui.selectable_value(&mut t.valign, v, valign_title(v));
                }
            });
        });
        ui.end_row();
        ui.label(tr("Wrap width (mm)"));
        ui.add(egui::DragValue::new(&mut t.width).range(0.0..=400.0).clamp_existing_to_range(false).speed(1.0)).on_hover_text(tr("0: no wrapping"));
        ui.end_row();
        ui.label(tr("Width factor"));
        ui.add(egui::DragValue::new(&mut t.width_factor).range(openecraft_core::model::WIDTH_FACTOR).clamp_existing_to_range(false).speed(0.01).max_decimals(2))
            .on_hover_text(tr("Width of the letters to their usual width (0.8: narrow lettering)"));
        ui.end_row();
        ui.label(tr("Style"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut t.bold, tr("Bold"));
            ui.checkbox(&mut t.italic, tr("Italic"));
            ui.checkbox(&mut t.underline, tr("Underline"));
        });
        ui.end_row();
        ui.label(tr("Frame"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut t.frame, tr("Border"));
            ui.checkbox(&mut t.background, tr("Background")).on_hover_text(tr("Covers what is behind the text"));
        });
        ui.end_row();
        ui.label(tr("Link"));
        ui.horizontal(|ui| {
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut t.link, 150.0));
            if openecraft_parts::api::is_web_link(&t.link) {
                if ui.button(tr("Open link")).on_hover_text(tr("Ctrl + click on the text opens it as well")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(t.link.trim().to_string()));
                }
            } else if !t.link.trim().is_empty() {
                ui.colored_label(crate::style::warning(), tr("Only web and e-mail addresses (http, https, mailto) are links"));
            }
        });
        ui.end_row();
        ui.label(tr("Layer"));
        layer_combo(ui, "tlayer", &mut t.layer, names);
        ui.end_row();
    });
    ui.checkbox(&mut t.path_function, tr("Path function text"))
        .on_hover_text(tr("Function text of the functions in this column that have none of their own (device list, terminal, plug and PLC diagrams)"));
    let inherited = graphics::color(prj, &t.layer);
    color_field(ui, &mut t.color, inherited);
    chosen
}

/// What the context menu of a device in the navigator asks for.
#[derive(Clone, Copy)]
pub enum DeviceAction {
    Select,
    Place,
    StopPlacing,
    Rename,
}

/// Context menu of a device in the device navigator.
pub fn device_menu(ui: &mut egui::Ui, placing: bool) -> Option<DeviceAction> {
    let mut a = None;
    if ui.button(tr("Select on this page")).clicked() {
        a = Some(DeviceAction::Select);
    }
    if ui.button(tr("Place functions of this device")).on_hover_text(tr("Symbols placed next get this device tag (contacts are numbered on)")).clicked() {
        a = Some(DeviceAction::Place);
    }
    if placing && ui.button(tr("Stop placing for this device")).clicked() {
        a = Some(DeviceAction::StopPlacing);
    }
    if ui.button(tr("Rename…")).clicked() {
        a = Some(DeviceAction::Rename);
    }
    if a.is_some() {
        ui.close();
    }
    a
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
                    ui.checkbox(&mut l.visible, tr("Visible"));
                    ui.checkbox(&mut l.locked, tr("Locked"));
                    ui.checkbox(&mut l.print, tr("Print"));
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

/// The line-type table of the project: the edit of its rows as a step, and the commands of
/// its buttons (a new line type, one removed).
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
    egui::Grid::new("line_types").num_columns(6).striped(true).show(ui, |ui| {
        for h in [tr("Name"), tr("Pattern"), tr("Pattern length"), tr("Colour index"), tr("Projection"), ""] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        for (i, t) in rows.iter_mut().enumerate() {
            ui.label(&t.name);
            // The pattern is edited as text and taken while it reads as numbers.
            let buffer = ui.make_persistent_id(("line_type_pattern", i));
            let mut text = ui.data(|d| d.get_temp::<String>(buffer)).unwrap_or_else(|| graphics::pattern_text(&t.pattern));
            let parsed = graphics::parse_pattern(&text);
            let mut edit = openecraft_ui::ui_kit::text_field(ui, &mut text, 110.0);
            if parsed.is_none() {
                edit = edit.text_color(ui.visuals().error_fg_color);
            }
            let r = ui.add(edit).on_hover_text(tr("One pattern in mm: above 0 a stroke, below 0 a gap, 0 a dot"));
            if r.changed() {
                if let Some(p) = graphics::parse_pattern(&text) {
                    t.pattern = p;
                }
            }
            if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(buffer, text));
            } else {
                ui.data_mut(|d| d.remove::<String>(buffer));
            }
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut t.length).range(0.0..=graphics::MAX_PATTERN).clamp_existing_to_range(false).speed(0.1).suffix(" mm"));
                if t.length == 0.0 {
                    ui.weak(tr_fmt!("{} mm", t.own_length()));
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut t.color_index).range(0..=255).clamp_existing_to_range(false)).on_hover_text(tr("AutoCAD colour index of the lines without a colour of their own; 0 = none"));
                if t.color_index > 0 {
                    let [r, g, b] = graphics::aci_rgb(t.color_index);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
                }
            });
            egui::ComboBox::from_id_salt(("line_type_projection", i)).selected_text(projection_title(t.projection)).show_ui(ui, |ui| {
                for p in graphics::Projection::ALL {
                    ui.selectable_value(&mut t.projection, p, projection_title(p));
                }
            });
            if icons::button(ui, Icon::Delete, tr("Delete the line type; its shapes and layers keep the look older versions draw")).clicked() {
                out.push(("remove_line_type", serde_json::json!({ "name": t.name })));
            }
            ui.end_row();
        }
    });
    let edited = !same(&rows.as_slice(), &table);
    (edited.then_some(Step::OpenLineTypes(rows)), out)
}

#[cfg(test)]
mod tests;
