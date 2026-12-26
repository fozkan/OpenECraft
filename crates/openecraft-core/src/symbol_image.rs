//! Symbols drawn from a picture: a PNG or JPEG image, or the lines, shapes and texts of
//! an SVG drawing, sized in millimetres, with named connection points over it. The top
//! left corner of the picture is the insertion point; y runs downwards.

use crate::geom::{p, GRID};
use crate::model::document::Document;
use crate::symbols::{Anchor, Prim};
use crate::symlib::{self, UserPin, UserSymbol};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::{parse_svg_with, Prim2d};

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
            let drawing = parse_svg_with(text.trim_start_matches('\u{feff}'), dark).map_err(|_| not_a_picture())?;
            if drawing.width <= 0.0 || drawing.height <= 0.0 {
                return Err(not_a_picture());
            }
            let sx = width / drawing.width;
            let sy = height.map_or(sx, |h| h / drawing.height);
            drawing.prims.iter().map(|g| vector(g, sx, sy)).collect()
        }
    };
    let name = if name.trim().is_empty() { file } else { name.trim() };
    Ok(UserSymbol { key: symlib::new_key(symbols, name), name: name.to_string(), prims, pins, ..Default::default() })
}

/// Whether an SVG paint is black or nearly so: a symbol fills its shapes with the ink of
/// its lines, so lighter fills (the body of a board) become outlines.
fn dark(paint: &str) -> bool {
    let rgb: Option<Vec<f32>> = if let Some(hex) = paint.strip_prefix('#') {
        let digits = |i: usize, n: usize| hex.get(i..i + n).and_then(|d| u8::from_str_radix(d, 16).ok());
        match hex.len() {
            3 | 4 => (0..3).map(|i| digits(i, 1).map(|v| f32::from(v) * 17.0)).collect(),
            6 | 8 => (0..3).map(|i| digits(2 * i, 2).map(f32::from)).collect(),
            _ => None,
        }
    } else if let Some(args) = paint.strip_prefix("rgb(").or_else(|| paint.strip_prefix("rgba(")) {
        let channel = |v: &str| match v.strip_suffix('%') {
            Some(percent) => percent.parse::<f32>().ok().map(|v| v * 2.55),
            None => v.parse::<f32>().ok(),
        };
        let v: Option<Vec<f32>> = args.trim_end_matches(')').split([',', ' ', '/']).filter(|v| !v.is_empty()).take(3).map(channel).collect();
        v.filter(|v| v.len() == 3)
    } else {
        return matches!(paint, "black" | "currentcolor");
    };
    rgb.is_some_and(|c| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] < 64.0)
}

/// An element of an SVG drawing as a symbol element, stretched by `sx` and `sy`.
fn vector(g: &Prim2d, sx: f32, sy: f32) -> Prim {
    let at = |q: [f32; 2]| p(q[0] * sx, q[1] * sy);
    let scale = (sx * sy).sqrt();
    match g {
        Prim2d::Line { a, b } => Prim::Line { a: at(*a), b: at(*b), dashed: false, color: None, width: 0.0 },
        Prim2d::Rect { min, max, fill } => {
            Prim::Poly { pts: [*min, [max[0], min[1]], *max, [min[0], max[1]]].map(at).to_vec(), closed: true, fill: *fill, color: None, width: 0.0, dashed: false, paint: Default::default() }
        }
        // Stretched unevenly a circle is an ellipse.
        Prim2d::Circle { c, r, fill } if (sx - sy).abs() > 1e-4 * sx.max(sy) => {
            let pts = (0..24)
                .map(|i| {
                    let t = i as f32 / 24.0 * std::f32::consts::TAU;
                    at([c[0] + r * t.cos(), c[1] + r * t.sin()])
                })
                .collect();
            Prim::Poly { pts, closed: true, fill: *fill, color: None, width: 0.0, dashed: false, paint: Default::default() }
        }
        Prim2d::Circle { c, r, fill } => Prim::Circle { c: at(*c), r: r * scale, fill: *fill, color: None, width: 0.0, dashed: false, paint: Default::default() },
        Prim2d::Polyline { pts, closed, fill } => Prim::Poly { pts: pts.iter().map(|q| at(*q)).collect(), closed: *closed, fill: *fill, color: None, width: 0.0, dashed: false, paint: Default::default() },
        Prim2d::Text { pos, text, size } => Prim::Text { pos: at(*pos), text: text.clone(), size: size * scale, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 },
    }
}

#[cfg(test)]
mod tests;
