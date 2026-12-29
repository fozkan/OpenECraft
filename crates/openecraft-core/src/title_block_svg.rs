//! A title block as an SVG drawing and back. Its elements are plain ones that other programs show and change; the
//! settings SVG has nothing for (conditions, the greatest width of a text) are data at the element, and an element that
//! SVG has none for (a QR code, the logo of the project) is a group with its data.

use crate::dxf_geometry::read_measures;
use crate::forms::items_bounds;
use crate::frame::{TITLE_H, TITLE_W};
use crate::geom::{p, P, R};
use crate::model::forms::{FormItem, Picture, Show};
use crate::symbol_svg::{esc, graphic, hex, holes, look, plain};
use crate::symbols::{Anchor, Dash, Paint, Prim};
use openecraft_i18n::tr;
use openecraft_parts::{read_svg, SvgElement, SvgShape, SVG_GRAPHIC};
use serde_json::Value;
use std::fmt::Write;

/// The mark of a title block at the `<svg>` element, with its name.
const TITLE_BLOCK: &str = "data-oec-title-block";
/// An element of the title block with its settings, at the element that draws it.
const ITEM: &str = "data-oec-item";
/// The fill of a plate, a filled rectangle without a colour.
const PLATE: [u8; 3] = [0xee; 3];

/// What [`title_block_items`] read.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub items: Vec<FormItem>,
    /// What was left out: pictures that are not in the drawing.
    pub skipped: Vec<String>,
}

/// The title block `name` as an SVG drawing in mm that [`title_block_items`] reads back whole.
pub fn title_block_svg(name: &str, items: &[FormItem]) -> String {
    let mut area = R::from_points(P::default(), p(TITLE_W, TITLE_H));
    if let Some((min, max)) = items_bounds(items) {
        area.extend(min);
        area.extend(max);
    }
    let (w, h) = (area.width(), area.height());
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"{} {} {w} {h}\" font-family=\"Arial, Helvetica, sans-serif\" {TITLE_BLOCK}=\"{}\">\n",
        area.min.x,
        area.min.y,
        esc(name)
    );
    for item in items {
        let drawn = drawn(item);
        // The picture itself is in the element.
        let mut held = item.clone();
        if let FormItem::Image { picture, .. } = &mut held {
            *picture = None;
        }
        let marked = drawn.replacen(' ', &format!(" {ITEM}=\"{}\" ", esc(&json(&held))), 1);
        if elements(&marked).is_some_and(|e| matches!(&e[..], [e] if read(e) == [item.clone()])) {
            out.push_str(&marked);
        } else {
            let _ = writeln!(out, "<g {SVG_GRAPHIC}=\"{}\">\n{drawn}</g>", esc(&json(item)));
        }
    }
    out.push_str("</svg>\n");
    out
}

fn json(item: &FormItem) -> String {
    serde_json::to_string(item).unwrap_or_default()
}

fn elements(drawn: &str) -> Option<Vec<SvgElement>> {
    read_svg(&format!("<svg>{drawn}</svg>")).ok().map(|svg| svg.elements)
}

fn text(pos: P, text: &str, size: f32, anchor: Anchor) -> Prim {
    Prim::Text { pos, text: text.into(), size, anchor, angle: None, color: None, width_factor: 1.0 }
}

/// A rectangle with `text` in it, for what the drawing cannot show.
fn named_box(a: P, b: P, name: &str) -> String {
    let r = R::from_points(a, b);
    let size = (r.width() * 0.9 / crate::text::est_width(name, 1.0).max(1.0)).clamp(0.8, (r.height() / 5.0).max(0.8));
    rect(a, b, &look(None, 0.13, Dash::Solid, None)) + &plain(&text(r.center(), name, size, Anchor::Center))
}

fn rect(a: P, b: P, look: &str) -> String {
    let r = R::from_points(a, b);
    format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" {look}/>\n", r.min.x, r.min.y, r.width(), r.height())
}

/// An element as other programs show it, its placeholders as they are written.
fn drawn(item: &FormItem) -> String {
    let dash = |dashed: bool| if dashed { Dash::Dashed } else { Dash::Solid };
    match item {
        FormItem::Line { a, b, width, color, dashed, .. } => plain(&Prim::Line { a: *a, b: *b, dashed: dash(*dashed), color: *color, width: *width }),
        FormItem::Rect { fill: false, width, .. } if *width <= 0.0 => String::new(),
        FormItem::Rect { a, b, width, fill, color, dashed, .. } => {
            let paint = Paint { fill_color: Some(color.unwrap_or(PLATE)), no_stroke: *width <= 0.0 };
            rect(*a, *b, &look(*color, *width, dash(*dashed), fill.then_some(paint)))
        }
        FormItem::Text { pos, text, size, anchor, width_factor, bold, italic, angle, color, .. } => {
            let angle = Some(*angle).filter(|a| *a != 0.0);
            let drawn = plain(&Prim::Text { pos: *pos, text: text.clone(), size: *size, anchor: *anchor, angle, color: *color, width_factor: crate::model::width_factor(*width_factor) });
            let weight = if *bold { " font-weight=\"bold\"" } else { "" };
            let slant = if *italic { " font-style=\"italic\"" } else { "" };
            drawn.replacen("<text", &format!("<text{weight}{slant}"), 1)
        }
        FormItem::Image { a, b, picture: Some(picture), .. } => {
            let at = crate::graphics::fitted_image(picture, *a, *b);
            plain(&Prim::Image { name: picture.file.name.clone(), data: picture.file.data.clone(), corners: [at.a, p(at.b.x, at.a.y), at.b, p(at.a.x, at.b.y)] })
        }
        FormItem::Image { a, b, picture: None, .. } => named_box(*a, *b, item.kind_name()),
        FormItem::Qr { a, size, text, .. } => named_box(*a, *a + p(*size, *size), &format!("QR: {text}")),
        FormItem::Area { pts, holes, color, .. } if holes.is_empty() => {
            plain(&Prim::Poly { pts: pts.clone(), closed: true, fill: true, color: *color, width: 0.0, dashed: Dash::Solid, paint: Paint { fill_color: None, no_stroke: true } })
        }
        FormItem::Area { pts, holes, color, .. } => {
            let ring = |ring: &Vec<P>| ring.iter().enumerate().map(|(i, q)| format!("{}{} {} ", if i == 0 { "M " } else { "L " }, q.x, q.y)).collect::<String>() + "Z ";
            let path: String = std::iter::once(pts).chain(holes).map(ring).collect();
            format!("<path d=\"{}\" fill-rule=\"evenodd\" fill=\"{}\" stroke=\"none\"/>\n", path.trim_end(), hex(*color))
        }
    }
}

/// What an element of the drawing shows as elements of a title block, without what its data says.
fn shown(e: &SvgElement) -> Vec<FormItem> {
    let always = Show::default;
    match graphic(e, true) {
        Some(Prim::Line { a, b, dashed, color, width }) => vec![line(a, b, width, color, dashed)],
        Some(Prim::Circle { c, r, fill, color, width, dashed, paint }) => {
            let pts = (0..24).map(|i| c + crate::text::rotate(p(r, 0.0), i as f32 * 15.0)).collect();
            outline(pts, true, fill, color, width, dashed, paint)
        }
        Some(Prim::Poly { pts, closed, fill, color, width, dashed, paint }) => {
            let holes = holes(e);
            if holes.is_empty() {
                return outline(pts, closed, fill, color, width, dashed, paint);
            }
            let rings = std::iter::once(pts.clone()).chain(holes.clone()).filter(|_| !paint.no_stroke);
            let lines: Vec<FormItem> = rings.flat_map(|ring| outline(ring, true, false, color, width, dashed, Paint::default())).collect();
            let area = FormItem::Area { pts, holes, color: paint.fill_color.or(color).filter(|c| *c != [0; 3]), show: always() };
            std::iter::once(area).chain(lines).collect()
        }
        Some(Prim::Text { pos, text, size, anchor, angle, color, width_factor }) => vec![FormItem::Text {
            pos,
            text,
            size,
            anchor,
            label: false,
            max_width: 0.0,
            width_factor,
            bold: false,
            italic: false,
            angle: angle.unwrap_or_default(),
            color,
            show: always(),
        }],
        Some(Prim::Image { name, data, corners }) => {
            let file = crate::model::document::Document { name, data };
            let Some(px) = file.bytes().ok().and_then(|bytes| crate::graphics::image_pixels(&bytes)) else { return Vec::new() };
            let mut r = R::from_points(corners[0], corners[2]);
            r.extend(corners[1]);
            r.extend(corners[3]);
            vec![FormItem::image(r.min, r.max, Some(Picture { file, px }))]
        }
        _ => Vec::new(),
    }
}

/// Line width; a drawing gives none where it is the usual one.
fn drawn_width(width: f32) -> f32 {
    if width > 0.0 { width } else { crate::render::SYMBOL_W }
}

fn line(a: P, b: P, width: f32, color: Option<[u8; 3]>, dash: Dash) -> FormItem {
    FormItem::Line { a, b, width: drawn_width(width), color, dashed: !dash.is_solid(), show: Show::default() }
}

/// A shape: a rectangle, a filled area and the lines along its edge.
fn outline(pts: Vec<P>, closed: bool, fill: bool, color: Option<[u8; 3]>, width: f32, dash: Dash, paint: Paint) -> Vec<FormItem> {
    let mut r = R::nothing();
    pts.iter().for_each(|q| r.extend(*q));
    let corners = [r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)];
    let is_rect = closed && pts.len() == 4 && corners.iter().all(|c| pts.iter().any(|q| q.dist(*c) < 0.01));
    let inside = paint.fill_color.or(color).filter(|c| *c != [0; 3]);
    let mut out = Vec::new();
    let rect = |width: f32, fill: bool, color: Option<[u8; 3]>| FormItem::Rect { a: r.min, b: r.max, width, fill, color, dashed: !dash.is_solid(), show: Show::default() };
    if fill && is_rect {
        // One without a colour is filled as a plate, so black is written out.
        out.push(rect(0.0, true, Some(inside.unwrap_or_default()).filter(|c| *c != PLATE)));
    } else if fill && pts.len() > 2 {
        out.push(FormItem::Area { pts: pts.clone(), holes: Vec::new(), color: inside, show: Show::default() });
    }
    if paint.no_stroke {
        return out;
    }
    if is_rect {
        out.push(rect(drawn_width(width), false, color));
    } else {
        let ends = pts.iter().zip(pts.iter().skip(1)).chain(pts.last().zip(pts.first()).filter(|_| closed));
        out.extend(ends.map(|(a, b)| line(*a, *b, width, color, dash)));
    }
    out
}

/// The elements an element of the drawing stands for: with the settings it had, and what another program changed.
fn read(e: &SvgElement) -> Vec<FormItem> {
    let mut now = shown(e);
    let Some(mut held) = e.data.get(ITEM).and_then(|v| read_measures::<FormItem>(v)) else { return now };
    if let (FormItem::Image { picture, .. }, [FormItem::Image { picture: shown, .. }]) = (&mut held, &now[..]) {
        *picture = shown.clone();
    }
    let was: Vec<FormItem> = elements(&drawn(&held)).unwrap_or_default().iter().flat_map(shown).collect();
    let values = |items: &[FormItem]| items.iter().map(|i| serde_json::to_value(i).unwrap_or_default()).collect::<Vec<Value>>();
    let (before, after) = (values(&was), values(&now));
    if before.len() == after.len() && before.iter().zip(&after).all(|(a, b)| same(a, b)) {
        return vec![held];
    }
    // Its fields that changed, while it is still an element of its kind.
    let mut out = serde_json::to_value(&held).unwrap_or_default();
    if before.len() == after.len() && before.iter().chain(&after).all(|v| v["type"] == out["type"]) {
        for (a, b) in before.iter().zip(&after) {
            let (Some(a), Some(b), Some(out)) = (a.as_object(), b.as_object(), out.as_object_mut()) else { continue };
            for key in a.keys().chain(b.keys()) {
                match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) if same(x, y) => {}
                    (_, Some(y)) => {
                        out.insert(key.clone(), y.clone());
                    }
                    (_, None) => {
                        out.remove(key);
                    }
                }
            }
        }
        if let Ok(item) = serde_json::from_value(out) {
            return vec![item];
        }
    }
    now.iter_mut().for_each(|item| *item.show_mut() = held.show().clone());
    now
}

/// Whether two values are the same but for the last digits another program writes.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64().zip(y.as_f64()).is_some_and(|(x, y)| (x - y).abs() < 2e-3),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// The elements of a drawing [`title_block_svg`] wrote, also when another program changed it.
pub fn title_block_items(text: &str) -> Result<Drawn, String> {
    let svg = read_svg(text).map_err(|_| tr("The file is not an SVG drawing").to_string())?;
    if !svg.root.contains_key(TITLE_BLOCK) {
        return Err(tr("This SVG drawing is no exported title block. Export one as SVG first, change it in a drawing program and import that file.").into());
    }
    let mut out = Drawn { items: Vec::new(), skipped: Vec::new() };
    for e in &svg.elements {
        if let SvgShape::Data { at: [x, y], .. } = e.shape {
            match e.data.get(SVG_GRAPHIC).and_then(|v| read_measures::<FormItem>(v)) {
                Some(mut item) => {
                    if (x, y) != (0.0, 0.0) {
                        item.translate(p(x, y));
                    }
                    out.items.push(item);
                }
                None => out.skipped.push(tr("Group").into()),
            }
            continue;
        }
        let items = read(e);
        if let (true, SvgShape::Image { href, .. }) = (items.is_empty(), &e.shape) {
            let name = href.rsplit('/').next().filter(|_| !href.starts_with("data:")).unwrap_or(tr("Image"));
            out.skipped.push(name.to_string());
        }
        out.items.extend(items);
    }
    if out.items.is_empty() {
        return Err(tr("The drawing has nothing in the area of the title block").into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
