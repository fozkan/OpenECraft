//! The kinds of panel items and of mounting planes as a table (roadmap 2.26,
//! `docs/architecture/layout-3d.md`, "Item and plane type registry"): what an item can be
//! held at, what it carries and which surfaces a space has to mount on. The rules of the
//! mounting points ([`super::pairs`]) and the choices of the editor read it.

use super::{plane_of, Enclosure, EnclosureExt, Face, ItemKind, PanelItem, PlaneKind};
use ItemKind::{Accessory, Busbar, Cutout, Device, Duct, MountingPlate, Rail};

/// What a handle or a mounting point is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKind {
    /// A rail, or the clip of a device for one.
    Rail,
    /// A surface: a face, the front of an item, or the back of one.
    Surface,
    /// A drill hole or a mounting point of a part.
    Hole,
}

impl PointKind {
    /// Whether a handle of this kind can be put on a mounting point of the kind `receiver`.
    pub fn fits(self, receiver: PointKind) -> bool {
        (self == PointKind::Rail) == (receiver == PointKind::Rail)
    }
}

/// What a kind of item is for mounting.
#[derive(Debug)]
pub struct ItemType {
    pub kind: ItemKind,
    /// Its name in the answers of the commands.
    pub key: &'static str,
    /// The handles its items have.
    pub handles: &'static [PointKind],
    /// The mounting points its items have.
    pub receivers: &'static [PointKind],
    /// The kinds of items those take.
    pub carries: &'static [ItemKind],
}

const PLATE: &[PointKind] = &[PointKind::Surface, PointKind::Hole];
const BACK: &[PointKind] = &[PointKind::Surface];

/// An opening is cut, not mounted: a cutout has no handles.
pub const ITEM_TYPES: [ItemType; 7] = [
    ItemType { kind: Device, key: "device", handles: &[PointKind::Rail, PointKind::Surface, PointKind::Hole], receivers: PLATE, carries: &[Device, Accessory] },
    ItemType { kind: Rail, key: "rail", handles: BACK, receivers: &[PointKind::Rail], carries: &[Device] },
    ItemType { kind: Duct, key: "duct", handles: BACK, receivers: &[], carries: &[] },
    ItemType { kind: Busbar, key: "busbar", handles: BACK, receivers: &[], carries: &[] },
    ItemType { kind: Cutout, key: "cutout", handles: &[], receivers: &[], carries: &[] },
    ItemType { kind: Accessory, key: "accessory", handles: PLATE, receivers: PLATE, carries: &[Device, Accessory] },
    ItemType { kind: MountingPlate, key: "mounting_plate", handles: PLATE, receivers: PLATE, carries: &[Device, Rail, Duct, Busbar, Accessory, MountingPlate] },
];

/// What a kind of mounting plane is for mounting.
#[derive(Debug)]
pub struct PlaneType {
    pub kind: PlaneKind,
    /// Its sides take items.
    pub carries: bool,
}

pub const PLANE_TYPES: [PlaneType; 4] = [
    PlaneType { kind: PlaneKind::Plate, carries: true },
    PlaneType { kind: PlaneKind::Partition, carries: true },
    PlaneType { kind: PlaneKind::SwingFrame, carries: true },
    PlaneType { kind: PlaneKind::Barrier, carries: false },
];

/// The row of a kind of item.
pub fn item_type(kind: ItemKind) -> &'static ItemType {
    // The tests hold that every kind has a row.
    ITEM_TYPES.iter().find(|t| t.kind == kind).unwrap_or(&ITEM_TYPES[0])
}

/// Whether an item can be mounted on the points of the kind `on` of another one.
pub fn carries(support: &PanelItem, on: PointKind, item: &PanelItem) -> bool {
    let has = item_type(support.kind);
    has.receivers.contains(&on) && has.carries.contains(&item.kind)
}

/// Whether items can be mounted on a face: not on a barrier.
pub fn takes_items(e: &Enclosure, face: Face) -> bool {
    plane_of(e, face).is_none_or(|pl| PLANE_TYPES.iter().any(|t| t.kind == pl.kind && t.carries))
}

/// The faces of an enclosure items can be mounted on, for the user to choose from.
pub fn mounting_faces(e: &Enclosure) -> Vec<Face> {
    e.faces().into_iter().filter(|f| takes_items(e, *f)).collect()
}

/// A surface with mounting points that is there without being drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoPlane<'a> {
    Face(Face),
    /// The front of an item.
    Front(&'a PanelItem),
}

/// The surfaces on a face of an enclosure: the face itself and the fronts of the items on it.
pub fn auto_planes(e: &Enclosure, face: Face) -> impl Iterator<Item = AutoPlane<'_>> {
    let fronts = e.items.iter().filter(move |i| i.face == face && item_type(i.kind).receivers.contains(&PointKind::Surface));
    takes_items(e, face).then_some(AutoPlane::Face(face)).into_iter().chain(fronts.map(AutoPlane::Front))
}

#[cfg(test)]
mod tests;
