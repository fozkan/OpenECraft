//! Freely drawn device boxes (in the spirit of EPLAN's device boxes) and the device
//! connection points placed on them. A box is a symbol [`DEVICE_BOX`] whose outline is
//! [`SymbolInst::size`], or [`SymbolInst::outline`] for one that is no rectangle; a connection point is a symbol with [`Func::Connection`] and
//! one connection point. A point belongs to the device of its tag: placed on a box it
//! takes the box's tag, and the points of a box (its device, on its outline or inside)
//! move, turn, copy and delete with it. Different points are different connections.
//!
//! A box with the tag of a device placed elsewhere can continue that device
//! ([`DeviceBoxRole`]): an extension adds connection points to it, a pin view shows
//! connection points it already has. A point on a view is electrically the connection
//! point of the same designation and is not listed as a connection of its own.

use openecraft_i18n::{tr, tr_fmt};
use crate::geom::{dist_to_segment, p, P, R, GRID};
use crate::model::region::{self, Fault};
use crate::model::{DeviceBoxRole, Page, Project, SymbolInst};
use crate::ops;
use crate::symbols::{Func, DEVICE_BOX, DEVICE_POINT};
use std::collections::BTreeSet;

/// Points closer than this lie on the outline.
const TOUCH: f32 = 0.01;

pub fn is_box(s: &SymbolInst) -> bool {
    s.sym == DEVICE_BOX
}

/// A device connection point (built-in or a user symbol with that function).
pub fn is_point(prj: &Project, s: &SymbolInst) -> bool {
    s.sym == DEVICE_POINT || (!s.is_shield_point() && prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Connection))
}

/// The extent of a box on its page: its outline, unless it has corners of its own ([`corners`]).
pub fn rect(prj: &Project, s: &SymbolInst) -> Option<R> {
    prj.symbol(&s.sym).map(|d| s.bounds(&d))
}

/// The corners of the outline of a box on its page, in drawing order.
pub fn corners(prj: &Project, s: &SymbolInst) -> Option<Vec<P>> {
    s.page_outline().or_else(|| rect(prj, s).map(rectangle))
}

/// The corners of `r`, clockwise from the top left one.
fn rectangle(r: R) -> Vec<P> {
    vec![r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)]
}

/// The edges of a closed outline.
fn edges(outline: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    (0..outline.len()).map(|i| (outline[i], outline[(i + 1) % outline.len()]))
}

/// Does `q` lie on the outline (within `tol`)?
pub fn outline_hit(outline: &[P], q: P, tol: f32) -> bool {
    edges(outline).any(|(a, b)| dist_to_segment(q, a, b) <= tol)
}

/// Does `q` lie on the outline of the box `s` or inside it?
pub fn holds(prj: &Project, s: &SymbolInst, q: P) -> bool {
    rect(prj, s).is_some_and(|r| r.expand(TOUCH).contains(q)) && s.page_outline().is_none_or(|o| region::contains(&o, q))
}

/// The box at `q` (on its outline or inside); the smallest one where boxes nest.
pub fn box_at<'a>(prj: &Project, page: &'a Page, q: P) -> Option<&'a SymbolInst> {
    page.symbols
        .iter()
        .filter(|s| is_box(s))
        .filter(|s| holds(prj, s, q))
        .filter_map(|s| corners(prj, s).map(|o| (region::area(&o), s)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, s)| s)
}

/// The connection points of a box: the device connection points of its device on the
/// page that lie on its outline or inside.
pub fn points_of(prj: &Project, page: &Page, box_id: u64) -> Vec<u64> {
    let Some(b) = page.symbols.iter().find(|s| s.id == box_id && is_box(s)) else { return Vec::new() };
    if b.tag.is_empty() {
        return Vec::new();
    }
    page.symbols.iter().filter(|s| s.tag == b.tag && is_point(prj, s) && holds(prj, b, s.pos)).map(|s| s.id).collect()
}

/// The selection with the connection points of the boxes in it (move, turn, copy and
/// delete take a box with its points).
pub fn with_points(prj: &Project, page_i: usize, sel: &BTreeSet<u64>) -> BTreeSet<u64> {
    let page = &prj.pages[page_i];
    let mut all = sel.clone();
    for s in page.symbols.iter().filter(|s| sel.contains(&s.id) && is_box(s)) {
        all.extend(points_of(prj, page, s.id));
    }
    all
}

/// Is the point on (or inside) a box of its own device? Its tag is not shown then:
/// the box shows it.
pub fn on_own_box(prj: &Project, page: &Page, s: &SymbolInst) -> bool {
    !s.tag.is_empty()
        && page.symbols.iter().any(|b| is_box(b) && b.tag == s.tag && holds(prj, b, s.pos))
}

/// The pin views on a page.
fn views(page: &Page) -> Vec<&SymbolInst> {
    page.symbols.iter().filter(|s| is_box(s) && s.box_role == DeviceBoxRole::View && !s.tag.is_empty()).collect()
}

fn on_view(prj: &Project, views: &[&SymbolInst], s: &SymbolInst) -> bool {
    views.iter().any(|b| b.tag == s.tag && holds(prj, b, s.pos))
}

/// Is the connection point on a pin view of its device?
pub fn is_view_point(prj: &Project, page: &Page, s: &SymbolInst) -> bool {
    is_point(prj, s) && on_view(prj, &views(page), s)
}

/// Does the symbol continue a device placed elsewhere: a box with a role, or a
/// connection point on one?
pub fn continues_device(prj: &Project, page: &Page, s: &SymbolInst) -> bool {
    !s.box_role.is_device()
        || (is_point(prj, s) && page.symbols.iter().any(|b| is_box(b) && !b.box_role.is_device() && b.tag == s.tag && holds(prj, b, s.pos)))
}

/// Do the designations of this function name connection points of its device?
pub fn names_device_pins(func: Func) -> bool {
    matches!(func, Func::Main { .. } | Func::Aux(_) | Func::Auxiliary | Func::Connection)
}

/// The connection points a device has, in the order of the pages: those of its
/// functions and device connection points, without what pin views show again.
pub fn device_pins(prj: &Project, tag: &str) -> Vec<String> {
    let mut pins: Vec<String> = Vec::new();
    for page in prj.pages.iter().filter(|pg| prj.analysed(pg)) {
        let views = views(page);
        for s in page.symbols.iter().filter(|s| s.tag == tag && !(is_point(prj, s) && on_view(prj, &views, s))) {
            if !prj.symbol(&s.sym).is_some_and(|d| names_device_pins(s.func(&d))) {
                continue;
            }
            for d in s.pins.iter().filter(|d| !d.is_empty()) {
                if !pins.contains(d) {
                    pins.push(d.clone());
                }
            }
        }
    }
    pins
}

/// Increments the number a designation ends with (`13` → `14`, `X9` → `X10`,
/// `1.9` → `1.10`); None when it ends without one.
pub fn increment(designation: &str) -> Option<String> {
    let digits = designation.chars().rev().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let (head, num) = designation.split_at(designation.len() - digits);
    let n: u64 = num.parse().ok()?;
    Some(format!("{head}{}", n + 1))
}

/// Designation of the next connection point of a device: one more than the highest
/// number a designation of its points ends with (`1` for the first one).
pub fn next_designation(prj: &Project, tag: &str) -> String {
    let mut best: Option<(u64, String)> = None;
    for page in &prj.pages {
        let views = views(page);
        for s in page.symbols.iter().filter(|s| s.tag == tag && is_point(prj, s) && !on_view(prj, &views, s)) {
            let Some(d) = s.pins.first() else { continue };
            let digits = d.chars().rev().take_while(char::is_ascii_digit).count();
            let Ok(n) = d[d.len() - digits..].parse::<u64>() else { continue };
            if best.as_ref().is_none_or(|(b, _)| n > *b) {
                best = Some((n, d.clone()));
            }
        }
    }
    best.and_then(|(_, d)| increment(&d)).unwrap_or_else(|| "1".into())
}

/// Designation of a new connection point at `q`: on a pin view the first connection
/// point of the device it does not show yet, else the next number.
pub fn designation_at(prj: &Project, page_i: usize, q: P, tag: &str) -> String {
    let page = &prj.pages[page_i];
    match box_at(prj, page, q).filter(|b| b.box_role == DeviceBoxRole::View && b.tag == tag) {
        Some(b) => {
            let shown = shown_pins(prj, page, b.id);
            device_pins(prj, tag).into_iter().find(|d| !shown.contains(d)).unwrap_or_default()
        }
        None => next_designation(prj, tag),
    }
}

/// The designations of the connection points on a box.
pub fn shown_pins(prj: &Project, page: &Page, box_id: u64) -> Vec<String> {
    let points = points_of(prj, page, box_id);
    page.symbols.iter().filter(|s| points.contains(&s.id)).filter_map(|s| s.pins.first().cloned()).collect()
}

/// The direction an edge of an outline faces, away from the inside (quarter turns clockwise from
/// upwards); a slanted one faces up or down unless it is steeper than 45 degrees.
fn facing(outline: &[P], (a, b): (P, P)) -> u8 {
    let turn: f32 = edges(outline).map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    let d = (b - a) * turn.signum();
    match (d.x.abs() >= d.y.abs(), d.x > 0.0, d.y > 0.0) {
        (true, true, _) => 0,
        (true, false, _) => 2,
        (false, _, true) => 1,
        (false, _, false) => 3,
    }
}

/// The direction a connection point at `q` on the outline of a box leads away from it
/// (quarter turns clockwise from upwards: top edge 0, right 1, bottom 2, left 3);
/// None off the outline (corners count to the edges that face up or down).
pub fn direction_at(prj: &Project, page: &Page, q: P) -> Option<u8> {
    let outline = corners(prj, box_at(prj, page, q)?)?;
    edges(&outline).filter(|(a, b)| dist_to_segment(q, *a, *b) < TOUCH).map(|e| facing(&outline, e)).min_by_key(|d| d % 2)
}

/// The tag a new connection point at `q` takes: the device of the box there.
pub fn tag_at(prj: &Project, page_i: usize, q: P) -> Option<String> {
    box_at(prj, &prj.pages[page_i], q).map(|b| b.tag.clone()).filter(|t| !t.is_empty())
}

/// Draws a box with the corners `a` and `b` (on the grid) as a new device (`tag`
/// empty: the next free `-A` tag in the page structure). Returns its id.
pub fn add_box(prj: &mut Project, page_i: usize, a: P, b: P, tag: &str, function_text: &str) -> Result<u64, String> {
    let r = R::from_points(a.snap(GRID), b.snap(GRID));
    if r.width() < GRID || r.height() < GRID {
        return Err(tr("A device box needs a width and a height of at least one grid step (4 mm)").into());
    }
    let def = prj.symbol(DEVICE_BOX).ok_or("devbox")?;
    let tag = Some(tag.trim()).filter(|t| !t.is_empty()).map(|t| crate::structure::scope(&prj.pages[page_i], r.min).complete(t));
    let ctx = tag.as_deref().map(|t| ops::PlaceCtx::of_tag(&def, t)).unwrap_or_default();
    let mut s = ops::new_symbol(prj, page_i, &ctx, &def, r.min, 0, false);
    if let Some(tag) = tag {
        s.set_tag(tag);
    }
    s.function_text = function_text.into();
    s.size = Some(p(r.width(), r.height()));
    // The default arrangement was placed for the usual size of the box: its offsets are
    // relative to the lower right corner, so place it again for the drawn one.
    ops::place_scheme_again(prj, &mut s);
    let id = s.id;
    prj.pages[page_i].symbols.push(s);
    Ok(id)
}

/// Places a device connection point at `pos` (on the grid), its connection leading
/// away `rot` quarter turns clockwise from upwards, for the device `tag` (empty: the
/// device of the box there) with `designation` (empty: the next number). Returns its
/// id.
pub fn place_point(prj: &mut Project, page_i: usize, pos: P, rot: u8, tag: &str, designation: &str) -> Result<u64, String> {
    let pos = pos.snap(GRID);
    let tag = match tag.trim() {
        "" => tag_at(prj, page_i, pos).ok_or_else(|| tr("There is no device box at this point: give the device tag").to_string())?,
        t => crate::structure::scope(&prj.pages[page_i], pos).complete(t),
    };
    let def = prj.symbol(DEVICE_POINT).ok_or("devconn")?;
    let mut s = ops::new_symbol(prj, page_i, &ops::PlaceCtx::of_tag(&def, &tag), &def, pos, rot % 4, false);
    s.set_tag(tag);
    s.pins = vec![match designation.trim() {
        "" => designation_at(prj, page_i, pos, &s.tag),
        d => d.to_string(),
    }];
    let id = s.id;
    prj.pages[page_i].symbols.push(s);
    Ok(id)
}

/// Moves connection points to new places, the wire ends at them follow. Which end is at which
/// point is read before any of them moves: one may go where another still is.
fn move_points(prj: &mut Project, page_i: usize, to: &[(u64, P)]) {
    let symbols = prj.symbol_table();
    let page = &mut prj.pages[page_i];
    let mut seen = BTreeSet::new();
    let mut moves = Vec::new();
    for &(id, q) in to {
        let Some(d) = page.symbols.iter().find(|s| s.id == id).map(|s| q - s.pos) else { continue };
        let one = BTreeSet::from([id]);
        let mut attached = ops::attached_wire_ends(&symbols, page, &one);
        attached.retain(|end| seen.insert(*end));
        moves.push((one, attached, d));
    }
    for (one, attached, d) in moves.iter().filter(|(_, _, d)| d.x != 0.0 || d.y != 0.0) {
        ops::translate(page, one, attached, *d);
    }
}

/// Draws a box with the outline `outline` (its corners, on the grid) as a new device, as
/// [`add_box`] does. Refuses an outline that crosses itself or holds no area.
pub fn add_outline_box(prj: &mut Project, page_i: usize, outline: &[P], tag: &str, function_text: &str) -> Result<u64, String> {
    let r = extent(&checked(outline)?);
    let id = add_box(prj, page_i, r.min, r.max, tag, function_text)?;
    // Points of the device that are there already stay.
    reshape(prj, page_i, id, &Shape { corners: rectangle(r), points: Vec::new() }, outline)?;
    Ok(id)
}

/// The corners `outline` on the grid as the outline of a box: not crossing itself, with an area.
fn checked(outline: &[P]) -> Result<Vec<P>, String> {
    let mut corners: Vec<P> = outline.iter().map(|q| q.snap(GRID)).collect();
    corners.dedup_by(|a, b| a.same(*b));
    let corners = region::without_closing_corner(corners);
    region::check_polygon(&corners).map_err(|fault| match fault {
        Fault::Crosses => tr("The outline of the device box crosses itself").to_string(),
        Fault::TooFewCorners | Fault::NoArea => tr("A device box needs at least 3 corners on the grid (4 mm) that enclose an area").to_string(),
        Fault::TooManyCorners => tr_fmt!("A device box has at most {} corners", region::MAX_CORNERS),
        Fault::NotFinite | Fault::TooFar => tr("A corner of the device box lies too far from the page").to_string(),
    })?;
    Ok(corners)
}

/// Why `outline` is no outline of a device box.
pub fn check_outline(outline: &[P]) -> Result<(), String> {
    checked(outline).map(|_| ())
}

fn extent(outline: &[P]) -> R {
    let mut r = R::nothing();
    outline.iter().for_each(|q| r.extend(*q));
    r
}

/// The outline of a box and the places of its connection points, as they were before its corners move.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub corners: Vec<P>,
    points: Vec<(u64, P)>,
}

impl Shape {
    pub fn of(prj: &Project, page: &Page, box_id: u64) -> Result<Shape, String> {
        let b = page.symbols.iter().find(|s| s.id == box_id && is_box(s)).ok_or_else(|| tr("No device box with this id on the page").to_string())?;
        let ids = points_of(prj, page, box_id);
        Ok(Shape { corners: corners(prj, b).ok_or("devbox")?, points: page.symbols.iter().filter(|s| ids.contains(&s.id)).map(|s| (s.id, s.pos)).collect() })
    }
}

/// Gives a box the outline `outline` (its corners, on the grid). With as many corners as before
/// the connection points follow the edge they are on ([`reshape`]), else they stay where they are.
pub fn set_outline(prj: &mut Project, page_i: usize, box_id: u64, outline: &[P]) -> Result<(), String> {
    let from = Shape::of(prj, &prj.pages[page_i], box_id)?;
    let to = checked(outline)?;
    // The same corners in another order are other edges.
    let same_edges = to.len() == from.corners.len() && to.iter().zip(&from.corners).any(|(a, b)| a.same(*b));
    let from = if same_edges { from } else { Shape { points: Vec::new(), ..from } };
    reshape(prj, page_i, box_id, &from, &to)
}

/// Moves the corners of a box from `from` to `to` (as many, on the grid). A connection point the
/// moved edge still runs through stays, another one goes to the nearest free point of the grid on
/// it, one on a corner with the corner (beside it when another point is there), their wires follow.
/// Where the edge has no such point it stays where it was: off the outline it still belongs to its
/// device and shows the tag of it.
pub fn reshape(prj: &mut Project, page_i: usize, box_id: u64, from: &Shape, to: &[P]) -> Result<(), String> {
    let to = checked(to)?;
    let old: Vec<(P, P)> = edges(&from.corners).collect();
    let new: Vec<(P, P)> = edges(&to).collect();
    let edge_of = |q: P| old.iter().position(|(a, b)| dist_to_segment(q, *a, *b) < TOUCH).filter(|_| new.len() == old.len());
    // No point goes where another one was, so two never meet, whatever their order.
    let mut taken: Vec<P> = from.points.iter().map(|(_, q)| *q).collect();
    let mut places = Vec::new();
    for &(id, q) in &from.points {
        let at = match edge_of(q) {
            Some(i) if old[i] != new[i] => {
                let free = |g: &P| g.same(q) || !taken.iter().any(|t| t.same(*g));
                let corner = if old[i].0.same(q) { Some(new[i].0) } else { old[i].1.same(q).then_some(new[i].1) };
                corner.filter(free).or_else(|| grid_points(new[i]).into_iter().filter(free).min_by(|a, b| a.dist(q).total_cmp(&b.dist(q)))).unwrap_or(q)
            }
            _ => q,
        };
        taken.push(at);
        places.push((id, at));
    }
    move_points(prj, page_i, &places);
    let r = extent(&to);
    if let Some(b) = prj.pages[page_i].symbols.iter_mut().find(|s| s.id == box_id) {
        b.pos = r.min;
        b.rot = 0;
        b.mirror = false;
        b.size = Some(r.max - r.min);
        // Four corners of a rectangle are one, in whatever order they were drawn.
        let is_rect = to.len() == 4 && edges(&to).all(|(a, b)| a.x == b.x || a.y == b.y);
        b.outline = if is_rect { Vec::new() } else { to.iter().map(|q| *q - r.min).collect() };
    }
    ops::cleanup_wires(&mut prj.pages[page_i]);
    Ok(())
}

/// Splits the tag of a connection point as it is entered, `-A1:L`, into the device tag and the
/// designation (empty without one). A device whose tag holds a colon (`exists`: older files) is
/// known first, else the first colon ends the tag.
pub fn split_point(entered: &str, exists: impl Fn(&str) -> bool) -> (&str, &str) {
    let entered = entered.trim();
    if exists(entered) {
        return (entered, "");
    }
    let at = entered.rmatch_indices(':').map(|(i, _)| i).find(|i| exists(&entered[..*i])).or_else(|| entered.find(':'));
    at.map_or((entered, ""), |i| (entered[..i].trim_end(), entered[i + 1..].trim()))
}

/// The device tag and the designation of a designation entered with its device (`-A1:L`); None
/// for a designation alone (`L`, `+24V`, `X1:3`).
pub fn entered_point(prj: &Project, page_i: usize, at: P, entered: &str) -> Option<(String, String)> {
    let here = crate::structure::scope(&prj.pages[page_i], at);
    let tags = prj.all_tags();
    let (tag, designation) = split_point(entered, |t| tags.contains(&here.complete(t)));
    let names_device = tag.starts_with(['-', '=', '+', '#']) && !crate::structure::Dt::parse(tag).name.is_empty();
    (names_device && !designation.is_empty()).then(|| (here.complete(tag), designation.to_string()))
}

/// The smallest box of another device the box lies in; not one of a device nested in its own.
pub fn outer_box<'a>(prj: &Project, page: &'a Page, box_id: u64) -> Option<&'a SymbolInst> {
    let own = page.symbols.iter().find(|s| s.id == box_id && is_box(s))?;
    let inner = corners(prj, own)?;
    let size = region::area(&inner);
    page.symbols
        .iter()
        .filter(|b| b.id != box_id && is_box(b) && !b.tag.is_empty() && b.tag != own.tag && !nested_in(&b.tag, &own.tag))
        .filter_map(|b| corners(prj, b).map(|o| (region::area(&o), o, b)))
        .filter(|(area, o, _)| *area > size && region::encloses(o, &inner))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, _, b)| b)
}

/// Is the tag `tag` nested in the device `outer` (`-A1-X1` in `-A1`)?
pub fn nested_in(tag: &str, outer: &str) -> bool {
    tag.strip_prefix(outer).is_some_and(|rest| rest.starts_with('-'))
}

/// Puts the tag of the box around a box before its own (`-X1` in `-A1`: `-A1-X1`), or takes it
/// away again: the structure of the device (`=B`) stays that of the box around it. Nothing changes
/// for a box that is nested, or not nested, already. The device is renamed everywhere, and the
/// devices nested in it with it.
pub fn nest(prj: &mut Project, page_i: usize, box_id: u64, nested: bool) -> Result<(), String> {
    let page = &prj.pages[page_i];
    let Some(b) = page.symbols.iter().find(|s| s.id == box_id && is_box(s)) else { return Err(tr("No device box with this id on the page").into()) };
    let around = |id: u64, tag: &str| outer_box(prj, page, id).filter(|o| nested_in(tag, &o.tag));
    let now = around(box_id, &b.tag);
    if now.is_some() == nested {
        return Ok(());
    }
    if !b.box_role.is_device() || b.tag.is_empty() {
        return Err(tr("Only a device box that is a device of its own has a tag to nest").into());
    }
    let name = |tag: &str| crate::structure::Dt::parse(tag).name;
    let old = b.tag.clone();
    let new = match now {
        Some(outer) => {
            // The outermost box has the structure without a device before it.
            let mut top = outer;
            while let Some(next) = around(top.id, &top.tag) {
                top = next;
            }
            format!("{}{}", &top.tag[..top.tag.len() - name(&top.tag).len()], &old[outer.tag.len()..])
        }
        None => {
            let outer = outer_box(prj, page, box_id).ok_or_else(|| tr("The device box lies in no other device box").to_string())?;
            format!("{}{}", outer.tag, name(&old))
        }
    };
    let mut renames = vec![(old.clone(), new.clone())];
    renames.extend(prj.all_tags().into_iter().filter(|t| nested_in(t, &old)).map(|t| (t.clone(), format!("{new}{}", &t[old.len()..]))));
    if let Some(problem) = renames.iter().find_map(|(old, new)| ops::rename_problem_typed(prj, old, new)) {
        return Err(problem);
    }
    renames.iter().for_each(|(old, new)| ops::rename_device(prj, old, new));
    Ok(())
}

/// Gives a box the outline `to` (corners on the grid). Connection points on an edge
/// that moves go with it, their wires follow; points inside stay. A box with corners of its own
/// is stretched to `to`.
pub fn resize(prj: &mut Project, page_i: usize, box_id: u64, to: R) -> Result<(), String> {
    let to = R::from_points(to.min.snap(GRID), to.max.snap(GRID));
    if to.width() < GRID || to.height() < GRID {
        return Err(tr("A device box needs a width and a height of at least one grid step (4 mm)").into());
    }
    let page = &prj.pages[page_i];
    let Some(b) = page.symbols.iter().find(|s| s.id == box_id && is_box(s)) else { return Err(tr("No device box with this id on the page").into()) };
    let from = rect(prj, b).ok_or("devbox")?;
    if let Some(old) = b.page_outline() {
        let scaled = |v: f32, lo: f32, hi: f32, nlo: f32, nhi: f32| nlo + (v - lo) * (nhi - nlo) / (hi - lo);
        let new: Vec<P> = old.iter().map(|q| p(scaled(q.x, from.min.x, from.max.x, to.min.x, to.max.x), scaled(q.y, from.min.y, from.max.y, to.min.y, to.max.y))).collect();
        return reshape(prj, page_i, box_id, &Shape::of(prj, page, box_id)?, &new);
    }
    let points = points_of(prj, page, box_id);
    let edge = |v: f32, lo: f32, hi: f32, nlo: f32, nhi: f32| {
        if (v - lo).abs() < TOUCH {
            nlo
        } else if (v - hi).abs() < TOUCH {
            nhi
        } else {
            v
        }
    };
    let at = |q: P| p(edge(q.x, from.min.x, from.max.x, to.min.x, to.max.x), edge(q.y, from.min.y, from.max.y, to.min.y, to.max.y));
    let places: Vec<(u64, P)> = page.symbols.iter().filter(|s| points.contains(&s.id)).map(|s| (s.id, at(s.pos))).collect();
    move_points(prj, page_i, &places);
    if let Some(b) = prj.pages[page_i].symbols.iter_mut().find(|s| s.id == box_id) {
        b.pos = to.min;
        b.rot = 0;
        b.mirror = false;
        b.size = Some(p(to.width(), to.height()));
    }
    ops::cleanup_wires(&mut prj.pages[page_i]);
    Ok(())
}

/// Whether the texts of a box are drawn in the scale of the page ([`SymbolInst::text_factor`]).
pub fn set_scale_texts(prj: &mut Project, page_i: usize, box_id: u64, on: bool) -> Result<(), String> {
    let Some(b) = prj.pages[page_i].symbols.iter_mut().find(|s| s.id == box_id && is_box(s)) else { return Err(tr("No device box with this id on the page").into()) };
    b.scale_texts = on;
    Ok(())
}

/// Sets what a box does for the device of its tag.
pub fn set_role(prj: &mut Project, page_i: usize, box_id: u64, role: DeviceBoxRole) -> Result<(), String> {
    let Some(b) = prj.pages[page_i].symbols.iter_mut().find(|s| s.id == box_id && is_box(s)) else { return Err(tr("No device box with this id on the page").into()) };
    if !role.is_device() && b.tag.is_empty() {
        return Err(tr("A device box that extends or shows a device needs the tag of that device").into());
    }
    b.box_role = role;
    Ok(())
}

/// The points of the grid on an edge, its ends left out, from the left (or the top) on.
fn grid_points((a, b): (P, P)) -> Vec<P> {
    let level = (b.x - a.x).abs() >= (b.y - a.y).abs();
    let along = |q: P| if level { q.x } else { q.y };
    let (a, b) = if along(a) <= along(b) { (a, b) } else { (b, a) };
    ((along(a) / GRID).floor() as i32 + 1..)
        .map(|n| n as f32 * GRID)
        .take_while(|v| *v < along(b) - TOUCH)
        .map(|v| a + (b - a) * ((v - along(a)) / (along(b) - along(a))))
        .filter(|q| q.snap(GRID).same(*q))
        .map(|q| q.snap(GRID))
        .collect()
}

/// A free place for a connection point on the outline, on the grid: along the edges
/// facing up, then down, right and left.
fn free_place(prj: &Project, page: &Page, outline: &[P]) -> Option<P> {
    let mut sides: Vec<(P, P)> = edges(outline).collect();
    sides.sort_by_key(|e| [0, 2, 1, 3][facing(outline, *e) as usize]);
    sides.into_iter().flat_map(|e| grid_points(e).into_iter().step_by(2)).find(|q| !page.symbols.iter().any(|s| is_point(prj, s) && s.pos.same(*q)))
}

/// Makes a pin view show exactly the connection points `designations`: new ones go to
/// free places on its outline, the others are removed (their wires stay).
pub fn show_pins(prj: &mut Project, page_i: usize, box_id: u64, designations: &[String]) -> Result<(), String> {
    let page = &prj.pages[page_i];
    let Some(b) = page.symbols.iter().find(|s| s.id == box_id && is_box(s) && s.box_role == DeviceBoxRole::View) else { return Err(tr("No pin view with this id on the page").into()) };
    let tag = b.tag.clone();
    let outline = corners(prj, b).ok_or("devbox")?;
    let known = device_pins(prj, &tag);
    if let Some(d) = designations.iter().find(|d| !known.contains(d)) {
        return Err(tr_fmt!("The device {} has no connection point {}", tag, d));
    }
    let points = points_of(prj, page, box_id);
    let gone: BTreeSet<u64> = page.symbols.iter().filter(|s| points.contains(&s.id) && !s.pins.first().is_some_and(|d| designations.contains(d))).map(|s| s.id).collect();
    ops::delete(&mut prj.pages[page_i], &gone);
    let shown = shown_pins(prj, &prj.pages[page_i], box_id);
    for d in designations.iter().filter(|d| !shown.contains(d)) {
        let page = &prj.pages[page_i];
        let at = free_place(prj, page, &outline).ok_or_else(|| tr("There is no free place for another connection point on the outline of this box").to_string())?;
        let rot = direction_at(prj, page, at).unwrap_or(0);
        place_point(prj, page_i, at, rot, &tag, d)?;
    }
    Ok(())
}

/// Gives a box another device tag; its connection points go with it.
pub fn set_tag(prj: &mut Project, page_i: usize, box_id: u64, tag: &str) {
    let points = points_of(prj, &prj.pages[page_i], box_id);
    for s in prj.pages[page_i].symbols.iter_mut().filter(|s| s.id == box_id || points.contains(&s.id)) {
        s.set_tag(tag);
    }
}

/// Assigns a connection point to a box: it becomes a connection of the box's device.
pub fn assign(prj: &mut Project, page_i: usize, point_id: u64, box_id: u64) -> Result<(), String> {
    let page = &prj.pages[page_i];
    let Some(b) = page.symbols.iter().find(|s| s.id == box_id && is_box(s)) else { return Err(tr("No device box with this id on the page").into()) };
    if b.tag.is_empty() {
        return Err(tr("The device box has no device tag").into());
    }
    let tag = b.tag.clone();
    if !page.symbols.iter().any(|s| s.id == point_id && is_point(prj, s)) {
        return Err(tr("No device connection point with this id on the page").into());
    }
    if let Some(s) = prj.pages[page_i].symbols.iter_mut().find(|s| s.id == point_id) {
        s.set_tag(tag);
    }
    Ok(())
}

/// The boxes on a page (id, tag, function text) in the order they were drawn.
pub fn boxes(page: &Page) -> Vec<(u64, String, String)> {
    page.symbols.iter().filter(|s| is_box(s)).map(|s| (s.id, s.tag.clone(), s.function_text.clone())).collect()
}

/// The box a connection point sits on (its device's box there), if any.
pub fn box_of(prj: &Project, page: &Page, point: &SymbolInst) -> Option<u64> {
    page.symbols.iter().filter(|b| is_box(b) && b.tag == point.tag && !b.tag.is_empty()).find(|b| points_of(prj, page, b.id).contains(&point.id)).map(|b| b.id)
}

#[cfg(test)]
mod tests;
