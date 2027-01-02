//! Arranging the selection of a page: align items to a common edge or centre,
//! distribute them evenly, and copy them several times at a fixed distance (EPLAN's
//! multiple copy). Wire ends attached to moved items follow them.

use crate::geom::{p, P, R, GRID};
use crate::model::{ConnDef, Page, Project, Wire};
use crate::ops;
use crate::routing;
use crate::symlib::Symbols;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    /// Horizontal centres on one vertical line.
    Center,
    Right,
    Top,
    /// Vertical centres on one horizontal line.
    Middle,
    Bottom,
}

impl Align {
    pub const ALL: [Align; 6] = [Align::Left, Align::Center, Align::Right, Align::Top, Align::Middle, Align::Bottom];

    /// Code for commands (`left`, `center` …).
    pub fn code(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Top => "top",
            Align::Middle => "middle",
            Align::Bottom => "bottom",
        }
    }

    pub fn from_code(s: &str) -> Option<Align> {
        Align::ALL.into_iter().find(|a| a.code() == s.trim().to_ascii_lowercase())
    }
}

/// The items of the selection that are arranged one by one: symbols, texts, shapes,
/// dimensions, images (wires and cable definitions follow or stay; [`points`] slide).
fn items(symbols: &Symbols, page: &Page, sel: &BTreeSet<u64>) -> Vec<(u64, R)> {
    let ids = page
        .symbols
        .iter()
        .map(|s| s.id)
        .chain(page.texts.iter().map(|t| t.id))
        .chain(page.graphics().shapes().iter().map(|s| s.id))
        .chain(page.graphics().dimensions().iter().map(|d| d.id))
        .chain(page.graphics().images().iter().map(|i| i.id));
    ids.filter(|id| sel.contains(id)).filter_map(|id| ops::item_bounds(symbols, page, id).map(|b| (id, b))).collect()
}

/// The connection definition points of the selection on a straight wire, each at its place:
/// they are arranged by sliding along their wire, when nothing else of the selection is arranged
/// (beside symbols they follow their wires).
fn points(page: &Page, sel: &BTreeSet<u64>) -> Vec<(u64, R)> {
    page.conn_defs.iter().filter(|c| !c.hidden && sel.contains(&c.id) && straight_line(page, c).is_some()).map(|c| (c.id, R::from_points(c.pos, c.pos))).collect()
}

fn straight_line<'a>(page: &'a Page, c: &ConnDef) -> Option<&'a Wire> {
    page.wires.iter().find(|w| w.id == c.line && w.bend.is_none() && c.lies_on(w))
}

/// Slides the point `id` along its wire until its x (or y) has changed by that of `d`; it stays
/// where its wire does not reach that place. Returns whether it moved.
fn slide(page: &mut Page, id: u64, d: P) -> bool {
    let Some(i) = page.conn_defs.iter().position(|c| c.id == id) else { return false };
    let Some(w) = straight_line(page, &page.conn_defs[i]) else { return false };
    let (at, along) = (page.conn_defs[i].pos, w.b - w.a);
    let share = if d.x.abs() > 1e-4 { (at.x + d.x - w.a.x) / along.x } else { (at.y + d.y - w.a.y) / along.y };
    // Not a number or infinite where the wire runs across the direction.
    if !(0.0..=1.0).contains(&share) {
        return false;
    }
    let pos = w.at_share(share);
    let c = &mut page.conn_defs[i];
    (c.pos, c.t) = (pos, share);
    true
}

/// Moves one item by `d` (snapped so symbols stay on the grid), its attached wire
/// ends with it.
fn shift(symbols: &Symbols, page: &mut Page, id: u64, d: P) {
    let one: BTreeSet<u64> = [id].into_iter().collect();
    let d = if page.symbols.iter().any(|s| s.id == id) { d.snap(GRID) } else { d };
    if d.x.abs() < 1e-4 && d.y.abs() < 1e-4 {
        return;
    }
    let attached = ops::attached_wire_ends(symbols, page, &one);
    ops::translate(page, &one, &attached, d);
}

/// Aligns the selected items to the outermost edge (or the common centre) of the
/// selection; attached wires stay square. Returns how many items moved.
pub fn align(prj: &mut Project, page: usize, sel: &BTreeSet<u64>, how: Align) -> usize {
    let before = routing::Before::of(&prj.pages[page], sel);
    let moved = align_items(&prj.symbol_table(), &mut prj.pages[page], sel, how);
    routing::square_wires(prj, page, &before);
    crate::adoption::after_move(prj, page, sel);
    moved
}

fn align_items(symbols: &Symbols, page: &mut Page, sel: &BTreeSet<u64>, how: Align) -> usize {
    let mut list = items(symbols, page, sel);
    let slides = list.is_empty();
    if slides {
        list = points(page, sel);
    }
    if list.len() < 2 {
        return 0;
    }
    let mut all = R::nothing();
    for (_, b) in &list {
        all.union(*b);
    }
    let target = |b: &R| -> P {
        match how {
            Align::Left => p(all.min.x - b.min.x, 0.0),
            Align::Right => p(all.max.x - b.max.x, 0.0),
            Align::Center => p(all.center().x - b.center().x, 0.0),
            Align::Top => p(0.0, all.min.y - b.min.y),
            Align::Bottom => p(0.0, all.max.y - b.max.y),
            Align::Middle => p(0.0, all.center().y - b.center().y),
        }
    };
    let mut moved = 0;
    for (id, b) in list {
        let d = target(&b);
        if d.x.abs() <= 1e-4 && d.y.abs() <= 1e-4 {
            continue;
        }
        if slides {
            moved += usize::from(slide(page, id, d));
        } else {
            shift(symbols, page, id, d);
            moved += 1;
        }
    }
    moved
}

/// Distributes the selected items evenly between the first and the last one
/// (horizontally by their centres, or vertically); attached wires stay square.
/// Returns how many items moved.
pub fn distribute(prj: &mut Project, page: usize, sel: &BTreeSet<u64>, horizontal: bool) -> usize {
    let before = routing::Before::of(&prj.pages[page], sel);
    let moved = distribute_items(&prj.symbol_table(), &mut prj.pages[page], sel, horizontal);
    routing::square_wires(prj, page, &before);
    crate::adoption::after_move(prj, page, sel);
    moved
}

fn distribute_items(symbols: &Symbols, page: &mut Page, sel: &BTreeSet<u64>, horizontal: bool) -> usize {
    let mut list = items(symbols, page, sel);
    let slides = list.is_empty();
    if slides {
        list = points(page, sel);
    }
    if list.len() < 3 {
        return 0;
    }
    let c = |b: &R| if horizontal { b.center().x } else { b.center().y };
    list.sort_by(|a, b| c(&a.1).total_cmp(&c(&b.1)));
    let (first, last) = (c(&list[0].1), c(&list[list.len() - 1].1));
    let step = (last - first) / (list.len() - 1) as f32;
    let mut moved = 0;
    for (i, (id, b)) in list.iter().enumerate().skip(1).take(list.len() - 2) {
        let off = first + step * i as f32 - c(b);
        let d = if horizontal { p(off, 0.0) } else { p(0.0, off) };
        if off.abs() <= 1e-4 {
            continue;
        }
        if slides {
            moved += usize::from(slide(page, *id, d));
        } else {
            shift(symbols, page, *id, d);
            moved += 1;
        }
    }
    moved
}

/// Copies the selection `count` times, each copy `offset` further than the one
/// before (devices get the tags the project chooses for pasting, terminals and plug pins
/// new numbers). Returns the ids of all new items.
pub fn multiple_copy(prj: &mut Project, page_i: usize, sel: &BTreeSet<u64>, count: usize, offset: P) -> BTreeSet<u64> {
    let tags = prj.device_tags.paste_rule();
    copy_to(prj, page_i, sel, page_i, count, offset, tags)
}

/// [`multiple_copy`] onto the page `to`, with the tags of the devices there already as `tags` says.
pub fn copy_to(prj: &mut Project, page_i: usize, sel: &BTreeSet<u64>, to: usize, count: usize, offset: P, tags: impl Into<ops::PasteRule>) -> BTreeSet<u64> {
    let tags = tags.into();
    let clip = ops::copy_with_data(prj, page_i, sel);
    let b = clip.bounds();
    if !b.is_valid() {
        return BTreeSet::new();
    }
    let mut out = BTreeSet::new();
    for k in 1..=count {
        out.extend(ops::paste_as(prj, to, &clip, b.min + offset * k as f32, tags).items);
    }
    out
}

/// A typed point: `x y` or `x, y` (absolute, mm), `@dx dy` relative to `last`; with
/// `length<angle` (degrees, counter-clockwise from the right) the point lies that far
/// from `last` (`@50<30`) or from the origin (`50<30`). `nan` and `inf` give no point.
pub fn parse_point(text: &str, last: Option<P>) -> Option<P> {
    let t = text.trim();
    let (relative, t) = match t.strip_prefix('@') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let q = if let Some((len, angle)) = t.split_once('<') {
        let len: f32 = len.trim().replace(',', ".").parse().ok()?;
        let angle = angle.trim().replace(',', ".").parse::<f32>().ok()?.to_radians();
        let d = p(len * angle.cos(), -len * angle.sin());
        if relative { last? + d } else { d }
    } else {
        let nums: Vec<f32> = t.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|s| !s.is_empty()).map(|s| s.replace(',', ".").parse::<f32>()).collect::<Result<_, _>>().ok()?;
        let [x, y] = nums[..] else { return None };
        if relative { last? + p(x, y) } else { p(x, y) }
    };
    (q.x.is_finite() && q.y.is_finite()).then_some(q)
}

#[cfg(test)]
mod tests;
