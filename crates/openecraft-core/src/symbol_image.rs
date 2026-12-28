//! Symbols drawn from a picture: a PNG or JPEG image, or the lines, shapes and texts of
//! an SVG drawing, sized in millimetres, with named connection points over it. The top
//! left corner of the picture is the insertion point; y runs downwards.

use crate::geom::{p, GRID, P};
use crate::model::document::Document;
use crate::symbol_svg;
use crate::symbols::Prim;
use crate::symlib::{self, UserPin, UserSymbol};
use openecraft_i18n::{tr, tr_fmt};

/// Width of a symbol made from a picture in the symbol editor, in mm.
pub const WIDTH: f32 = 40.0;

/// The largest picture file a symbol is made of (4 MiB): its picture is kept in the
/// project.
pub const MAX_BYTES: usize = 4 << 20;

/// Connection points written as `name:x,y`, separated by semicolons (mm from the top
/// left corner of the picture, y downwards): named, each name once, on the grid and
/// each on a point of its own, so that wires reach them and connections find them.
pub fn parse_pins(text: &str) -> Result<Vec<UserPin>, String> {
    let pins = text
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let bad = || tr_fmt!("Not a connection point: {}", s);
            let (name, at) = s.rsplit_once(':').ok_or_else(bad)?;
            let (x, y) = at.split_once(',').ok_or_else(bad)?;
            let number = |v: &str| v.trim().parse::<f32>().ok().filter(|n| n.is_finite());
            let pos = p(number(x).ok_or_else(bad)?, number(y).ok_or_else(bad)?);
            if name.trim().is_empty() {
                return Err(tr_fmt!("The connection point at {} has no name.", at.trim()));
            }
            Ok(UserPin { pos, label: name.trim().to_string(), internal: false, ..Default::default() })
        })
        .collect::<Result<Vec<_>, String>>()?;
    for (i, a) in pins.iter().enumerate() {
        if a.pos.x % GRID != 0.0 || a.pos.y % GRID != 0.0 {
            return Err(tr_fmt!("Connection point {} is not on the {} mm grid.", a.label, GRID));
        }
        if pins[..i].iter().any(|b| b.label == a.label) {
            return Err(tr_fmt!("Two connection points are named {}.", a.label));
        }
        if pins[..i].iter().any(|b| b.pos.same(a.pos)) {
            return Err(tr_fmt!("Connection point {} lies on another one.", a.label));
        }
    }
    Ok(pins)
}

/// A user symbol `name` showing the picture `file` (PNG, JPEG or SVG by its content)
/// `width` mm wide and `height` mm high (by default the picture's aspect ratio), with
/// the connection points `pins`; its key is new among `symbols`.
pub fn symbol(symbols: &[UserSymbol], name: &str, file: &str, bytes: &[u8], width: f32, height: Option<f32>, pins: Vec<UserPin>) -> Result<UserSymbol, String> {
    if !(width > 0.0 && height.is_none_or(|h| h > 0.0)) {
        return Err(tr("Width and height must be greater than 0").into());
    }
    if bytes.len() > MAX_BYTES {
        return Err(tr_fmt!("{} is larger than {} MiB", file, MAX_BYTES >> 20));
    }
    let not_a_picture = || tr_fmt!("{} is not a PNG, JPEG or SVG image", file);
    let prims = match crate::graphics::image_pixels(bytes) {
        Some([w, h]) if w > 0 && h > 0 => {
            let height = height.unwrap_or(width * h as f32 / w as f32);
            let corners = [p(0.0, 0.0), p(width, 0.0), p(width, height), p(0.0, height)];
            vec![Prim::Image { name: file.to_string(), data: Document::new(file, bytes).data, corners }]
        }
        _ => {
            let text = std::str::from_utf8(bytes).map_err(|_| not_a_picture())?;
            let parts = symbol_svg::symbol_parts(text.trim_start_matches('\u{feff}')).map_err(|_| not_a_picture())?;
            // The drawing of a symbol has its size and connection points.
            if !parts.settings.is_empty() {
                let mut u = UserSymbol::default();
                parts.apply_to(&mut u);
                u.pins.extend(pins);
                let name = if name.trim().is_empty() { u.name.clone() } else { name.trim().to_string() };
                return Ok(UserSymbol { key: symlib::new_key(symbols, &name), name, ..u });
            }
            let size = parts.size();
            if size.x <= 0.0 || size.y <= 0.0 {
                return Err(not_a_picture());
            }
            let sx = width / size.x;
            let sy = height.map_or(sx, |h| h / size.y);
            let mut prims = parts.prims;
            prims.iter_mut().for_each(|prim| stretch(prim, sx, sy));
            prims
        }
    };
    let name = if name.trim().is_empty() { file } else { name.trim() };
    Ok(UserSymbol { key: symlib::new_key(symbols, name), name: name.to_string(), prims, pins, ..Default::default() })
}

/// Stretches the graphics of a drawing by `sx` and `sy`; unevenly stretched a circle is an ellipse.
fn stretch(prim: &mut Prim, sx: f32, sy: f32) {
    if (sx - sy).abs() <= 1e-4 * sx.max(sy) {
        return symlib::scale(prim, sx);
    }
    let to = |q: &mut P| *q = p(q.x * sx, q.y * sy);
    let k = (sx * sy).sqrt();
    match prim {
        Prim::Line { a, b, width, .. } => {
            to(a);
            to(b);
            *width *= k;
        }
        Prim::Poly { pts, width, .. } | Prim::Path { pts, width, .. } => {
            pts.iter_mut().for_each(to);
            *width *= k;
        }
        Prim::Circle { c, r, fill, color, width, dashed, paint } => {
            let mut pts: Vec<P> = (0..24)
                .map(|i| {
                    let t = i as f32 / 24.0 * std::f32::consts::TAU;
                    p(c.x + *r * t.cos(), c.y + *r * t.sin())
                })
                .collect();
            pts.iter_mut().for_each(to);
            *prim = Prim::Poly { pts, closed: true, fill: *fill, color: *color, width: *width * k, dashed: *dashed, paint: *paint };
        }
        Prim::Text { pos, size, .. } => {
            to(pos);
            *size *= k;
        }
        Prim::Image { corners, .. } => corners.iter_mut().for_each(to),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
