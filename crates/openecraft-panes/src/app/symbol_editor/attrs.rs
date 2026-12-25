//! The attributes of the elements of a symbol as sets: each element has the ones [`visit`] names for its kind, a selection
//! those that all of its elements have. The rows of the property panel are drawn from such a set, for one element, a
//! selection or a drawing tool.

use super::{anchor_edit, field_kind_edit, picture_source_edit, point_edit, symbol_grips};
use crate::app::drawing_ui::{color_field, side_title};
use openecraft_core::fluid::PortKind;
use openecraft_core::geom::P;
use openecraft_core::render;
use openecraft_core::symbols::{Anchor, BlockAlign, FieldKind, LabelSide, Paint, PictureSource, Prim, SymbolDomain};
use openecraft_core::symlib::{Hit, UserSymbol};
use openecraft_i18n::tr;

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
    match prim {
        Prim::Line { color, width, dashed, .. } => visit_line(color, width, dashed, f),
        Prim::Poly { closed, fill, color, width, dashed, paint, .. } | Prim::Path { closed, fill, color, width, dashed, paint, .. } => {
            field!(f, Closed, *closed);
            visit_shape((color, width, dashed), fill, paint, f);
        }
        Prim::Circle { r, fill, color, width, dashed, paint, .. } => {
            field!(f, Radius, *r);
            visit_shape((color, width, dashed), fill, paint, f);
        }
        Prim::Text { text, size, anchor, angle, color, .. } => {
            field!(f, Text, *text);
            field!(f, TextSize, *size);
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

    /// The rows of the attributes a graphic like `sample` takes from the pen.
    pub fn rows(&mut self, ui: &mut egui::Ui, mut sample: Prim) {
        let mut attrs = intersection(self.0.clone(), &collect(|f| visit_prim(&mut sample, f)));
        for changed in rows(ui, &mut attrs) {
            self.0.iter_mut().filter(|a| a.same(&changed)).for_each(|a| *a = changed.clone());
        }
    }
}

/// The rows of the attributes the elements of `group` share, in a grid of two columns; a change goes to all of them.
pub fn edit(ui: &mut egui::Ui, u: &mut UserSymbol, group: &[Hit]) {
    let changed = rows(ui, &mut shared(u, group));
    if !changed.is_empty() {
        set(u, group, &changed);
    }
}

/// Draws a row for each attribute and gives those that were changed.
fn rows(ui: &mut egui::Ui, attrs: &mut [Attr]) -> Vec<Attr> {
    let filled = !attrs.contains(&Attr::Fill(false));
    let drawn = !(filled && attrs.contains(&Attr::Stroke(false)));
    let mut changed = Vec::new();
    for attr in attrs.iter_mut() {
        let hidden = match attr {
            Attr::Color(_) | Attr::LineWidth(_) | Attr::Dashed(_) => !drawn,
            Attr::FillColor(_) => !filled,
            _ => false,
        };
        if hidden {
            continue;
        }
        let before = attr.clone();
        row(ui, attr, filled);
        if *attr != before {
            changed.push(attr.clone());
        }
    }
    changed
}

fn row(ui: &mut egui::Ui, attr: &mut Attr, filled: bool) {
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
        Attr::Angle(_) => tr("Angle"),
        Attr::Flow(_) => tr("Flow alignment"),
        Attr::Stroke(_) => tr("Stroke:"),
        Attr::Color(_) | Attr::FillColor(_) => tr("Colour"),
        Attr::LineWidth(_) => tr("Line width"),
        Attr::Dashed(_) => tr("Dashed"),
        Attr::Fill(_) => tr("Fill:"),
        Attr::Internal(_) => tr("Internal bridge attachment"),
        Attr::Directions(_) => tr("Side contact directions"),
        Attr::Side(_) => tr("Designation side"),
        Attr::Port(_) => tr("Port function"),
        Attr::Field(_) | Attr::Picture(_) | Attr::Align(_) | Attr::RowStep(_) => "",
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
        // Only a filled shape can be without its outline.
        Attr::Stroke(on) => {
            ui.add_enabled(filled, egui::Checkbox::without_text(on));
        }
        Attr::Closed(on) | Attr::Dashed(on) | Attr::Fill(on) | Attr::Internal(on) => {
            ui.checkbox(on, "");
        }
        Attr::Color(color) => color_field(ui, color),
        Attr::FillColor(color) => {
            ui.push_id("fill", |ui| color_field(ui, color));
        }
        Attr::LineWidth(width) => {
            let mut shown = if *width > 0.0 { *width } else { render::SYMBOL_W };
            if ui.add(egui::DragValue::new(&mut shown).speed(0.05).range(0.01..=10.0).clamp_existing_to_range(false).max_decimals(2).suffix(" mm")).changed() {
                *width = shown;
            }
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
        Attr::Field(_) | Attr::Picture(_) | Attr::Align(_) | Attr::RowStep(_) => {}
    }
    ui.end_row();
}

#[cfg(test)]
mod tests;
