//! The drawing of a symbol of an `.epr` file as it is shown for one placed symbol: the
//! records of its variant and options as primitives and connection points.

use super::file::{kind, Pen, Pt, Symbol};
use crate::geom::{p, P};
use crate::symbols::{Anchor, Prim};

/// Tenths of a millimetre to millimetres.
pub(super) fn mm(q: Pt) -> P {
    p(q.0 as f32 / 10.0, q.1 as f32 / 10.0)
}

/// Font size of a text that fills a line of this height.
const TEXT_FILL: f32 = 0.85;
/// Line segments a curve or an ellipse is drawn with.
const CURVE_STEPS: usize = 16;
const ELLIPSE_STEPS: usize = 48;

/// A connection point: its number in the file, where it is and its name.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pin {
    pub number: i32,
    pub pos: P,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Drawn {
    pub prims: Vec<Prim>,
    pub pins: Vec<Pin>,
    /// Texts that ask for a parameter of the placed symbol were shortened.
    pub parameters: bool,
    /// Records of a type that is not drawn.
    pub unknown: usize,
}

/// A text with `%("Option";a;b)` resolved for the options that are switched on and
/// `%<Name>` (a parameter of the placed symbol) taken out.
pub(super) fn resolve(text: &str, on: &dyn Fn(&str) -> bool, parameters: &mut bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && chars.get(i + 1) == Some(&'(') {
            if let Some((value, next)) = choice(&chars, i + 2, on, parameters) {
                out.push_str(&value);
                i = next;
                continue;
            }
        }
        if chars[i] == '%' && chars.get(i + 1) == Some(&'<') {
            if let Some(end) = chars[i..].iter().position(|c| *c == '>') {
                *parameters = true;
                i += end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.trim().to_string()
}

/// The part of a choice up to the next `;` or `)` on its own level, from `at`.
fn part(chars: &[char], at: usize) -> Option<(String, usize)> {
    let mut depth = 0;
    let mut i = at;
    while i < chars.len() {
        match chars[i] {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ';' | ')' if depth == 0 => return Some((chars[at..i].iter().collect(), i)),
            _ => {}
        }
        i += 1;
    }
    None
}

/// `"Option";a;b)` from `at`: the chosen text and the position behind the bracket.
fn choice(chars: &[char], at: usize, on: &dyn Fn(&str) -> bool, parameters: &mut bool) -> Option<(String, usize)> {
    let (name, i) = part(chars, at)?;
    let (yes, i) = part(chars, i + 1)?;
    let (no, i) = if chars.get(i) == Some(&';') { part(chars, i + 1)? } else { (String::new(), i) };
    if chars.get(i) != Some(&')') {
        return None;
    }
    let chosen = if on(name.trim().trim_matches('"')) { yes } else { no };
    Some((resolve(&chosen, on, parameters), i + 1))
}

fn bezier(a: P, b: P, c: P, d: P) -> Vec<P> {
    (0..=CURVE_STEPS)
        .map(|i| {
            let t = i as f32 / CURVE_STEPS as f32;
            let u = 1.0 - t;
            a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
        })
        .collect()
}

pub(super) fn ellipse(a: P, b: P) -> Vec<P> {
    let (c, r) = ((a + b) * 0.5, (b - a) * 0.5);
    (0..ELLIPSE_STEPS)
        .map(|i| {
            let (sin, cos) = (i as f32 / ELLIPSE_STEPS as f32 * std::f32::consts::TAU).sin_cos();
            p(c.x + r.x * cos, c.y + r.y * sin)
        })
        .collect()
}

pub(super) fn curve(pts: &[Pt; 4]) -> Vec<P> {
    bezier(mm(pts[0]), mm(pts[1]), mm(pts[2]), mm(pts[3]))
}

/// Width in mm, colour and whether it is dashed for a pen; none: the normal line.
pub(super) fn stroke(pens: &[Pen], pen: i32) -> (f32, Option<[u8; 3]>, bool) {
    match pens.iter().find(|q| q.number == pen) {
        Some(q) => (q.width as f32 / 10.0, Some(q.color).filter(|c| *c != [0, 0, 0]), q.style != 0),
        None => (0.0, None, (1..=3).contains(&pen)),
    }
}

fn outline(pts: Vec<P>, closed: bool, fill: bool, pens: &[Pen], pen: i32) -> Prim {
    let (width, color, dashed) = stroke(pens, pen);
    if width > 0.0 || color.is_some() || dashed {
        Prim::Path { pts, closed, fill, color, width, dashed, paint: Default::default() }
    } else {
        Prim::Poly { pts, closed, fill, color: None, width: 0.0, dashed: false, paint: Default::default() }
    }
}

pub(super) fn anchor(align: u8) -> Anchor {
    match align {
        1 => Anchor::Center,
        2 => Anchor::Right,
        _ => Anchor::Left,
    }
}

/// The drawing of `sym` for a placed symbol with this variant, these options and
/// this set of alternative texts.
pub(super) fn draw(sym: &Symbol, variant: i32, options: u32, alternative: i32, pens: &[Pen]) -> Drawn {
    let mut out = Drawn::default();
    let mut texts = sym.texts.clone();
    if alternative > 0 {
        for (number, set, text) in &sym.alternatives {
            if *set == alternative {
                if let Some(t) = usize::try_from(*number - 1).ok().and_then(|i| texts.get_mut(i)) {
                    *t = text.clone();
                }
            }
        }
    }
    let on = |name: &str| sym.options.iter().any(|(bit, n)| n == name && options & bit != 0);
    let mut parameters = false;
    let mut text = |number: i32| usize::try_from(number - 1).ok().and_then(|i| texts.get(i)).map(|t| resolve(t, &on, &mut parameters)).unwrap_or_default();
    for r in sym.records.iter().filter(|r| r.shown(variant, options)) {
        let shift = p(r.shift.0 as f32, r.shift.1 as f32) * (variant.max(0) as f32 / 10.0);
        let at = |i: usize| mm(r.pts[i]) + shift;
        match r.kind {
            kind::LINE => {
                let (width, color, dashed) = stroke(pens, r.pen);
                out.prims.push(if width > 0.0 || color.is_some() {
                    Prim::Path { pts: vec![at(0), at(1)], closed: false, fill: false, color, width, dashed, paint: Default::default() }
                } else {
                    Prim::Line { a: at(0), b: at(1), dashed, color: None, width: 0.0 }
                });
            }
            kind::CURVE => out.prims.push(outline(bezier(at(0), at(1), at(2), at(3)), false, false, pens, r.pen)),
            kind::QUAD => out.prims.push(outline(vec![at(0), at(1), at(2), at(3)], true, r.filled, pens, r.pen)),
            kind::TRIANGLE => out.prims.push(outline(vec![at(0), at(1), at(2)], true, r.filled, pens, r.pen)),
            kind::ELLIPSE => {
                let (a, b) = (at(0), at(1));
                let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
                let plain = stroke(pens, r.pen) == (0.0, None, false);
                out.prims.push(if (w - h).abs() < 0.05 && plain {
                    Prim::Circle { c: (a + b) * 0.5, r: w / 2.0, fill: r.filled, color: None, width: 0.0, dashed: false, paint: Default::default() }
                } else {
                    outline(ellipse(a, b), true, r.filled, pens, r.pen)
                });
            }
            kind::SYMBOL_TEXT => {
                let t = text(r.text);
                let (a, b) = (at(0), at(1));
                let height = (b.y - a.y).abs();
                if t.is_empty() || height <= 0.0 {
                    continue;
                }
                let lines = t.lines().count().max(1) as f32;
                let size = height * TEXT_FILL / lines;
                let align = anchor(r.align);
                // Texts stay horizontal; only those that turn with the symbol can be upright.
                if r.angle != 0 && r.turn == 2 {
                    // Written upwards from the lower end of the rectangle.
                    let pos = p(a.x.min(b.x) + height / 2.0, a.y.max(b.y));
                    out.prims.push(Prim::Text { pos, text: t, size, anchor: Anchor::Left, angle: Some(90.0), color: None, width_factor: 1.0 });
                    continue;
                }
                let x = match align {
                    Anchor::Left => a.x.min(b.x),
                    Anchor::Center => (a.x + b.x) / 2.0,
                    Anchor::Right => a.x.max(b.x),
                };
                for (i, line) in t.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
                    let pos = p(x, a.y.min(b.y) + height / lines * (i as f32 + 0.5));
                    out.prims.push(Prim::Text { pos, text: line.trim().to_string(), size, anchor: align, angle: (r.turn == 2).then_some(0.0), color: None, width_factor: 1.0 });
                }
            }
            kind::PIN => {
                if r.pts[0] != r.pts[1] {
                    out.prims.push(Prim::Line { a: at(0), b: at(1), dashed: false, color: None, width: 0.0 });
                }
                out.pins.push(Pin { number: r.pin, pos: at(0), name: text(r.text) });
            }
            // Reference point, places of the tag and the value, text fields.
            8..=10 | 14 => {}
            _ => out.unknown += 1,
        }
    }
    out.parameters = parameters;
    out
}

#[cfg(test)]
mod tests;
