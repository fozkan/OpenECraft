//! Handles and mounting points (roadmap 2.26, `docs/architecture/layout-3d.md`): the points
//! a device can be held at, those a mounting rail offers, and mounting a device by a pair of
//! them. The points are derived from the items; an item keeps the keys of the pair it was
//! mounted by ([`PanelItem::pair`]). Every mount leaves the device clipped onto its rail
//! ([`PanelItem::seated_on`]), so all that reads rail devices sees it like any other.

use super::{can_mount, carry_mounts, mounting::carried_by, Enclosure, ItemKind, PanelItem};
use crate::model::panel::MountPair;
use openecraft_i18n::{tr, tr_fmt};

/// Keys of a rail's mounting points: anywhere along it, its left or top end, its middle and
/// its right or bottom end.
pub const RECEIVERS: [&str; 4] = [LINE, START, CENTER, END];
/// Keys of a device's handles: the points of its rail clip at its left or top edge, in its
/// middle and at its right or bottom edge.
pub const HANDLES: [&str; 3] = [START, CENTER, END];
pub const LINE: &str = "line";
pub const START: &str = "start";
pub const CENTER: &str = "center";
pub const END: &str = "end";

const TOLERANCE: f32 = 0.01;

/// A handle or mounting point: a point, or a line from `at` to `to`; x to the right and y
/// down on the face, z away from it, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct MountPoint {
    pub key: &'static str,
    pub at: [f32; 3],
    pub to: Option<[f32; 3]>,
}

/// Where along a stretch from 0 to `len` a point lies.
fn along(key: &str, len: f32) -> Option<f32> {
    match key {
        START => Some(0.0),
        CENTER => Some(len / 2.0),
        END => Some(len),
        _ => None,
    }
}

/// The handles of a device on a rail that runs `vertical` or across; none for other items.
pub fn handles(item: &PanelItem, vertical: bool) -> Vec<MountPoint> {
    if item.kind != ItemKind::Device {
        return Vec::new();
    }
    let anchor = item.rail_anchor_for(vertical);
    let z = item.z + item.rail_mount.clip_on;
    let len = if vertical { item.h } else { item.w };
    let point = |key| {
        let at = along(key, len)?;
        Some(MountPoint { key, at: if vertical { [anchor.x, item.y + at, z] } else { [item.x + at, anchor.y, z] }, to: None })
    };
    HANDLES.into_iter().filter_map(point).collect()
}

/// The mounting points of a mounting rail; none for other items.
pub fn receivers(rail: &PanelItem) -> Vec<MountPoint> {
    if rail.kind != ItemKind::Rail {
        return Vec::new();
    }
    let (a, b) = rail.center_line();
    let z = rail.z + rail.d;
    let point = |key| {
        let t = along(key, 1.0)?;
        Some(MountPoint { key, at: [a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, z], to: None })
    };
    let line = MountPoint { key: LINE, at: [a.x, a.y, z], to: Some([b.x, b.y, z]) };
    std::iter::once(line).chain(HANDLES.into_iter().filter_map(point)).collect()
}

/// Whether the points of the item's pair lie on each other; `None` for an item without one.
pub fn holds(e: &Enclosure, item: &PanelItem) -> Option<bool> {
    if item.pair.is_empty() {
        return None;
    }
    let Some(rail) = e.item(item.mounted_on).filter(|r| item.seated_on(r)) else { return Some(false) };
    let handle = handles(item, item.rail_vertical).into_iter().find(|h| h.key == item.pair.handle);
    let receiver = receivers(rail).into_iter().find(|r| r.key == item.pair.receiver && r.to.is_none());
    let (Some(h), Some(r)) = (handle, receiver) else { return Some(false) };
    Some(h.at.iter().zip(r.at).all(|(a, b)| (a - b).abs() < TOLERANCE))
}

/// Forgets the pair of an item that was moved off it.
pub fn drop_broken(e: &Enclosure, item: &mut PanelItem) {
    if holds(e, item) == Some(false) {
        item.pair = MountPair::default();
    }
}

/// [`drop_broken`] for the items `ids` of the enclosure, after they were moved.
pub fn release_moved(e: &mut Enclosure, ids: &[u64]) {
    for i in 0..e.items.len() {
        if ids.contains(&e.items[i].id) && holds(e, &e.items[i]) == Some(false) {
            e.items[i].pair = MountPair::default();
        }
    }
}

/// The rail of the item's face nearest to the middle of the item's clip.
pub fn nearest_rail(e: &Enclosure, item: &PanelItem) -> Option<u64> {
    let distance = |rail: &PanelItem| {
        let (a, b) = rail.center_line();
        let at = item.rail_anchor_for(!rail.horizontal());
        let on = (at.x.max(a.x).min(b.x), at.y.max(a.y).min(b.y));
        (at.x - on.0).hypot(at.y - on.1)
    };
    e.items
        .iter()
        .filter(|r| r.kind == ItemKind::Rail && r.face == item.face)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .map(|r| r.id)
}

/// Clips the device `id` onto a rail (the nearest one without `rail`) so that its handle lies
/// on the rail's mounting point; what is mounted on the device moves along. On the `line` the
/// handle goes `offset` mm from the start of the rail, or the device to the place on the rail
/// nearest to where it is, and no pair is kept: it can be moved along the rail.
pub fn mount(e: &mut Enclosure, id: u64, rail: Option<u64>, handle: &str, receiver: &str, offset: Option<f32>) -> Result<(), String> {
    let item = e.item(id).cloned().ok_or_else(|| tr_fmt!("No item {}", id))?;
    if item.kind != ItemKind::Device {
        return Err(tr("Only devices are mounted on a rail").into());
    }
    let rail = match rail {
        Some(rail) => e.item(rail).ok_or_else(|| tr_fmt!("No item {}", rail))?,
        None => nearest_rail(e, &item).and_then(|r| e.item(r)).ok_or_else(|| tr("There is no mounting rail on the face of the device").to_string())?,
    }
    .clone();
    if rail.kind != ItemKind::Rail || !can_mount(e, id, rail.id) || !takes_rails(e, &rail) {
        return Err(tr("Invalid mounting parent").into());
    }
    let item = clipped(item, &rail, handle, receiver, offset)?;
    let before = e.items.clone();
    if let Some(it) = e.items.iter_mut().find(|i| i.id == id) {
        *it = item;
    }
    carry_mounts(e, &before, &[id]);
    Ok(())
}

/// Whether the face of a rail is one devices are clipped on.
fn takes_rails(e: &Enclosure, rail: &PanelItem) -> bool {
    e.is_plate_face(rail.face) || e.is_room()
}

/// The device as [`mount`] leaves it on the rail.
fn clipped(mut item: PanelItem, rail: &PanelItem, handle: &str, receiver: &str, offset: Option<f32>) -> Result<PanelItem, String> {
    let vertical = !rail.horizontal();
    let (size, start) = if vertical { (item.h, rail.y) } else { (item.w, rail.x) };
    let held = along(handle, size).ok_or_else(|| tr_fmt!("Unknown handle: {}", handle))?;
    let place = match along(receiver, rail.length()) {
        Some(at) => {
            if offset.is_some() {
                return Err(tr("Only a place on the line of the rail takes an offset").into());
            }
            item.pair = MountPair { handle: handle.into(), receiver: receiver.into() };
            start + at - held
        }
        None if receiver == LINE => {
            item.pair = MountPair::default();
            let now = if vertical { item.y } else { item.x };
            match offset {
                Some(offset) => start + offset - held,
                None => (now + size / 2.0).max(start).min(start + rail.length()) - size / 2.0,
            }
        }
        None => return Err(tr_fmt!("Unknown mounting point: {}", receiver)),
    };
    *(if vertical { &mut item.y } else { &mut item.x }) = place;
    item.seat_on(rail);
    if !item.seated_on(rail) {
        return Err(tr("The middle of the device would not be on the rail").into());
    }
    Ok(item)
}

/// A mounting point a handle can be put on ([`candidate_receivers`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub rail: u64,
    pub receiver: &'static str,
    /// The place on the `line`, mm from the start of the rail, as [`mount`] takes it.
    pub offset: Option<f32>,
    /// Where the handle comes to lie, as in [`MountPoint`].
    pub at: [f32; 3],
    /// How far that is from the position asked for, on the face, mm.
    pub distance: f32,
    /// `x`, `y` and `z` the device gets.
    pub place: [f32; 3],
}

/// The mounting points on the device's face within `reach` mm of the position `at` (x, y on
/// the face) that its `handle` can be put on: each is one [`mount`] accepts. First the points,
/// then the places on lines, which are never farther than the points of their rail; each
/// nearest first. The device needs not be in the enclosure yet.
pub fn candidate_receivers(e: &Enclosure, item: &PanelItem, handle: &str, at: [f32; 2], reach: f32) -> Vec<Candidate> {
    let mut found = Vec::new();
    if item.kind != ItemKind::Device {
        return found;
    }
    for rail in e.items.iter().filter(|r| r.kind == ItemKind::Rail && r.face == item.face && takes_rails(e, r)) {
        let vertical = !rail.horizontal();
        let (a, len) = (rail.center_line().0, rail.length());
        // The position along the rail from its start, and how far beside it.
        let (t, beside) = if vertical { (at[1] - a.y, at[0] - a.x) } else { (at[0] - a.x, at[1] - a.y) };
        if beside.hypot(t - t.clamp(0.0, len)) > reach || carried_by(e, rail.id, item.id) {
            continue;
        }
        let size = if vertical { item.h } else { item.w };
        let Some(held) = along(handle, size) else { return found };
        // On the line the middle of the device stays on the rail, and so does the handle.
        let (lo, hi) = ((held - size / 2.0).max(0.0), (len + held - size / 2.0).min(len));
        let line = (lo <= hi).then(|| (LINE, t.clamp(lo, hi)));
        for (receiver, to) in HANDLES.into_iter().filter_map(|key| Some((key, along(key, len)?))).chain(line) {
            let distance = beside.hypot(t - to);
            let offset = (receiver == LINE).then_some(to);
            if distance > reach {
                continue;
            }
            let Ok(placed) = clipped(item.clone(), rail, handle, receiver, offset) else { continue };
            let z = rail.z + rail.d;
            let at = if vertical { [a.x, a.y + to, z] } else { [a.x + to, a.y, z] };
            found.push(Candidate { rail: rail.id, receiver, offset, at, distance, place: [placed.x, placed.y, placed.z] });
        }
    }
    found.sort_by(|a, b| a.offset.is_some().cmp(&b.offset.is_some()).then(a.distance.total_cmp(&b.distance)));
    found
}

#[cfg(test)]
mod tests;
