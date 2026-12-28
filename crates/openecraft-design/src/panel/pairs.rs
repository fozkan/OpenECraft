//! Handles and mounting points (roadmap 2.26, `docs/architecture/layout-3d.md`): the points
//! an item can be held at, those a rail, a face or another item offers, and mounting an item by
//! a pair of them. The points are derived from the items and the data of their parts; an item
//! keeps the keys of the pair it was mounted by ([`PanelItem::pair`]). A device on a rail is
//! left clipped onto it ([`PanelItem::seated_on`]), so all that reads rail devices sees it like
//! any other.

use super::part_points::{self, PointRole};
use super::types::{self, AutoPlane, PointKind};
use super::{can_mount, carry_mounts, mounting::carried_by, mounting_area, snap_to_rail, support, tech_number, Enclosure, Face, ItemKind, PanelItem};
use crate::geom::{P, R};
use crate::model::panel::MountPair;
use crate::parts::Part;
use openecraft_i18n::{tr, tr_fmt};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// Keys of a rail's mounting points: anywhere along it, its left or top end, its middle and
/// its right or bottom end.
pub const RECEIVERS: [&str; 4] = [LINE, START, CENTER, END];
/// Keys of a device's handles on a rail: the points of its rail clip at its left or top edge,
/// in its middle and at its right or bottom edge.
pub const HANDLES: [&str; 3] = [START, CENTER, END];
pub const LINE: &str = "line";
pub const START: &str = "start";
pub const CENTER: &str = "center";
pub const END: &str = "end";
/// Keys of the nine points of a surface as it is seen: its corners, the middles of its edges
/// and its middle, row by row. As handles they are on the back of an item, as mounting points
/// on a face or on the front of an item.
pub const SURFACE: [&str; 9] = ["top_left", "top", "top_right", "left", "middle", "right", "bottom_left", "bottom", "bottom_right"];
/// The key of a drill hole is this and its number in the part's data, from 1.
const HOLE: &str = "hole";

const TOLERANCE: f32 = 0.01;

/// What the point with a key is part of; `None` for a key no point has.
pub fn kind_of(key: &str) -> Option<PointKind> {
    if RECEIVERS.contains(&key) {
        return Some(PointKind::Rail);
    }
    if SURFACE.contains(&key) {
        return Some(PointKind::Surface);
    }
    if part_points::is_key(key) {
        return Some(PointKind::Hole);
    }
    key.strip_prefix(HOLE)?.parse::<usize>().is_ok_and(|n| n > 0).then_some(PointKind::Hole)
}

/// A handle or mounting point: a point, or a line from `at` to `to`; x to the right and y
/// down on the face, z away from it, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct MountPoint {
    pub key: Cow<'static, str>,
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

/// The nine points of a rectangle at the height `z`.
pub(super) fn surface_points(r: R, z: f32) -> Vec<MountPoint> {
    let (c, x, y) = (r.center(), [r.min.x, r.max.x], [r.min.y, r.max.y]);
    let places = [y[0], c.y, y[1]].into_iter().flat_map(|y| [x[0], c.x, x[1]].map(|x| [x, y, z]));
    SURFACE.into_iter().zip(places).map(|(key, at)| MountPoint { key: key.into(), at, to: None }).collect()
}

/// The drill holes of the item's part at the height `z`.
fn hole_points(item: &PanelItem, parts: &[Part], z: f32) -> Vec<MountPoint> {
    let places = crate::production::part_hole_places(item, parts).map(|(_, places)| places).unwrap_or_default();
    places.into_iter().zip(1..).map(|(q, n)| MountPoint { key: format!("{HOLE}{n}").into(), at: [q.x, q.y, z], to: None }).collect()
}

/// The handles of an item: those of its rail clip on a rail that runs `vertical` or across
/// (devices), the nine points of its back, the drill holes and the handles of its part.
pub fn handles(item: &PanelItem, vertical: bool, parts: &[Part]) -> Vec<MountPoint> {
    let has = types::item_type(item.kind).handles;
    let mut points = Vec::new();
    if has.contains(&PointKind::Rail) {
        let anchor = item.rail_anchor_for(vertical);
        let z = item.z + item.rail_mount.clip_on;
        let len = if vertical { item.h } else { item.w };
        points.extend(HANDLES.into_iter().filter_map(|key| {
            let at = along(key, len)?;
            Some(MountPoint { key: key.into(), at: if vertical { [anchor.x, item.y + at, z] } else { [item.x + at, anchor.y, z] }, to: None })
        }));
    }
    if has.contains(&PointKind::Surface) {
        points.extend(surface_points(item.rect(), item.z));
    }
    if has.contains(&PointKind::Hole) {
        points.extend(hole_points(item, parts, item.z));
        points.extend(part_points::of(item, parts, PointRole::Handle));
    }
    points
}

/// The mounting points of an item: those along a rail, the nine points of the front of a
/// mounting plate, a device or an accessory, the drill holes and the mounting points of its part.
pub fn receivers(item: &PanelItem, parts: &[Part]) -> Vec<MountPoint> {
    let has = types::item_type(item.kind).receivers;
    let z = item.z + item.d;
    let mut points = Vec::new();
    if has.contains(&PointKind::Rail) {
        let (a, b) = item.center_line();
        points.push(MountPoint { key: LINE.into(), at: [a.x, a.y, z], to: Some([b.x, b.y, z]) });
        points.extend(HANDLES.into_iter().filter_map(|key| {
            let t = along(key, 1.0)?;
            Some(MountPoint { key: key.into(), at: [a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, z], to: None })
        }));
    }
    if has.contains(&PointKind::Surface) {
        points.extend(surface_points(item.rect(), z));
    }
    if has.contains(&PointKind::Hole) {
        points.extend(hole_points(item, parts, z));
        points.extend(part_points::of(item, parts, PointRole::Receiver));
    }
    points
}

/// The mounting points of a face: the nine of the area items can be mounted in
/// ([`mounting_area`]); none on a face that takes no items.
pub fn face_points(e: &Enclosure, face: Face) -> Vec<MountPoint> {
    if types::takes_items(e, face) { surface_points(mounting_area(e, face), 0.0) } else { Vec::new() }
}

/// Whether the points of the item's pair lie on each other; `None` for an item without one.
pub fn holds(e: &Enclosure, item: &PanelItem, parts: &[Part]) -> Option<bool> {
    check(e, item, Some(parts))
}

/// [`holds`]; without the parts `None` too where that hangs on a drill hole.
fn check(e: &Enclosure, item: &PanelItem, parts: Option<&[Part]>) -> Option<bool> {
    if item.pair.is_empty() {
        return None;
    }
    let (Some(held), Some(on)) = (kind_of(&item.pair.handle), kind_of(&item.pair.receiver)) else { return Some(false) };
    let support = e.item(item.mounted_on);
    let fits = held.fits(on)
        && match support {
            Some(s) => s.face == item.face && types::item_type(s.kind).receivers.contains(&on) && (on != PointKind::Rail || item.seated_on(s)),
            None => item.mounted_on == 0 && on == PointKind::Surface,
        };
    if !fits {
        return Some(false);
    }
    if parts.is_none() && [held, on].contains(&PointKind::Hole) {
        return None;
    }
    let parts = parts.unwrap_or_default();
    let offered = support.map_or_else(|| face_points(e, item.face), |s| receivers(s, parts));
    let handle = handles(item, item.rail_vertical, parts).into_iter().find(|h| h.key == item.pair.handle);
    let receiver = offered.into_iter().find(|r| r.key == item.pair.receiver && r.to.is_none());
    let (Some(h), Some(r)) = (handle, receiver) else { return Some(false) };
    // How far an item stands off its face (standoffs) or is let into it is its own.
    let axes = if support.is_some() { 3 } else { 2 };
    Some((0..axes).all(|k| (h.at[k] - r.at[k]).abs() < TOLERANCE))
}

/// The item was put on a point of its face: a rail that happens to be there does not carry it.
pub fn on_face_point(item: &PanelItem) -> bool {
    item.mounted_on == 0 && kind_of(&item.pair.receiver).is_some_and(|on| on != PointKind::Rail)
}

/// The item is on a point of a face or of another item, not of a rail: it is not to snap to
/// anything else there.
pub(super) fn on_surface_point(e: &Enclosure, item: &PanelItem) -> bool {
    kind_of(&item.pair.receiver) != Some(PointKind::Rail) && check(e, item, None) == Some(true)
}

/// Forgets the pair of an item that was moved off it.
pub fn drop_broken(e: &Enclosure, item: &mut PanelItem, parts: &[Part]) {
    if holds(e, item, parts) == Some(false) {
        item.pair = MountPair::default();
    }
}

/// [`drop_broken`] where the parts are not at hand: a pair with a drill hole stays unless the
/// item is on another kind of support now.
pub(super) fn drop_moved(e: &Enclosure, item: &mut PanelItem) {
    if check(e, item, None) == Some(false) {
        item.pair = MountPair::default();
    }
}

/// Forgets a pair with a drill hole: of an item that was turned.
pub(super) fn drop_hole(item: &mut PanelItem) {
    if [&item.pair.handle, &item.pair.receiver].into_iter().any(|key| kind_of(key) == Some(PointKind::Hole)) {
        item.pair = MountPair::default();
    }
}

/// [`drop_broken`] for the items `ids` of the enclosure, after they were moved.
pub fn release_moved(e: &mut Enclosure, ids: &[u64], parts: &[Part]) {
    for i in 0..e.items.len() {
        if ids.contains(&e.items[i].id) && holds(e, &e.items[i], parts) == Some(false) {
            e.items[i].pair = MountPair::default();
        }
    }
}

/// [`release_moved`] where the parts are not at hand: a pair with a drill hole ends when the
/// item is not where it was `before` on its support.
pub(super) fn release_carried(e: &mut Enclosure, before: &[PanelItem], ids: &BTreeSet<u64>) {
    let place = |items: &[PanelItem], item: &PanelItem| {
        let on = items.iter().find(|s| s.id == item.mounted_on).map_or([0.0; 3], |s| [s.x, s.y, s.z + s.d]);
        [item.x - on[0], item.y - on[1], item.z - on[2]]
    };
    for i in 0..e.items.len() {
        let item = &e.items[i];
        if item.pair.is_empty() || !ids.contains(&item.id) {
            continue;
        }
        let stays = check(e, item, None).unwrap_or_else(|| {
            before.iter().find(|b| b.id == item.id).is_none_or(|b| {
                let (old, new) = (place(before, b), place(&e.items, item));
                b.mounted_on == item.mounted_on && old.iter().zip(new).all(|(a, b)| (a - b).abs() < TOLERANCE)
            })
        });
        if !stays {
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

/// Mounts the item `id` so that its handle lies on the mounting point `receiver` of its
/// support; what is mounted on the item moves along.
///
/// A handle of its rail clip clips a device onto the rail `support` (the nearest one by
/// default). On the `line` the handle goes `offset` mm from the start of the rail, or the
/// device to the place on the rail nearest to where it is, and no pair is kept: it can be moved
/// along the rail.
///
/// Any other handle puts the item on a point of the item `support` or, with 0, of the face it
/// is on; by default of what it is mounted on already.
pub fn mount(e: &mut Enclosure, parts: &[Part], id: u64, support: Option<u64>, handle: &str, receiver: &str, offset: Option<f32>) -> Result<(), String> {
    let find = |id: u64| e.item(id).cloned().ok_or_else(|| tr_fmt!("No item {}", id));
    let item = find(id)?;
    let held = kind_of(handle).filter(|_| handle != LINE).ok_or_else(|| tr_fmt!("Unknown handle: {}", handle))?;
    let on = kind_of(receiver).ok_or_else(|| tr_fmt!("Unknown mounting point: {}", receiver))?;
    if !held.fits(on) {
        return Err(tr_fmt!("The handle {} does not fit on the mounting point {}", handle, receiver));
    }
    if held == PointKind::Rail {
        if !types::item_type(item.kind).handles.contains(&held) {
            return Err(tr("Only devices are mounted on a rail").into());
        }
        let rail = match support {
            Some(rail) => find(rail)?,
            None => nearest_rail(e, &item).and_then(|r| e.item(r)).cloned().ok_or_else(|| tr("There is no mounting rail on the face of the device").to_string())?,
        };
        if !types::carries(&rail, on, &item) || !can_mount(e, id, rail.id) || !takes_rails(e, &rail) {
            return Err(tr("Invalid mounting parent").into());
        }
        let item = clipped(item, &rail, handle, receiver, offset)?;
        put(e, item);
        return Ok(());
    }
    if offset.is_some() {
        return Err(tr("Only a place on the line of the rail takes an offset").into());
    }
    let support = match support {
        Some(0) => None,
        Some(support) => Some(find(support)?),
        None => e.item(item.mounted_on).filter(|s| types::carries(s, PointKind::Surface, &item)).cloned(),
    };
    let taken = support.as_ref().map_or_else(|| types::takes_items(e, item.face), |s| can_mount(e, id, s.id) && types::carries(s, on, &item));
    if !taken {
        return Err(tr("Invalid mounting parent").into());
    }
    let handle = handles(&item, false, parts).into_iter().find(|h| h.key == handle).ok_or_else(|| tr_fmt!("Unknown handle: {}", handle))?;
    let offered = support.as_ref().map_or_else(|| face_points(e, item.face), |s| receivers(s, parts));
    let receiver = offered.into_iter().find(|r| r.key == receiver).ok_or_else(|| tr_fmt!("Unknown mounting point: {}", receiver))?;
    let on_face = on_face(e, &item, parts);
    let area = support.as_ref().map_or_else(|| mounting_area(e, item.face), PanelItem::rect);
    let item = placed(item, support.as_ref().map(|s| s.id), area, on_face, &handle, &receiver).ok_or_else(|| tr("The middle of the item would not be on its support").to_string())?;
    put(e, item);
    Ok(())
}

/// Puts an item that was moved off the surface it was mounted on back on the face, or on a rail
/// it lies over now: its middle was on its support at `from` and is beside it. An item its
/// support only holds at its side stays with it, and so does one on a rail.
pub fn leave_support(e: &mut Enclosure, parts: &[Part], id: u64, from: P) {
    let Some(mut item) = e.item(id).cloned() else { return };
    let Some(on) = e.item(item.mounted_on).filter(|s| s.kind != ItemKind::Rail).map(|s| s.rect().expand(TOLERANCE)) else { return };
    if !on.contains(from) || on.contains(item.center()) {
        return;
    }
    item.z = on_face(e, &item, parts);
    (item.mounted_on, item.mounting_explicit) = (0, false);
    item.pair = MountPair::default();
    snap_to_rail(e, &mut item);
    put(e, item);
}

/// Writes a mounted item; what is mounted on it moves along.
fn put(e: &mut Enclosure, mut item: PanelItem) {
    let before = e.items.clone();
    let id = item.id;
    // The pair is new: the item was not moved off it.
    let pair = std::mem::take(&mut item.pair);
    if let Some(it) = e.items.iter_mut().find(|i| i.id == id) {
        *it = item;
    }
    carry_mounts(e, &before, &[id]);
    if let Some(it) = e.items.iter_mut().find(|i| i.id == id) {
        it.pair = pair;
    }
}

/// How far from its face an item is when it is mounted on it: a device lies on it, any other
/// item keeps its distance (a rail on standoffs), and one that comes from another item gets the
/// distance its part is let into the face by.
fn on_face(e: &Enclosure, item: &PanelItem, parts: &[Part]) -> f32 {
    if item.kind == ItemKind::Device {
        return 0.0;
    }
    if support(e, item).is_none() {
        return item.z;
    }
    let part = parts.iter().find(|p| p.number == item.part).or_else(|| crate::parts::catalog().iter().find(|p| p.number == item.part));
    -part.filter(|_| item.kind == ItemKind::Accessory).and_then(|p| tech_number(p, "Outside")).unwrap_or(0.0)
}

/// The item with its handle on the mounting point of the item `support`, or of its face at the
/// height `on_face`; `None` where its middle would not be in the `area` of the support, except on
/// a point its part has there for it.
fn placed(mut item: PanelItem, support: Option<u64>, area: R, on_face: f32, handle: &MountPoint, receiver: &MountPoint) -> Option<PanelItem> {
    item.x += receiver.at[0] - handle.at[0];
    item.y += receiver.at[1] - handle.at[1];
    if !part_points::is_key(&receiver.key) && !area.expand(TOLERANCE).contains(item.center()) {
        return None;
    }
    // A handle in front of the back of the item says how far that is let in.
    let depth = handle.at[2] - item.z;
    item.z = if support.is_some() { receiver.at[2] - depth } else if depth.abs() > TOLERANCE { -depth } else { on_face };
    item.mounted_on = support.unwrap_or(0);
    item.mounting_explicit = support.is_some();
    (item.seated_on_rail, item.rail_vertical) = (false, false);
    item.pair = MountPair { handle: handle.key.to_string(), receiver: receiver.key.to_string() };
    Some(item)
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
    /// The rail or the other item it is on, 0 for the face.
    pub support: u64,
    pub receiver: Cow<'static, str>,
    /// The place on the `line`, mm from the start of the rail, as [`mount`] takes it.
    pub offset: Option<f32>,
    /// Where the handle comes to lie, as in [`MountPoint`].
    pub at: [f32; 3],
    /// How far that is from the position asked for, on the face, mm.
    pub distance: f32,
    /// `x`, `y` and `z` the item gets.
    pub place: [f32; 3],
}

/// The mounting points on the item's face within `reach` mm of the position `at` (x, y on
/// the face) that its `handle` can be put on: each is one [`mount`] accepts. First the points,
/// then the places on lines, which are never farther than the points of their rail; each
/// nearest first. The item needs not be in the enclosure yet.
pub fn candidate_receivers(e: &Enclosure, parts: &[Part], item: &PanelItem, handle: &str, at: [f32; 2], reach: f32) -> Vec<Candidate> {
    let mut found = match kind_of(handle) {
        Some(PointKind::Rail) => on_rails(e, item, handle, at, reach),
        Some(_) => on_surfaces(e, parts, item, handle, at, reach),
        None => Vec::new(),
    };
    found.sort_by(|a, b| a.offset.is_some().cmp(&b.offset.is_some()).then(a.distance.total_cmp(&b.distance)));
    found
}

fn on_rails(e: &Enclosure, item: &PanelItem, handle: &str, at: [f32; 2], reach: f32) -> Vec<Candidate> {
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
            found.push(Candidate { support: rail.id, receiver: receiver.into(), offset, at, distance, place: [placed.x, placed.y, placed.z] });
        }
    }
    found
}

fn on_surfaces(e: &Enclosure, parts: &[Part], item: &PanelItem, handle: &str, at: [f32; 2], reach: f32) -> Vec<Candidate> {
    let mut found = Vec::new();
    let Some(handle) = handles(item, false, parts).into_iter().find(|h| h.key == handle) else { return found };
    let on_face = on_face(e, item, parts);
    // The points a part brings may lie beside its item.
    let beside = parts.iter().any(|p| !p.mounting_data.points.is_empty());
    for plane in types::auto_planes(e, item.face) {
        let (on, area) = match plane {
            AutoPlane::Face(face) => (None, mounting_area(e, face)),
            AutoPlane::Front(s) => (Some(s), s.rect()),
        };
        let near = area.expand(reach).contains(crate::geom::p(at[0], at[1])) || beside && on.is_some();
        if !near || on.is_some_and(|s| !types::carries(s, PointKind::Surface, item) || carried_by(e, s.id, item.id)) {
            continue;
        }
        for point in on.map_or_else(|| face_points(e, item.face), |s| receivers(s, parts)) {
            let distance = (point.at[0] - at[0]).hypot(point.at[1] - at[1]);
            if distance > reach {
                continue;
            }
            let Some(it) = placed(item.clone(), on.map(|s| s.id), area, on_face, &handle, &point) else { continue };
            let z = it.z + handle.at[2] - item.z;
            found.push(Candidate { support: it.mounted_on, receiver: point.key, offset: None, at: [point.at[0], point.at[1], z], distance, place: [it.x, it.y, it.z] });
        }
    }
    found
}

#[cfg(test)]
mod tests;
