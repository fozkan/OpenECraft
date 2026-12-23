//! Where and how the placed properties of a symbol are drawn: the lines of each text
//! with their anchor points, the text box, and the docking of texts to each other.
//! Drawing ([`crate::render`]) and picking ([`crate::render::prop_bounds`]) share it.

use super::*;
use crate::frame;
use crate::geom::R;
use crate::graphics::Look;
use crate::symbols::{Anchor, SymbolDef};
use crate::text::{est_width, rotate, TextStyle};
use std::collections::HashMap;

/// Half the height of a line in text heights (a line is 1.4 high).
const HALF_LINE: f32 = 0.7;
/// Margin of a text box in text heights.
const MARGIN: f32 = 0.25;
/// Narrowest empty text, in letters, so that it can be picked.
const EMPTY_LETTERS: f32 = 3.0;

/// A placed property laid out.
#[derive(Clone, Debug)]
pub struct Placed {
    /// Index in [`SymbolInst::props`].
    pub index: usize,
    /// The text is drawn: not hidden and not empty.
    pub visible: bool,
    /// Anchor point of every line with its text (page millimetres).
    pub lines: Vec<(P, String)>,
    /// Style of every line; the size is the one after shrinking.
    pub style: TextStyle,
    /// Anchor point of the text.
    pub anchor: P,
    /// Corners of the text box (the text, with a margin where it has a frame or a fill).
    pub corners: [P; 4],
    /// Axis-aligned area of the text box.
    pub bounds: R,
}

/// A text laid out relative to its anchor point.
struct Local {
    lines: Vec<(P, String)>,
    size: f32,
    corners: [P; 4],
    rel: R,
    visible: bool,
}

fn line_spacing(pp: &PlacedProp) -> f32 {
    Some(pp.format.line_spacing).filter(|v| (0.1..=10.0).contains(v)).unwrap_or(LINE_SPACING)
}

fn block_height(lines: usize, size: f32, spacing: f32) -> f32 {
    lines.saturating_sub(1) as f32 * spacing * size + 2.0 * HALF_LINE * size
}

/// The lines of a text wrapped at `width` mm (0 = not wrapped); words wider than that
/// are divided with a hyphen where `hyphen` is set.
pub fn wrap(text: &str, size: f32, factor: f32, width: f32, hyphen: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let limit = width / factor;
    for line in text.lines() {
        if width <= 0.0 || est_width(line, size) <= limit {
            out.push(line.to_string());
            continue;
        }
        let mut cur = String::new();
        for word in line.split(' ') {
            let mut word = word.to_string();
            if hyphen && est_width(&word, size) > limit {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                let per = ((limit / (size * crate::text::LETTER)).floor() as usize).max(2);
                while est_width(&word, size) > limit && word.chars().count() > per {
                    let head: String = word.chars().take(per - 1).collect();
                    out.push(format!("{head}-"));
                    word = word.chars().skip(per - 1).collect();
                }
                cur = word;
                continue;
            }
            let longer = if cur.is_empty() { word.clone() } else { format!("{cur} {word}") };
            if cur.is_empty() || est_width(&longer, size) <= limit {
                cur = longer;
            } else {
                out.push(std::mem::replace(&mut cur, word));
            }
        }
        out.push(cur);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// A text laid out around its anchor point (before it is moved there).
fn local(pp: &PlacedProp, own_size: f32, shown: &str) -> Local {
    let factor = pp.text.factor();
    let spacing = line_spacing(pp);
    let fit = &pp.fit;
    let text = if fit.join_lines { shown.replace(['\r', '\n'], " ") } else { shown.to_string() };
    let mut size = own_size;
    let mut lines;
    if fit.shrink && (fit.width > 0.0 || fit.height > 0.0) {
        lines = wrap(&text, size, factor, 0.0, false);
        let width = lines.iter().map(|l| est_width(l, size) * factor).fold(0.0, f32::max);
        let height = block_height(lines.len(), size, spacing);
        let mut k = 1.0f32;
        if fit.width > 0.0 && width > fit.width {
            k = k.min(fit.width / width);
        }
        if fit.height > 0.0 && height > fit.height {
            k = k.min(fit.height / height);
        }
        size *= k;
    } else {
        lines = wrap(&text, size, factor, fit.width.max(0.0), !fit.no_hyphen);
        if fit.height > 0.0 {
            let n = ((fit.height - 2.0 * HALF_LINE * size) / (spacing * size)).floor() + 1.0;
            lines.truncate(n.max(1.0) as usize);
        }
    }
    let empty = shown.is_empty();
    let n = lines.len();
    let pitch = spacing * size;
    let text_w = lines.iter().map(|l| est_width(l, size) * factor).fold(0.0, f32::max);
    let text_w = if empty { size * crate::text::LETTER * EMPTY_LETTERS } else { text_w };
    let w = if fit.width > 0.0 { fit.width } else { text_w };
    let h = if fit.height > 0.0 { fit.height } else { block_height(n, size, spacing) };
    let top = match pp.format.valign {
        PropVAlign::Top => 0.0,
        PropVAlign::Middle => -h / 2.0,
        PropVAlign::Baseline => -(HALF_LINE + crate::draw::baseline(crate::model::VAnchor::Middle)) * size,
        PropVAlign::Bottom => -h,
    };
    let y0 = top + HALF_LINE * size;
    let (x0, x1) = match pp.anchor {
        Anchor::Left => (0.0, w),
        Anchor::Center => (-w / 2.0, w / 2.0),
        Anchor::Right => (-w, 0.0),
    };
    let pad = if (pp.text_box.frame || pp.text_box.fill) && pp.text_box.size == PropBoxSize::Project { MARGIN * size } else { 0.0 };
    let angle = pp.format.angle;
    let corners = [p(x0 - pad, top - pad), p(x1 + pad, top - pad), p(x1 + pad, top + h + pad), p(x0 - pad, top + h + pad)].map(|q| rotate(q, angle));
    let mut rel = R::nothing();
    for c in corners {
        rel.extend(c);
    }
    let lines = lines.into_iter().enumerate().map(|(i, l)| (rotate(p(0.0, y0 + i as f32 * pitch), angle), l)).collect();
    Local { lines, size, corners, rel, visible: !pp.text.hidden && !empty }
}

fn shifted(r: R, by: P) -> R {
    R { min: r.min + by, max: r.max + by }
}

struct Ctx<'a> {
    s: &'a SymbolInst,
    locals: Vec<Option<Local>>,
    at: Vec<Option<P>>,
    state: Vec<u8>,
    /// The last text docked per target and side, and how many there are.
    tails: HashMap<(usize, DockSide), (usize, usize)>,
    base: Vec<P>,
    column: Option<f32>,
    row: Option<f32>,
}

impl Ctx<'_> {
    fn world(&self, i: usize) -> R {
        shifted(self.locals[i].as_ref().map_or(R::nothing(), |l| l.rel), self.at[i].unwrap_or_default())
    }

    /// The anchor point of a text that is not docked.
    fn free(&self, i: usize) -> P {
        let pp = &self.s.props[i];
        let mut q = self.base[i] + pp.offset;
        if let (true, Some(centre)) = (pp.position.x_from_column, self.column) {
            q.x = centre + pp.offset.x;
        }
        if let (true, Some(centre)) = (pp.position.y_from_row, self.row) {
            q.y = centre + pp.offset.y;
        }
        q
    }

    /// Moves a docked text on along its side until it overlaps no other docked text
    /// (nor its target), whatever they are docked to.
    fn clear_of_docked(&self, i: usize, t: usize, side: DockSide, mut at: P, gap: f32) -> P {
        let rel = self.locals[i].as_ref().map_or(R::nothing(), |l| l.rel);
        let others: Vec<R> = (0..self.s.props.len())
            .filter(|&j| j != i && self.at[j].is_some() && self.locals[j].as_ref().is_some_and(|l| l.visible))
            .filter(|&j| j == t || self.s.props[j].position.dock.is_some())
            .map(|j| self.world(j))
            .collect();
        let eps = 1e-3;
        for _ in 0..=others.len() {
            let me = shifted(rel, at);
            let Some(o) = others.iter().find(|o| me.min.x < o.max.x - eps && me.max.x > o.min.x + eps && me.min.y < o.max.y - eps && me.max.y > o.min.y + eps) else {
                break;
            };
            at = match side {
                DockSide::Below => p(at.x, o.max.y + gap - rel.min.y),
                DockSide::Above => p(at.x, o.min.y - gap - rel.max.y),
                DockSide::Left => p(o.min.x - gap - rel.max.x, at.y),
                DockSide::Right => p(o.max.x + gap - rel.min.x, at.y),
            };
        }
        at
    }

    fn resolve(&mut self, i: usize) {
        if self.state[i] != 0 || self.locals[i].is_none() {
            return;
        }
        self.state[i] = 1;
        let s = self.s;
        let pp = &s.props[i];
        let target = pp.position.dock.as_ref().and_then(|d| {
            let t = s.props.iter().enumerate().position(|(j, q)| j != i && q.key == d.to && self.locals[j].is_some())?;
            (self.state[t] != 1).then_some((t, d.side))
        });
        let q = match target {
            None => self.free(i),
            Some((t, side)) => {
                self.resolve(t);
                let (last, count) = self.tails.get(&(t, side)).copied().unwrap_or((t, 0));
                let n = count + 1;
                let tb = self.world(last);
                let root = self.world(t);
                let rel = self.locals[i].as_ref().map_or(R::nothing(), |l| l.rel);
                let gap = Some(pp.format.dock_gap).filter(|g| *g >= 0.0).unwrap_or(DOCK_GAP);
                let centred = n <= s.props[t].position.centring as usize;
                let h_align = if centred { Anchor::Center } else { pp.anchor };
                let v_align = if centred { PropVAlign::Middle } else { pp.format.valign };
                let x_across = match h_align {
                    Anchor::Left => root.min.x - rel.min.x,
                    Anchor::Center => root.center().x - rel.center().x,
                    Anchor::Right => root.max.x - rel.max.x,
                };
                let y_across = match v_align {
                    PropVAlign::Top => root.min.y - rel.min.y,
                    PropVAlign::Bottom => root.max.y - rel.max.y,
                    _ => root.center().y - rel.center().y,
                };
                self.tails.insert((t, side), (i, n));
                let docked = match side {
                    DockSide::Below => p(x_across, tb.max.y + gap - rel.min.y),
                    DockSide::Above => p(x_across, tb.min.y - gap - rel.max.y),
                    DockSide::Left => p(tb.min.x - gap - rel.max.x, y_across),
                    DockSide::Right => p(tb.max.x + gap - rel.min.x, y_across),
                };
                self.clear_of_docked(i, t, side, docked, gap) + pp.offset
            }
        };
        self.at[i] = Some(q);
        self.state[i] = 2;
    }
}

/// The placed properties of a symbol laid out: one entry per property in the order of
/// [`SymbolInst::props`] (the cross reference property, which draws its own lines, has
/// none). `def` is the symbol's drawing (for base points and the leader line).
pub fn layout(prj: &Project, page_i: usize, s: &SymbolInst, def: Option<&SymbolDef>) -> Vec<Option<Placed>> {
    let locals: Vec<Option<Local>> =
        s.props.iter().map(|pp| (pp.key != crate::properties::CROSS_REFERENCES).then(|| local(pp, Look::of(prj, &pp.text.layer).text_size(pp.size), &text(prj, page_i, s, pp)))).collect();
    let frame = s.props.iter().any(|pp| pp.position.x_from_column || pp.position.y_from_row).then(|| frame::of_page(prj, page_i));
    let column = frame.as_ref().map(|f| f.column_centre(f.column_index(s.pos)));
    let row = frame.as_ref().map(|f| f.row_centre(f.row_index(s.pos)));
    let base = s
        .props
        .iter()
        .map(|pp| match (pp.position.base, def) {
            (PropBase::Centre, Some(d)) => s.bounds(d).center(),
            (PropBase::Pin(k), Some(d)) if k < d.pins.len() => d.pin_world(k, s.pos, s.rot, s.mirror),
            _ => s.pos,
        })
        .collect();
    let n = s.props.len();
    let mut ctx = Ctx { s, locals, at: vec![None; n], state: vec![0; n], tails: HashMap::new(), base, column, row };
    for i in 0..n {
        ctx.resolve(i);
    }
    (0..n)
        .map(|i| {
            let l = ctx.locals[i].take()?;
            let q = ctx.at[i]?;
            let pp = &s.props[i];
            let style = TextStyle {
                size: l.size,
                h: pp.anchor,
                v: VAnchor::Middle,
                angle: pp.format.angle,
                bold: pp.text.bold,
                italic: pp.text.italic,
                underline: pp.text.underline,
                width: pp.text.factor(),
                font: pp.text.font,
            };
            // The size is that of the layer already, shrunk to fit.
            let style = TextStyle { size: l.size, ..Look::of(prj, &pp.text.layer).text_style(style) };
            Some(Placed {
                index: i,
                visible: l.visible,
                lines: l.lines.into_iter().map(|(o, t)| (q + o, t)).collect(),
                style,
                anchor: q,
                corners: l.corners.map(|c| q + c),
                bounds: shifted(l.rel, q),
            })
        })
        .collect()
}

/// The leader line of a text: from the nearest point of the symbol to the nearest point
/// of the text box; None where they touch.
pub fn leader(symbol: R, text: &Placed) -> Option<(P, P)> {
    let near = |r: &R, to: P| p(to.x.clamp(r.min.x, r.max.x), to.y.clamp(r.min.y, r.max.y));
    let a = near(&symbol, text.bounds.center());
    let b = near(&text.bounds, a);
    (b.dist(a) > 0.05).then_some((a, b))
}
