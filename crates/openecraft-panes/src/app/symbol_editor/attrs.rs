//! The attributes of the elements of a symbol as sets: each element has the ones [`visit`] names for its kind, a selection
//! those that all of its elements have. The cards of the property panel are drawn from such a set, for one element, a
//! selection or a drawing tool.

use super::{anchor_edit, field_kind_edit, picture_source_edit, point_edit, symbol_grips};
use crate::app::drawing_ui::{paint_button, side_title};
use openecraft_core::fluid::PortKind;
use openecraft_core::geom::P;
use openecraft_core::render;
use openecraft_core::symbols::{Anchor, BlockAlign, FieldKind, LabelSide, Paint, PictureSource, Prim, SymbolDomain};
use openecraft_core::symlib::{Hit, UserSymbol};
use openecraft_i18n::tr;
use openecraft_ui::ui_kit::{card, card_header};

/// An attribute with its value; the same attribute of two elements is the same variant.
#[derive(Clone, Debug, PartialEq)]
pub enum Attr {
    Length(f32),
    Width(f32),
    Height(f32),
    Radius(f32),
    Closed(bool),
    Text(String),
    Field(FieldKind),
    Picture(PictureSource),
    TextSize(f32),
    /// The width of the letters to their usual width.
    TextWidth(f32),
    Align(Anchor),
    Angle(f32),
    RowStep(P),
    Flow(BlockAlign),
    Stroke(bool),
    Color(Option<[u8; 3]>),
    /// 0 is the normal line width of a symbol.
    LineWidth(f32),
    Dashed(bool),
    Fill(bool),
    FillColor(Option<[u8; 3]>),
    Internal(bool),
    Directions(u8),
    Side(Option<LabelSide>),
    Port(Option<PortKind>),
}

impl Attr {
    fn same(&self, other: &Attr) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// Shows `f` an attribute with the value of a field and takes over the value it leaves.
macro_rules! field {
    ($f:ident, $attr:ident, $value:expr) => {{
        let mut attr = Attr::$attr(Clone::clone(&$value));
        $f(&mut attr);
        if let Attr::$attr(v) = attr {
            if v != $value {
                $value = v;
            }
        }
    }};
}

/// Shows `f` every attribute of the element `hit`, to read or to change it.
fn visit(u: &mut UserSymbol, hit: Hit, f: &mut dyn FnMut(&mut Attr)) {
    match hit {
        Hit::Prim(i) => {
            if let Some(prim) = u.prims.get_mut(i) {
                visit_prim(prim.plain_mut(), f);
            }
        }
        Hit::Pin(i) if i < u.pins.len() => {
            field!(f, Internal, u.pins[i].internal);
            let mut mask = u.pin_directions.get(&i).copied().unwrap_or(15);
            field!(f, Directions, mask);
            if mask == 15 {
                u.pin_directions.remove(&i);
            } else {
                u.pin_directions.insert(i, mask);
            }
            let mut side = u.pin_label_sides.get(&i).copied();
            field!(f, Side, side);
            match side {
                Some(side) => u.pin_label_sides.insert(i, side),
                None => u.pin_label_sides.remove(&i),
            };
            if u.domain != SymbolDomain::Electrical {
                let mut port = u.fluid_ports.get(&i).copied();
                field!(f, Port, port);
                match port {
                    Some(port) => u.fluid_ports.insert(i, port),
                    None => u.fluid_ports.remove(&i),
                };
            }
        }
        Hit::Pin(_) => {}
    }
}

fn visit_prim(prim: &mut Prim, f: &mut dyn FnMut(&mut Attr)) {
    if let Some(frame) = symbol_grips::frame(prim) {
        let before = (frame.r.width(), frame.r.height());
        let mut size = before;
        field!(f, Width, size.0);
        field!(f, Height, size.1);
        if size != before {
            symbol_grips::set_frame_size(prim, size.0, size.1);
        }
    }
    if let Prim::Line { a, b, .. } = prim {
        let before = a.dist(*b);
        let mut length = before;
        field!(f, Length, length);
        if length != before {
            symbol_grips::set_length(prim, length);
        }
    }
    let path = matches!(prim, Prim::Path { .. });
    match prim {
        Prim::Line { color, width, dashed, .. } => visit_line(color, width, dashed, f),
        Prim::Poly { closed, fill, color, width, dashed, paint, .. } | Prim::Path { closed, fill, color, width, dashed, paint, .. } => {
            field!(f, Closed, *closed);
            let before = *width;
            visit_shape((color, width, dashed), fill, paint, f);
            // A path names its width, also the default.
            if path && *width == 0.0 && before != 0.0 {
                *width = render::SYMBOL_W;
            }
        }
        Prim::Circle { r, fill, color, width, dashed, paint, .. } => {
            field!(f, Radius, *r);
            visit_shape((color, width, dashed), fill, paint, f);
        }
        Prim::Text { text, size, anchor, angle, color, width_factor, .. } => {
            field!(f, Text, *text);
            field!(f, TextSize, *size);
            field!(f, TextWidth, *width_factor);
            field!(f, Align, *anchor);
            visit_angle(angle, f);
            field!(f, Color, *color);
        }
        Prim::Field { kind, size, anchor, angle, .. } => {
            field!(f, Field, *kind);
            field!(f, TextSize, *size);
            field!(f, Align, *anchor);
            visit_angle(angle, f);
        }
        Prim::PropertyBlock(block) => {
            field!(f, TextSize, block.size);
            field!(f, Align, block.anchor);
            field!(f, Angle, block.angle);
            field!(f, RowStep, block.step);
            field!(f, Flow, block.align);
            field!(f, Color, block.color);
        }
        Prim::PartPicture { source, .. } => field!(f, Picture, *source),
        Prim::Image { .. } | Prim::When { .. } => {}
    }
}

fn visit_line(color: &mut Option<[u8; 3]>, width: &mut f32, dashed: &mut bool, f: &mut dyn FnMut(&mut Attr)) {
    field!(f, Color, *color);
    field!(f, LineWidth, *width);
    field!(f, Dashed, *dashed);
}

fn visit_shape((color, width, dashed): (&mut Option<[u8; 3]>, &mut f32, &mut bool), fill: &mut bool, paint: &mut Paint, f: &mut dyn FnMut(&mut Attr)) {
    let mut stroke = !paint.no_stroke;
    field!(f, Stroke, stroke);
    visit_line(color, width, dashed, f);
    field!(f, Fill, *fill);
    field!(f, FillColor, paint.fill_color);
    // A shape without a fill shows its outline, so that it does not disappear.
    paint.no_stroke = !stroke && *fill;
}

/// No angle is 0, and stays none until one is set.
fn visit_angle(angle: &mut Option<f32>, f: &mut dyn FnMut(&mut Attr)) {
    let before = angle.unwrap_or_default();
    let mut degrees = before;
    field!(f, Angle, degrees);
    if degrees != before {
        *angle = Some(degrees);
    }
}

fn collect(visit: impl FnOnce(&mut dyn FnMut(&mut Attr))) -> Vec<Attr> {
    let mut all = Vec::new();
    visit(&mut |attr| all.push(attr.clone()));
    all
}

/// The attributes that are in both sets, with the values of `a`.
fn intersection(mut a: Vec<Attr>, b: &[Attr]) -> Vec<Attr> {
    a.retain(|x| b.iter().any(|y| x.same(y)));
    a
}

/// The attributes every element of `group` has, with the values of its first element.
pub fn shared(u: &mut UserSymbol, group: &[Hit]) -> Vec<Attr> {
    let mut sets = group.iter().map(|&hit| collect(|f| visit(u, hit, f)));
    let first = sets.next().unwrap_or_default();
    sets.fold(first, |common, set| intersection(common, &set))
}

fn take_from<'a>(values: &'a [Attr]) -> impl FnMut(&mut Attr) + 'a {
    move |attr| {
        if let Some(value) = values.iter().find(|v| v.same(attr)) {
            *attr = value.clone();
        }
    }
}

/// Gives every element of `group` the attributes `values`; its others stay.
pub fn set(u: &mut UserSymbol, group: &[Hit], values: &[Attr]) {
    for &hit in group {
        visit(u, hit, &mut take_from(values));
    }
}

/// The attributes the drawing tools give what they draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Pen(Vec<Attr>);

impl Default for Pen {
    fn default() -> Pen {
        Pen(vec![Attr::Stroke(true), Attr::Color(None), Attr::LineWidth(0.0), Attr::Dashed(false), Attr::Fill(false), Attr::FillColor(None)])
    }
}

impl Pen {
    /// The new graphic `prim` with the attributes of the pen it has; an open line is not filled.
    pub fn draw(&self, mut prim: Prim) -> Prim {
        let open = matches!(prim, Prim::Poly { closed: false, .. });
        let values: Vec<Attr> = self.0.iter().filter(|a| !(open && matches!(a, Attr::Fill(_) | Attr::FillColor(_)))).cloned().collect();
        visit_prim(&mut prim, &mut take_from(&values));
        prim
    }

    /// The cards of the attributes a graphic like `sample` takes from the pen.
    pub fn cards(&mut self, ui: &mut egui::Ui, mut sample: Prim) {
        let mut attrs = intersection(self.0.clone(), &collect(|f| visit_prim(&mut sample, f)));
        for changed in cards(ui, &mut attrs, None) {
            self.0.iter_mut().filter(|a| a.same(&changed)).for_each(|a| *a = changed.clone());
        }
    }
}

/// The cards of the attributes the elements of `group` share; a change goes to all of them. `place` draws the rows of
/// their place at the top of the geometry.
pub fn edit(ui: &mut egui::Ui, u: &mut UserSymbol, group: &[Hit], place: impl FnOnce(&mut egui::Ui, &mut UserSymbol)) {
    let mut attrs = shared(u, group);
    let changed = cards(ui, &mut attrs, Some(Box::new(|ui: &mut egui::Ui| place(ui, u))));
    if !changed.is_empty() {
        set(u, group, &changed);
    }
}

/// The cards of the panel, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
enum Section {
    Geometry,
    Text,
    Paint,
    Connection,
}

impl Section {
    const ALL: [Section; 4] = [Section::Geometry, Section::Text, Section::Paint, Section::Connection];

    /// The heading over the attributes `of`.
    fn title(self, of: &[&mut Attr]) -> &'static str {
        let has = |test: fn(&Attr) -> bool| of.iter().any(|a| test(a));
        match self {
            Section::Geometry => tr("Geometry"),
            Section::Text => tr("Text"),
            Section::Paint if has(|a| matches!(a, Attr::Fill(_))) => tr("Fill and stroke"),
            Section::Paint if has(|a| matches!(a, Attr::LineWidth(_))) => name(tr("Stroke:")),
            Section::Paint => tr("Colour"),
            Section::Connection => tr("Connection point"),
        }
    }

    /// The card of `attr`; the colour is the one of the text in a set of `texts`.
    fn of(attr: &Attr, texts: bool) -> Section {
        match attr {
            Attr::Length(_) | Attr::Width(_) | Attr::Height(_) | Attr::Radius(_) | Attr::Closed(_) | Attr::Picture(_) => Section::Geometry,
            Attr::Text(_) | Attr::Field(_) | Attr::TextSize(_) | Attr::TextWidth(_) | Attr::Align(_) | Attr::Angle(_) | Attr::RowStep(_) | Attr::Flow(_) => Section::Text,
            Attr::Color(_) if texts => Section::Text,
            Attr::Stroke(_) | Attr::Color(_) | Attr::LineWidth(_) | Attr::Dashed(_) | Attr::Fill(_) | Attr::FillColor(_) => Section::Paint,
            Attr::Internal(_) | Attr::Directions(_) | Attr::Side(_) | Attr::Port(_) => Section::Connection,
        }
    }
}

/// A label without the colon the catalog has it with ("Stroke" alone is the one of a cylinder, "Fill" a command).
fn name(label: &'static str) -> &'static str {
    label.trim_end_matches([':', '：', ' ', '\u{a0}'])
}

/// Draws the rows of the place of a selection.
type PlaceRows<'a> = Box<dyn FnOnce(&mut egui::Ui) + 'a>;

/// Draws a card for each section of the attributes and gives those that were changed.
fn cards(ui: &mut egui::Ui, attrs: &mut [Attr], mut place: Option<PlaceRows<'_>>) -> Vec<Attr> {
    let find = |test: fn(&Attr) -> Option<bool>| attrs.iter().find_map(test);
    let fill = find(|a| if let Attr::Fill(on) = a { Some(*on) } else { None });
    let stroke = find(|a| if let Attr::Stroke(on) = a { Some(*on) } else { None });
    // Only a filled shape can be without its outline.
    let filled = fill == Some(true);
    let drawn = !(filled && stroke == Some(false));
    let (mut fill_on, mut stroke_on) = (filled, stroke != Some(false));
    let outline = attrs.iter().find_map(|a| if let Attr::Color(color) = a { *color } else { None });
    let texts = attrs.iter().any(|a| matches!(a, Attr::TextSize(_)));
    let mut changed = Vec::new();
    for section in Section::ALL {
        let mut of: Vec<&mut Attr> = attrs.iter_mut().filter(|a| Section::of(a, texts) == section).collect();
        let place = if section == Section::Geometry { place.take() } else { None };
        if of.is_empty() && place.is_none() {
            continue;
        }
        let before: Vec<Attr> = of.iter().map(|a| (**a).clone()).collect();
        card(ui, |ui| {
            card_header(ui, section.title(&of));
            property_grid(ui, section, |ui| {
                if let Some(place) = place {
                    place(ui);
                }
                for attr in &mut of {
                    match attr {
                        Attr::Color(color) => {
                            ui.label(if fill.is_some() { name(tr("Stroke:")) } else { tr("Colour") });
                            // Only a shape that can be filled can be without its outline.
                            let mut on = drawn;
                            let switch = (fill.is_some() && stroke.is_some()).then_some(&mut on);
                            let locked = (!filled).then(|| tr("Choose a fill first: a shape without a fill needs its outline"));
                            paint_button(ui, switch, locked, color, None);
                            if on != drawn {
                                stroke_on = on;
                            }
                            ui.end_row();
                        }
                        Attr::FillColor(color) => {
                            ui.label(name(tr("Fill:")));
                            ui.push_id("fill", |ui| paint_button(ui, Some(&mut fill_on), None, color, outline));
                            ui.end_row();
                        }
                        // The menus of the colours switch these.
                        Attr::Stroke(_) | Attr::Fill(_) => {}
                        Attr::LineWidth(_) | Attr::Dashed(_) if !drawn => {}
                        _ => row(ui, attr),
                    }
                }
            });
        });
        for attr in &mut of {
            match attr {
                Attr::Stroke(on) => *on = stroke_on,
                Attr::Fill(on) => *on = fill_on,
                _ => {}
            }
        }
        // What is switched on takes the colour chosen with it in the whole selection.
        let (stroke_chosen, fill_chosen) = (stroke == Some(false) && stroke_on, fill == Some(false) && fill_on);
        let chosen = |a: &Attr| matches!(a, Attr::Color(_)) && stroke_chosen || matches!(a, Attr::FillColor(_)) && fill_chosen;
        changed.extend(of.iter().zip(before).filter(|(a, b)| ***a != *b || chosen(a)).map(|(a, _)| (**a).clone()));
    }
    changed
}

/// The rows of a card: names on the left, values on the right.
pub fn property_grid<R>(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, rows: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Grid::new(("property_grid", id)).num_columns(2).min_col_width(96.0).spacing([8.0, 6.0]).striped(true).show(ui, rows).inner
}

fn row(ui: &mut egui::Ui, attr: &mut Attr) {
    let length = |ui: &mut egui::Ui, v: &mut f32| ui.add(egui::DragValue::new(v).range(0.01..=1000.0).clamp_existing_to_range(false).speed(0.1).suffix(" mm"));
    match attr {
        // These draw their label and end their row.
        Attr::Field(kind) => return field_kind_edit(ui, kind),
        Attr::Picture(source) => return picture_source_edit(ui, source),
        Attr::Align(anchor) => return anchor_edit(ui, anchor),
        Attr::RowStep(step) => {
            point_edit(ui, tr("Row step"), step, 0.1);
            return;
        }
        _ => {}
    }
    let label = ui.label(match attr {
        Attr::Length(_) => tr("Length"),
        Attr::Width(_) => tr("Width"),
        Attr::Height(_) => tr("Height"),
        Attr::Radius(_) => tr("Radius"),
        Attr::Closed(_) => tr("Closed shape"),
        Attr::Text(_) => tr("Text"),
        Attr::TextSize(_) => tr("Size"),
        Attr::TextWidth(_) => tr("Width factor"),
        Attr::Angle(_) => tr("Angle"),
        Attr::Flow(_) => tr("Flow alignment"),
        Attr::LineWidth(_) => tr("Line width"),
        Attr::Dashed(_) => tr("Dashed"),
        Attr::Internal(_) => tr("Internal bridge attachment"),
        Attr::Directions(_) => tr("Side contact directions"),
        Attr::Side(_) => tr("Designation side"),
        Attr::Port(_) => tr("Port function"),
        Attr::Field(_) | Attr::Picture(_) | Attr::Align(_) | Attr::RowStep(_) | Attr::Stroke(_) | Attr::Color(_) | Attr::Fill(_) | Attr::FillColor(_) => "",
    });
    match attr {
        Attr::Length(v) | Attr::Width(v) | Attr::Height(v) => {
            length(ui, v);
        }
        Attr::Radius(r) => {
            ui.add(egui::DragValue::new(r).speed(0.1).range(0.1..=100.0).clamp_existing_to_range(false));
        }
        Attr::Text(text) => {
            ui.add(openecraft_ui::ui_kit::text_field(ui, text, 160.0));
        }
        Attr::TextSize(size) => {
            ui.add(egui::DragValue::new(size).speed(0.1).range(0.5..=20.0).clamp_existing_to_range(false));
        }
        Attr::TextWidth(factor) => {
            let field = egui::DragValue::new(factor).range(openecraft_core::model::WIDTH_FACTOR).clamp_existing_to_range(false).speed(0.01).max_decimals(2);
            ui.add(field).on_hover_text(tr("Width of the letters to their usual width (0.8: narrow lettering)"));
        }
        Attr::Angle(degrees) => {
            ui.add(egui::DragValue::new(degrees).range(-360.0..=360.0).clamp_existing_to_range(false));
        }
        Attr::Flow(align) => {
            let title = |a: BlockAlign| match a {
                BlockAlign::Start => tr("Start"),
                BlockAlign::Middle => tr("Centre"),
                BlockAlign::End => tr("End"),
            };
            egui::ComboBox::from_id_salt("block_align").selected_text(title(*align)).show_ui(ui, |ui| {
                for a in [BlockAlign::Start, BlockAlign::Middle, BlockAlign::End] {
                    ui.selectable_value(align, a, title(a));
                }
            });
        }
        Attr::Closed(on) | Attr::Dashed(on) | Attr::Internal(on) => {
            ui.checkbox(on, "");
        }
        Attr::LineWidth(width) => {
            openecraft_ui::ui_kit::width_button(ui, width, render::SYMBOL_W);
        }
        Attr::Directions(mask) => {
            ui.vertical(|ui| {
                for pair in [[(tr("Up"), 1), (tr("Right"), 2)], [(tr("Down"), 4), (tr("Left"), 8)]] {
                    ui.horizontal(|ui| {
                        for (title, bit) in pair {
                            let mut on = *mask & bit != 0;
                            if ui.checkbox(&mut on, title).changed() {
                                *mask ^= bit;
                            }
                        }
                    });
                }
            });
        }
        Attr::Side(side) => {
            label.on_hover_text(tr("Side of the connection point designation that the automatic placement tries first; it turns with the symbol, and other texts or wires there still push the designation aside"));
            egui::ComboBox::from_id_salt("pin_label_side").selected_text(side_title(*side)).show_ui(ui, |ui| {
                for value in std::iter::once(None).chain(LabelSide::ALL.into_iter().map(Some)) {
                    ui.selectable_value(side, value, side_title(value));
                }
            });
        }
        Attr::Port(kind) => {
            let title = |k: Option<PortKind>| k.map_or_else(|| tr("Automatic"), |k| k.title());
            egui::ComboBox::from_id_salt("port_function").selected_text(title(*kind)).show_ui(ui, |ui| {
                for value in std::iter::once(None).chain(PortKind::ALL.into_iter().map(Some)) {
                    ui.selectable_value(kind, value, title(value));
                }
            });
        }
        // [`cards`] draws the colours with their switches.
        Attr::Field(_) | Attr::Picture(_) | Attr::Align(_) | Attr::RowStep(_) | Attr::Stroke(_) | Attr::Color(_) | Attr::Fill(_) | Attr::FillColor(_) => {}
    }
    ui.end_row();
}

#[cfg(test)]
mod tests;
