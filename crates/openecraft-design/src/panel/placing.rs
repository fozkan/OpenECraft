//! The options something new is placed by in the panel layout (roadmap F16.2): an offset, repeated, centred, and the length
//! a rail or duct takes over.

use super::placement::{carriers, fitted, free_space, meets, overlap, room, span, supports, End, Supports};
use super::{busbar_of, item_clearances, pairs, part_by_number, snap_to_rail, support, Enclosure, ItemKind, OwnClearances, PanelItem};
use crate::geom::{p, P};
use crate::model::Project;
use crate::parts::Part;
use openecraft_i18n::tr;

/// How far something may be off its place, mm.
pub(super) const TOLERANCE: f32 = 0.05;

/// How many of an item are placed at most.
pub const MAX_COUNT: usize = 100;

/// The length a rail, duct or busbar gets when it is placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Length {
    /// The one it is drawn with.
    #[default]
    Drawn,
    /// That of the free space it is in, as [`super::placement::fit`] gives it.
    Free,
    /// That of its face or mounting plate, from edge to edge, whatever stands in the way.
    Face,
    /// That of the nearest rail, duct or busbar that runs the same way: both ends of one beside it, the length of one in
    /// line with it.
    Neighbour,
}

impl Length {
    pub const ALL: [Length; 4] = [Length::Drawn, Length::Free, Length::Face, Length::Neighbour];

    pub fn key(self) -> &'static str {
        match self {
            Length::Drawn => "drawn",
            Length::Free => "free",
            Length::Face => "face",
            Length::Neighbour => "neighbour",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Length::Drawn => tr("As drawn"),
            Length::Free => tr("Of the free space"),
            Length::Face => tr("Of the whole face"),
            Length::Neighbour => tr("Of the nearest rail or duct"),
        }
    }
}

/// How something new is placed; by default where it is clicked, once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaceOptions {
    /// The side of the item before it each further one goes to.
    pub to: End,
    /// Free space between two items, mm; more where one of them needs more ([`distance`]).
    pub gap: f32,
    /// From the point clicked to where the item goes, mm.
    pub offset: P,
    /// In the middle of the free space: along its rail or busbar system, a rail or duct along its length, several in a row
    /// along the row, else from left to right.
    pub centred: bool,
    /// How many of the item are placed; a device is placed once.
    pub count: usize,
    pub length: Length,
    /// The clearances a device or accessory gets by hand.
    pub clearances: OwnClearances,
}

impl Default for PlaceOptions {
    fn default() -> Self {
        PlaceOptions { to: End::Right, gap: 0.0, offset: P::default(), centred: false, count: 1, length: Length::Drawn, clearances: OwnClearances::default() }
    }
}

/// The items that are placed where `it` would go without the options, `it` first. They have no ids yet. Of those repeated
/// only as many as there is room for come, past what stands in the way.
pub fn placed(prj: &Project, e: &Enclosure, mut it: PanelItem, opt: PlaceOptions) -> Vec<PanelItem> {
    it.id = 0;
    clear(&mut it, opt);
    move_by(e, &prj.parts, &mut it, opt.offset);
    let mut on = supports(e);
    carried(e, &mut on, &it);
    if it.kind.is_profile() {
        let ends = match opt.length {
            Length::Drawn => None,
            Length::Free => fitted(e, &on, &it, &End::ALL, 0.0),
            Length::Face => Some(area_along(e, &it, it.horizontal())).filter(|(from, to)| to - from >= it.min_length()),
            Length::Neighbour => like_neighbour(e, &it),
        };
        if let Some((from, to)) = ends {
            if it.horizontal() {
                (it.x, it.w) = (from, to - from);
            } else {
                (it.y, it.h) = (from, to - from);
            }
        }
    }
    let count = if it.kind == ItemKind::Device { 1 } else { opt.count.clamp(1, MAX_COUNT) };
    let others = obstacles(e, &on, &own(prj, std::slice::from_ref(&it.tag)));
    if opt.centred {
        let along = if it.kind.is_profile() { Some(it.horizontal()) } else { profile_of(e, &it).map(PanelItem::horizontal) };
        let horizontal = along.unwrap_or(count == 1 || opt.to.horizontal());
        let in_row = count > 1 && opt.to.horizontal() == horizontal;
        let to = match (in_row, horizontal) {
            (true, _) => opt.to,
            (false, true) => End::Right,
            (false, false) => End::Bottom,
        };
        let (a, b) = span(&it, horizontal);
        let gap = distance(prj, opt.to, &it, &it, opt.gap);
        let length = if in_row { (b - a + gap) * count as f32 - gap } else { b - a };
        if let Some(start) = centred(e, &on, &it, &others, to, length) {
            to.begin(&mut it, start);
            settle(e, &prj.parts, &mut it);
            carried(e, &mut on, &it);
        }
    }
    let mut out = vec![it.clone()];
    while out.len() < count {
        let last = &out[out.len() - 1];
        let start = opt.to.past(last, distance(prj, opt.to, last, &it, opt.gap));
        opt.to.begin(&mut it, start);
        while let Some(o) = others.iter().find(|o| meets(&on, &it, o)) {
            let start = opt.to.past(o, distance(prj, opt.to, o, &it, opt.gap));
            opt.to.begin(&mut it, start);
        }
        settle(e, &prj.parts, &mut it);
        carried(e, &mut on, &it);
        if !room(e, &it).expand(TOLERANCE).contains_rect(&it.rect()) {
            break;
        }
        out.push(it.clone());
    }
    out
}

/// Gives a device or accessory the clearances of the options; on the other sides it keeps its own.
pub(super) fn clear(it: &mut PanelItem, opt: PlaceOptions) {
    if matches!(it.kind, ItemKind::Device | ItemKind::Accessory) {
        it.clearances = opt.clearances.or(it.clearances);
    }
}

/// The free space between `before` and `it`, the next one on the way `to` a side: the `gap`, or the clearance one of them
/// needs there where that is more. As in the checks a rail or cutout is in nobody's way, and beside them devices and
/// accessories keep clear only of each other.
pub(super) fn distance(prj: &Project, to: End, before: &PanelItem, it: &PanelItem, gap: f32) -> f32 {
    let counts = match before.kind {
        ItemKind::Device | ItemKind::Accessory => true,
        ItemKind::Rail | ItemKind::Cutout => false,
        _ => !to.horizontal(),
    };
    if !counts {
        return gap;
    }
    let (b, i) = (item_clearances(prj, before), item_clearances(prj, it));
    let (behind, ahead) = match to {
        End::Left => (b.left, i.right),
        End::Right => (b.right, i.left),
        End::Top => (b.top, i.bottom),
        End::Bottom => (b.bottom, i.top),
    };
    gap.max(behind).max(ahead)
}

/// Where the top left corner of an item goes that is held at `q` by its `handle` ([`pairs::handles`]); `None` where it has
/// no such handle.
pub fn corner_at(item: &PanelItem, parts: &[Part], handle: &str, q: P) -> Option<P> {
    let h = pairs::handles(item, false, parts).into_iter().find(|h| h.key == handle)?;
    Some(q - p(h.at[0] - item.x, h.at[1] - item.y))
}

/// Fits an item with the drilling pattern `name` of its part, with an empty name the part's own. False where its part has no
/// such pattern: the item stays as it is.
pub fn fit_pattern(prj: &Project, it: &mut PanelItem, name: &str) -> bool {
    let name = name.trim();
    let known = name.is_empty() || part_by_number(prj, &it.part).is_some_and(|part| part.drilling_pattern(name).is_some());
    if known {
        it.pattern = name.into();
    }
    known
}

/// Moves an item that is not in the enclosure yet.
pub(super) fn move_by(e: &Enclosure, parts: &[Part], it: &mut PanelItem, by: P) {
    if by != P::default() {
        (it.x, it.y) = (it.x + by.x, it.y + by.y);
        settle(e, parts, it);
    }
}

/// What an item that was moved is on now: one beside the item it was on goes back on the face, a device onto a rail there.
fn settle(e: &Enclosure, parts: &[Part], it: &mut PanelItem) {
    if let Some(s) = support(e, it).filter(|s| s.kind != ItemKind::Rail) {
        if s.rect().expand(TOLERANCE).contains(it.center()) {
            return;
        }
        it.z = pairs::on_face(e, it, parts);
        (it.mounted_on, it.mounting_explicit) = (0, false);
    }
    if it.kind == ItemKind::Device {
        snap_to_rail(e, it);
    }
}

/// Notes what an item that is not in the enclosure yet is on.
pub(super) fn carried(e: &Enclosure, on: &mut Supports, it: &PanelItem) {
    match support(e, it) {
        Some(s) => on.insert(it.id, s.id),
        None => on.remove(&it.id),
    };
}

/// The items of the devices `tags` placed before: they move, so they are no obstacles.
pub(super) fn own(prj: &Project, tags: &[String]) -> Vec<u64> {
    tags.iter().filter(|t| !t.is_empty()).filter_map(|t| prj.layout.find_device(t)).map(|(_, i)| i.id).collect()
}

/// What can stand in the way of something new: all but the mounting plates, the items `own` and what those carry.
pub(super) fn obstacles<'a>(e: &'a Enclosure, on: &Supports, own: &[u64]) -> Vec<&'a PanelItem> {
    let goes = |id: u64| own.contains(&id) || carriers(on, id).iter().any(|c| own.contains(c));
    e.items.iter().filter(|o| o.kind != ItemKind::MountingPlate && !goes(o.id)).collect()
}

/// The rail or busbar system a device is on.
pub(super) fn carrier_of(e: &Enclosure, it: &PanelItem) -> Option<u64> {
    support(e, it).map(|s| s.id).or_else(|| busbar_of(e, it))
}

fn profile_of<'a>(e: &'a Enclosure, it: &PanelItem) -> Option<&'a PanelItem> {
    e.item(carrier_of(e, it)?).filter(|c| c.kind.is_profile())
}

/// Where a row of this `length` that begins with `it` and goes `to` a side begins ([`End::begin`]) in the middle of the free
/// space round the middle of `it`: between its neighbours, the ends of its rail or the edges of its area. `None` where it
/// does not fit in.
pub(super) fn centred(e: &Enclosure, on: &Supports, it: &PanelItem, others: &[&PanelItem], to: End, length: f32) -> Option<f32> {
    let horizontal = to.horizontal();
    let area = match profile_of(e, it).filter(|c| c.horizontal() == horizontal) {
        Some(c) => span(c, horizontal),
        None => area_along(e, it, horizontal),
    };
    let (low, high) = free_space(on, it, horizontal, area, others)?;
    let spare = (high - low - length) / 2.0;
    (spare >= -TOLERANCE).then_some(if to.far() { low + spare } else { high - spare })
}

fn area_along(e: &Enclosure, it: &PanelItem, horizontal: bool) -> (f32, f32) {
    let area = room(e, it);
    if horizontal { (area.min.x, area.max.x) } else { (area.min.y, area.max.y) }
}

/// Where a rail, duct or busbar begins and ends with the length of the nearest one that runs the same way; `None` without
/// one, and where it would leave its area.
fn like_neighbour(e: &Enclosure, it: &PanelItem) -> Option<(f32, f32)> {
    let horizontal = it.horizontal();
    let apart = |o: &PanelItem, x: bool| {
        let ((a, b), (from, to)) = (span(it, x), span(o, x));
        (from - b).max(a - to).max(0.0)
    };
    let distance = |o: &PanelItem| apart(o, true).hypot(apart(o, false));
    let same_way = e.items.iter().filter(|o| o.kind.is_profile() && o.face == it.face && o.horizontal() == horizontal);
    let like = same_way.min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    let ((from, to), (start, end)) = (span(it, horizontal), span(like, horizontal));
    let length = end - start;
    let ends = if overlap((from, to), (start, end)) {
        (start, end)
    } else if from < start {
        (to - length, to)
    } else {
        (from, from + length)
    };
    let (low, high) = area_along(e, it, horizontal);
    (ends.0 >= low - TOLERANCE && ends.1 <= high + TOLERANCE).then_some(ends)
}

#[cfg(test)]
mod tests;
