//! Name and cross reference of interruption points: laid out along the conductor or
//! beside the arrow, on a side the user chose, or placed by hand.

use super::*;

/// Gap between the symbol bounds (which have a margin already) and the texts, and
/// between the two texts.
const GAP: f32 = 0.5;
const TEXT_GAP: f32 = 1.0;

/// One of the two texts of an interruption point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntrText {
    Label,
    Xref,
}

/// Size of the name: that of the symbol's label field.
pub fn label_size(def: &SymbolDef) -> f32 {
    def.prims.iter().find_map(|q| match q {
        Prim::Field { kind: FieldKind::Label, size, .. } => Some(*size),
        _ => None,
    })
    .unwrap_or(2.5)
}

/// Width of a name or cross reference as drawn (at its em size, Arial in the exports): the
/// shared estimate is too narrow for names of capitals and digits such as `L1_OUT`, and
/// the cross reference follows right after the name.
fn name_width(text: &str, size: f32) -> f32 {
    let em: f32 = text
        .chars()
        .map(|c| match c {
            '.' | ',' | ':' | ';' | '/' | '|' | '!' | '\'' | ' ' | '-' | '(' | ')' | '[' | ']' | 'i' | 'j' | 'l' | 'I' => 0.3,
            c if c as u32 >= 0x2e80 => 1.0,
            c if c.is_lowercase() => 0.56,
            _ => 0.72,
        })
        .sum();
    em * size * crate::text_height::EM
}

/// Where the name and the cross reference are drawn.
pub fn interruption_places(def: &SymbolDef, s: &SymbolInst) -> (TextPlace, TextPlace) {
    let (label, xref) = side_places(def, s, s.text_side);
    (s.label_place.unwrap_or(label), s.xref_place.unwrap_or(xref))
}

/// The connection point of an interruption point and the direction of its arrow from it.
fn arrow(def: &SymbolDef, s: &SymbolInst) -> (P, P) {
    def.arrow(s.pos, s.rot, s.mirror)
}

/// Does the arrow of the point run up or down, so that its conductor is vertical?
pub fn is_vertical_point(def: &SymbolDef, s: &SymbolInst) -> bool {
    let (_, dir) = arrow(def, s);
    def.func == Func::Interruption && dir.x.abs() <= dir.y.abs()
}

/// Both texts of a vertical point turned along its conductor by `angle` (90: reading from
/// bottom to top, 270: from top to bottom): one line right of the conductor (its wire
/// number is left of it), running back from the connection point with the name next to
/// it and the cross reference after it.
/// None for another angle or a horizontal point.
pub fn turned_places(def: &SymbolDef, s: &SymbolInst, angle: f32) -> Option<(TextPlace, TextPlace)> {
    if !is_vertical_point(def, s) || (angle != 90.0 && angle != 270.0) {
        return None;
    }
    let (pin, dir) = arrow(def, s);
    let size = label_size(def);
    Some(turned_pair(s, pin, dir, size, name_width(&s.label, size), angle))
}

fn turned_pair(s: &SymbolInst, pin: P, dir: P, size: f32, w: f32, angle: f32) -> (TextPlace, TextPlace) {
    let x = pin.x + GAP + size * 0.7;
    let gap = if w > 0.0 { w + TEXT_GAP } else { 0.0 };
    // The conductor lies above the point when the arrow runs down: the texts go up from it.
    let up = dir.y > 0.0;
    let anchor = if up == (angle == 90.0) { Anchor::Left } else { Anchor::Right };
    let place = |y: f32| TextPlace { offset: p(x, y) - s.pos, anchor, angle };
    (place(pin.y), place(if up { pin.y - gap } else { pin.y + gap }))
}

/// The places of both texts on a side, in one line: left and right of the symbol the name
/// next to it and the cross reference after it (above the conductor when it runs on
/// that side), above and below the name before and the cross reference after the
/// symbol's centre line, so that a vertical conductor runs between them.
pub fn side_places(def: &SymbolDef, s: &SymbolInst, side: TextSide) -> (TextPlace, TextPlace) {
    let b = def.world_bounds(s.pos, s.rot, s.mirror);
    let c = b.center();
    let size = label_size(def);
    let w = name_width(&s.label, size);
    let place = |q: P, anchor: Anchor| TextPlace { offset: q - s.pos, anchor, angle: 0.0 };
    let (pin, dir) = arrow(def, s);
    let side = match side {
        TextSide::Auto => {
            if dir.x.abs() > dir.y.abs() {
                // Horizontal arrows, mostly at the edge of the page: the name above the
                // conductor and the cross reference below it, running back from the
                // connection point along the conductor.
                let anchor = if dir.x > 0.0 { Anchor::Right } else { Anchor::Left };
                let (above, below) = (pin.y - GAP - size * 0.7, pin.y + GAP + SMALL_SIZE * 0.7);
                return (place(p(pin.x, above), anchor), place(p(pin.x, below), anchor));
            } else if s.text_along {
                return turned_pair(s, pin, dir, size, w, 90.0);
            } else {
                // Vertical arrows: the name beside the arrow, the cross reference below it.
                let next = c.y + (size + SMALL_SIZE) * 0.7 + GAP;
                return if s.mirror {
                    let x = b.min.x - GAP;
                    (place(p(x, c.y), Anchor::Right), place(p(x, next), Anchor::Right))
                } else {
                    let x = b.max.x + GAP;
                    (place(p(x, c.y), Anchor::Left), place(p(x, next), Anchor::Left))
                };
            }
        }
        side => side,
    };
    let gap = if w > 0.0 { w + TEXT_GAP } else { 0.0 };
    // On the side of a horizontal conductor the line goes above it.
    let beside = |conductor: bool| if conductor && dir.x.abs() > dir.y.abs() { pin.y - GAP - size * 0.7 } else { c.y };
    match side {
        TextSide::Left => {
            let (x, y) = (b.min.x - GAP, beside(dir.x > 0.0));
            (place(p(x, y), Anchor::Right), place(p(x - gap, y), Anchor::Right))
        }
        TextSide::Above | TextSide::Below => {
            let y = if side == TextSide::Above { b.min.y - GAP - size * 0.7 } else { b.max.y + GAP + size * 0.7 };
            (place(p(c.x - TEXT_GAP / 2.0, y), Anchor::Right), place(p(c.x + TEXT_GAP / 2.0, y), Anchor::Left))
        }
        _ => {
            let (x, y) = (b.max.x + GAP, beside(dir.x < 0.0));
            (place(p(x, y), Anchor::Left), place(p(x + gap, y), Anchor::Left))
        }
    }
}

/// The counterparts a cross reference names: the text of each, its page and its symbol.
pub type XrefTargets = Vec<(String, usize, u64)>;

/// The cross reference of an interruption point: its text, ink and one entry per
/// counterpart drawn ([`crate::model::CrossRefs::interruption_limit`]; the text ends with the number of the others), the text that names it, its page and its symbol (None for a point without name,
/// or whose reference property field shows the references).
pub fn interruption_xref(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, s: &SymbolInst) -> Option<(String, Ink, XrefTargets)> {
    let key = s.interruption_key();
    if references::has_field(def, s) || !idx.interruptions.contains_key(&key) || references::display(prj, s) == references::Display::Never {
        return None;
    }
    let others: Vec<Loc> = idx.interruption_targets(prj, &key, s.id);
    if others.is_empty() {
        return Some(("?".to_string(), Ink::Error, Vec::new()));
    }
    let texts = references::interruption_texts(prj, idx, page_i, s, &others);
    let shown = match prj.xref.interruption_limit as usize {
        0 => others.len(),
        limit => limit.min(others.len()),
    };
    let targets: XrefTargets = others.iter().zip(texts).take(shown).map(|(l, text)| (text, l.page, l.sym_id)).collect();
    let mut txt = targets.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(" ");
    if shown < others.len() {
        txt.push_str(&format!(" +{}", others.len() - shown));
    }
    Some((txt, Ink::CrossRef, targets))
}

/// Distance of the rows of cross references ([`crate::model::CrossRefs::interruption_columns`]).
const ROW: f32 = SMALL_SIZE * 1.5;

/// The page and the symbol a cross reference leads to, none for the number of those left out.
type Leads = Option<(usize, u64)>;

/// A cross reference in rows and columns: its text, where it is anchored and where it leads.
struct Cell<'a> {
    text: &'a str,
    at: P,
    anchor: Anchor,
    target: Leads,
}

/// The cells of the cross reference `txt` of a point whose references are drawn in rows, at the place `xref`; `None`
/// when they stand in one line. A single column is aligned as the place says, several begin below each other. The rows
/// run down from the place, or up where the conductor or the symbol is below it.
fn cells<'a>(prj: &Project, def: &SymbolDef, s: &SymbolInst, txt: &'a str, targets: &'a XrefTargets, xref: TextPlace) -> Option<Vec<Cell<'a>>> {
    let columns = prj.xref.interruption_columns as usize;
    let drawn: usize = targets.iter().map(|t| t.0.len() + 1).sum();
    let rest = txt.get(drawn..).filter(|t| !t.is_empty());
    let all: Vec<(&str, Leads)> = targets.iter().map(|(t, page, id)| (t.as_str(), Some((*page, *id)))).chain(rest.map(|t| (t, None))).collect();
    if columns == 0 || all.len() <= columns {
        return None;
    }
    let mut widths = vec![0.0f32; columns];
    for (i, (text, _)) in all.iter().enumerate() {
        widths[i % columns] = widths[i % columns].max(name_width(text, SMALL_SIZE));
    }
    let total = widths.iter().sum::<f32>() + TEXT_GAP * (columns - 1) as f32;
    let left = match xref.anchor {
        Anchor::Left => 0.0,
        Anchor::Center => -total / 2.0,
        Anchor::Right => -total,
    };
    let up = s.xref_place.is_none() && s.text_side != TextSide::Auto && xref.angle == 0.0 && s.pos.y + xref.offset.y < arrow(def, s).0.y - GAP;
    let row = if up { -ROW } else { ROW };
    let cell = |(i, (text, target)): (usize, (&'a str, Leads))| {
        let (x, anchor) = if columns == 1 { (0.0, xref.anchor) } else { (left + widths[..i % columns].iter().map(|w| w + TEXT_GAP).sum::<f32>(), Anchor::Left) };
        Cell { text, at: s.pos + xref.offset + crate::text::rotate(p(x, row * (i / columns) as f32), xref.angle), anchor, target }
    };
    Some(all.into_iter().enumerate().map(cell).collect())
}

/// The name, drawn with the symbol graphics.
pub(super) fn draw_label(d: &mut dyn Draw, def: &SymbolDef, s: &SymbolInst, ink: Ink) {
    if s.label.is_empty() {
        return;
    }
    let (label, _) = interruption_places(def, s);
    let ink = if ink == Ink::Line { Ink::Text } else { ink };
    d.field(Some("LABEL"));
    put_text(d, s.pos + label.offset, &s.label, label_size(def), label, ink);
    d.field(None);
}

/// A text at its place: turned when the place has an angle.
fn put_text(d: &mut dyn Draw, pos: P, text: &str, size: f32, place: TextPlace, ink: Ink) {
    if place.angle == 0.0 {
        d.text(pos, text, size, place.anchor, VAnchor::Middle, ink);
    } else {
        let style = TextStyle { angle: place.angle, ..TextStyle::plain(size, place.anchor, VAnchor::Middle) };
        d.styled_text(pos, text, &style, ink);
    }
}

/// The cross reference, drawn with the annotations. Every counterpart gets the link
/// of the part of the text that names it, so a multiple reference leads to all of
/// its pages, not only to the first.
pub(super) fn draw_xref(d: &mut dyn Draw, prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, s: &SymbolInst) {
    let Some((txt, ink, targets)) = interruption_xref(prj, idx, page_i, def, s) else { return };
    let (_, xref) = interruption_places(def, s);
    let q = s.pos + xref.offset;
    if let Some(cells) = cells(prj, def, s, &txt, &targets, xref) {
        for c in cells {
            let place = TextPlace { anchor: c.anchor, ..xref };
            put_text(d, c.at, c.text, SMALL_SIZE, place, ink);
            if let Some((page, id)) = c.target.filter(|_| d.links()) {
                let area = place_area(c.at, c.text, SMALL_SIZE, place);
                d.link_symbol(id);
                d.link(area.min, area.max, page);
            }
        }
        return;
    }
    put_text(d, q, &txt, SMALL_SIZE, xref, ink);
    if !d.links() {
        return;
    }
    // Not with a limit of one: the number of the others behind it leads nowhere.
    if targets.len() == 1 && targets[0].0 == txt {
        let (_, page, id) = targets[0];
        d.link_symbol(id);
        if xref.angle == 0.0 {
            link_text(d, q, &txt, SMALL_SIZE, xref.anchor, page);
        } else {
            let area = place_area(q, &txt, SMALL_SIZE, xref);
            d.link(area.min, area.max, page);
        }
        return;
    }
    let total = d.measure(&txt, &txt, SMALL_SIZE);
    let left = match xref.anchor {
        Anchor::Left => q.x,
        Anchor::Center => q.x - total / 2.0,
        Anchor::Right => q.x - total,
    };
    // Where each part begins, measured in one pass over the text: a potential has hundreds of parts.
    let mut next = 0;
    let starts: Vec<usize> = targets.iter().map(|(part, ..)| { let start = next; next += part.len() + 1; start }).collect();
    let before = d.measure_to(&txt, &starts, SMALL_SIZE);
    for ((part, page, id), before) in targets.iter().zip(before) {
        let x0 = left + before;
        let x1 = x0 + d.measure(part, &txt, SMALL_SIZE);
        let area = turned_area(q, R::from_points(p(x0, q.y - SMALL_SIZE * 0.7), p(x1, q.y + SMALL_SIZE * 0.7)), xref.angle);
        d.link_symbol(*id);
        d.link(area.min, area.max, *page);
    }
}

/// How the name or the cross reference at `place` is drawn.
pub fn interruption_text_style(def: &SymbolDef, t: IntrText, place: TextPlace) -> TextStyle {
    let size = if t == IntrText::Label { label_size(def) } else { SMALL_SIZE };
    TextStyle { angle: place.angle, ..TextStyle::plain(size, place.anchor, VAnchor::Middle) }
}

/// Areas of the name and the cross reference, to pick and drag them.
pub fn interruption_text_bounds(prj: &Project, idx: &Index, page_i: usize, def: &SymbolDef, s: &SymbolInst) -> Vec<(IntrText, R)> {
    if def.func != Func::Interruption {
        return Vec::new();
    }
    let def = crate::interruption::drawn_def(prj, def, s);
    let (label, xref) = interruption_places(def, s);
    let mut v = Vec::new();
    if !s.label.is_empty() {
        v.push((IntrText::Label, place_area(s.pos + label.offset, &s.label, label_size(def), label)));
    }
    if let Some((txt, _, targets)) = interruption_xref(prj, idx, page_i, def, s) {
        let in_rows = cells(prj, def, s, &txt, &targets, xref).and_then(|cells| {
            cells.iter().map(|c| place_area(c.at, c.text, SMALL_SIZE, TextPlace { anchor: c.anchor, ..xref })).reduce(|mut a, b| {
                a.union(b);
                a
            })
        });
        v.push((IntrText::Xref, in_rows.unwrap_or_else(|| place_area(s.pos + xref.offset, &txt, SMALL_SIZE, xref))));
    }
    v
}

fn text_area(q: P, text: &str, size: f32, anchor: Anchor) -> R {
    let w = name_width(text, size).max(size);
    let x0 = match anchor {
        Anchor::Left => q.x,
        Anchor::Center => q.x - w / 2.0,
        Anchor::Right => q.x - w,
    };
    R::from_points(p(x0, q.y - size * 0.7), p(x0 + w, q.y + size * 0.7))
}

/// The area of a text at its place: that of the unturned text, turned about its anchor.
fn place_area(q: P, text: &str, size: f32, place: TextPlace) -> R {
    turned_area(q, text_area(q, text, size, place.anchor), place.angle)
}

/// An area of the unturned text, turned about the anchor `q` by `angle`.
fn turned_area(q: P, r: R, angle: f32) -> R {
    if angle == 0.0 {
        return r;
    }
    let turn = |c: P| q + crate::text::rotate(c - q, angle);
    let mut area = R::from_points(turn(r.min), turn(r.max));
    area.extend(turn(p(r.max.x, r.min.y)));
    area.extend(turn(p(r.min.x, r.max.y)));
    area
}

#[cfg(test)]
mod tests;
