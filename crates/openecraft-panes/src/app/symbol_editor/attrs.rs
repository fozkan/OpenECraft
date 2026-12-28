//! The attributes of the elements of a symbol as sets: each element has the ones [`visit`] names for its kind, a selection
//! those that all of its elements have (`app::attrs`, which draws the cards of such a set).

use super::symbol_grips;
use crate::app::attrs::{cards, collect, common, coordinates, field, take_from, Attr, Env, Shared, Spot};
use openecraft_core::render;
use openecraft_core::symbols::{Dash, Paint, Prim, SymbolDomain};
use openecraft_core::geom::GRID;
use openecraft_core::symlib::{self, Hit, UserSymbol};

/// Shows `f` every attribute of the element `hit`, to read or to change it.
fn visit(u: &mut UserSymbol, hit: Hit, f: &mut dyn FnMut(&mut Attr)) {
    match hit {
        Hit::Prim(i) => {
            if let Some(prim) = u.prims.get_mut(i) {
                visit_prim(prim.plain_mut(), f);
            }
        }
        Hit::Pin(i) if i < u.pins.len() => {
            let mut pos = u.pins[i].pos;
            coordinates(Spot::Position, &mut pos, f);
            if pos != u.pins[i].pos {
                u.pins[i].pos = symlib::snap(pos, GRID);
            }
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
    match prim {
        Prim::Line { a, b, .. } => {
            coordinates(Spot::Start, a, f);
            coordinates(Spot::End, b, f);
        }
        Prim::Circle { c, .. } => coordinates(Spot::Centre, c, f),
        Prim::Text { pos, .. } | Prim::Field { pos, .. } => coordinates(Spot::Position, pos, f),
        Prim::PropertyBlock(block) => coordinates(Spot::Position, &mut block.pos, f),
        _ => {}
    }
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

fn visit_line(color: &mut Option<[u8; 3]>, width: &mut f32, dashed: &mut Dash, f: &mut dyn FnMut(&mut Attr)) {
    field!(f, Color, *color);
    field!(f, LineWidth, *width);
    field!(f, LineType, *dashed);
}

fn visit_shape((color, width, dashed): (&mut Option<[u8; 3]>, &mut f32, &mut Dash), fill: &mut bool, paint: &mut Paint, f: &mut dyn FnMut(&mut Attr)) {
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

/// The attributes every element of `group` has.
pub fn shared(u: &mut UserSymbol, group: &[Hit]) -> Vec<Shared> {
    common(group.iter().map(|&hit| collect(|f| visit(u, hit, f))))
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
        Pen(vec![Attr::Stroke(true), Attr::Color(None), Attr::LineWidth(0.0), Attr::LineType(Dash::Solid), Attr::Fill(false), Attr::FillColor(None)])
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
        let of_sample = collect(|f| visit_prim(&mut sample, f));
        let pen = self.0.iter().filter(|a| of_sample.iter().any(|b| a.same(b)));
        let mut attrs: Vec<Shared> = pen.map(|a| Shared { attr: a.clone(), varies: false }).collect();
        for changed in cards(ui, &mut attrs, None, &Env::default()) {
            self.0.iter_mut().filter(|a| a.same(&changed)).for_each(|a| *a = changed.clone());
        }
    }
}

/// The cards of the attributes the elements of `group` share; a change goes to all of them. `place` draws the rows of
/// their place at the top of the geometry.
pub fn edit(ui: &mut egui::Ui, u: &mut UserSymbol, group: &[Hit], place: impl FnOnce(&mut egui::Ui, &mut UserSymbol)) {
    let mut attrs = shared(u, group);
    let changed = cards(ui, &mut attrs, Some(Box::new(|ui: &mut egui::Ui| place(ui, u))), &Env::default());
    if !changed.is_empty() {
        set(u, group, &changed);
    }
}

#[cfg(test)]
mod tests;
