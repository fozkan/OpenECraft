//! Placing several devices in one go, each beside the one before it (roadmap F16.2).

use super::placement::{meets, room, span, supports};
use super::placing::{carried, carrier_of, centred, clear, distance, move_by, obstacles, own, PlaceOptions, TOLERANCE};
use super::{carry_mounts, constraints, device_preview, dimensions, remove_items, snap_to_rail, Enclosure, Face, ItemKind, PanelItem};
use crate::geom::{p, P};
use crate::model::Project;

/// What becomes of a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// The devices with their places (without ids).
    pub items: Vec<PanelItem>,
    /// The devices that find no room.
    pub left: Vec<String>,
}

/// The places of the devices `tags` (each one named once): the first one with its top left corner at `at` (snapped onto a
/// rail there), each other one beside the one before. What stands in the way is passed over. A row stays on what carries
/// the first one: along a rail or busbar system it ends with it, across one it has only this device, else it ends with the
/// face. Centred it stands in the middle of the free space the first one goes to, if all of it fits in there.
pub fn row(prj: &Project, enc: usize, tags: &[String], at: P, face: Face, opt: PlaceOptions) -> Row {
    let (Some(e), Some(tag)) = (prj.layout.enclosures.get(enc), tags.first()) else { return Row { left: tags.to_vec(), ..Default::default() } };
    let mut first = preview(prj, e, tag, at, face, opt);
    move_by(e, &prj.parts, &mut first, opt.offset);
    if let Some(items) = opt.centred.then_some(&first).and_then(|first| in_the_middle(prj, e, tags, first, opt)) {
        return Row { items, left: Vec::new() };
    }
    let mut moving = tags.len();
    loop {
        let items = laid(prj, e, tags, &tags[..moving], &first, opt);
        if items.len() >= moving {
            return Row { left: tags[items.len()..].to_vec(), items };
        }
        // One placed before that finds no room stays where it is, in the way of the others.
        moving = items.len();
    }
}

fn preview(prj: &Project, e: &Enclosure, tag: &str, at: P, face: Face, opt: PlaceOptions) -> PanelItem {
    let mut it = device_preview(prj, e, tag, at, face);
    clear(&mut it, opt);
    it
}

/// The whole row in the middle of the free space `first` goes to; `None` where it does not fit in.
fn in_the_middle(prj: &Project, e: &Enclosure, tags: &[String], first: &PanelItem, opt: PlaceOptions) -> Option<Vec<PanelItem>> {
    let PlaceOptions { to, gap, .. } = opt;
    // Put down on another device or over the end of its rail it goes on from there.
    let mut first = laid(prj, e, &tags[..1], tags, first, opt).pop()?;
    let all: Vec<PanelItem> = tags.iter().map(|t| preview(prj, e, t, p(first.x, first.y), first.face, opt)).collect();
    let sizes = all.iter().map(|it| span(it, to.horizontal())).map(|(a, b)| b - a).sum::<f32>();
    let length = sizes + all.windows(2).map(|w| distance(prj, to, &w[0], &w[1], gap)).sum::<f32>();
    let mut on = supports(e);
    carried(e, &mut on, &first);
    let start = centred(e, &on, &first, &obstacles(e, &on, &own(prj, tags)), to, length)?;
    to.begin(&mut first, start);
    let items = laid(prj, e, tags, tags, &first, opt);
    // One of them can be higher than the first one and meet something more.
    let whole = (to.past(items.last()?, 0.0) - start).abs() <= length + TOLERANCE;
    (items.len() == tags.len() && whole).then_some(items)
}

/// The devices of `tags` that find room from the place of the `first` one on, those of `moving` no obstacles where they
/// stand now.
fn laid(prj: &Project, e: &Enclosure, tags: &[String], moving: &[String], first: &PanelItem, opt: PlaceOptions) -> Vec<PanelItem> {
    let PlaceOptions { to, gap, .. } = opt;
    let mut on = supports(e);
    let others = obstacles(e, &on, &own(prj, moving));
    let mut out: Vec<PanelItem> = Vec::new();
    let mut base = None;
    for tag in tags {
        let mut it = if out.is_empty() { first.clone() } else { preview(prj, e, tag, p(first.x, first.y), first.face, opt) };
        let carrier = *base.get_or_insert_with(|| carrier_of(e, &it));
        let along = carrier.and_then(|id| e.item(id)).filter(|c| c.kind.is_profile() && c.horizontal() == to.horizontal());
        if let (Some(first), Some(last)) = (out.first(), out.last()) {
            (it.x, it.y) = (first.x, first.y);
            let start = to.past(last, distance(prj, to, last, &it, gap));
            to.begin(&mut it, start);
            match along.filter(|c| c.kind == ItemKind::Rail) {
                Some(rail) => it.seat_on(rail),
                None => snap_to_rail(e, &mut it),
            }
        } else if let Some(c) = along {
            // Put down over the end of its rail it begins at the end.
            let ((from, end), (a, b)) = (span(c, to.horizontal()), span(&it, to.horizontal()));
            to.begin(&mut it, if to.far() { a.max(from) } else { b.min(end) });
        }
        carried(e, &mut on, &it);
        while let Some(o) = others.iter().find(|o| meets(&on, &it, o)) {
            let start = to.past(o, distance(prj, to, o, &it, gap));
            to.begin(&mut it, start);
        }
        let mut seated = it.clone();
        snap_to_rail(e, &mut seated);
        let moved = (seated.x - it.x).abs().max((seated.y - it.y).abs()).max((seated.z - it.z).abs());
        let inside = match along {
            Some(c) => {
                let ((from, end), (a, b)) = (span(c, to.horizontal()), span(&it, to.horizontal()));
                a >= from - TOLERANCE && b <= end + TOLERANCE
            }
            None => room(e, &it).expand(TOLERANCE).contains_rect(&it.rect()),
        };
        // Across a rail a device whose clip is far off its middle snaps back over the one before it.
        let back = out.last().is_some_and(|last| {
            let ((a, b), (from, end)) = (span(&it, to.horizontal()), span(last, to.horizontal()));
            a < end - TOLERANCE && from < b - TOLERANCE
        });
        // Those after it would only leave a hole in the row.
        if moved > TOLERANCE || carrier_of(e, &seated) != carrier || !inside || back {
            break;
        }
        out.push(it);
    }
    out
}

/// The device `id` just placed in the enclosure `ei` replaces `was`, its item until now in the enclosure `oe`: in the same
/// enclosure it keeps its group, constraints and dimensions, and on the same face what is mounted on it goes along, as when
/// it is dragged.
pub fn take_place(prj: &mut Project, ei: usize, id: u64, oe: usize, was: PanelItem) {
    let was_id = was.id;
    if oe != ei {
        dimensions::release(&mut prj.layout.enclosures[oe], &prj.parts, &[was_id]);
    }
    prj.layout.enclosures[oe].items.retain(|i| i.id != was_id);
    if oe == ei {
        let e = &mut prj.layout.enclosures[ei];
        constraints::replace_item(e, was_id, id);
        let same_face = e.item(id).is_some_and(|i| i.face == was.face);
        for it in &mut e.items {
            if it.id == id {
                it.group = was.group;
            }
            if it.mounted_on == was_id && same_face {
                it.mounted_on = id;
            }
        }
        let mut before = e.items.clone();
        if let Some(it) = before.iter_mut().find(|it| it.id == id) {
            *it = PanelItem { id, ..was };
        }
        carry_mounts(e, &before, &[id]);
    }
    // What stays behind is on nothing now.
    remove_items(&mut prj.layout.enclosures[oe], &[was_id]);
}

#[cfg(test)]
mod tests;
