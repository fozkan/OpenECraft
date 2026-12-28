//! The mounting points and placement areas a part brings (roadmap 4.5, `docs/architecture/layout-3d.md`):
//! the handles and mounting points of [`super::pairs`] its maker gives it in the mounting data
//! ([`crate::parts::PartPoint`]), turned with the item.

use super::pairs::{surface_points, MountPoint};
use super::PanelItem;
use crate::geom::{p, R};
use crate::parts::{catalog, variant::resolve, Part};
use crate::production::{part_of, turned_with};
pub use crate::parts::PointRole;

/// Before the name of a point in its key.
const POINT: &str = "point:";
/// Before the name of a placement area in the keys of its nine points (`area:base:top_left`).
const AREA: &str = "area:";

/// Whether the key is one of a point of a part.
pub fn is_key(key: &str) -> bool {
    named(key).is_some()
}

/// The name in the key of a point of a part, for an area with the key of the one of its nine
/// points ([`super::pairs::SURFACE`]).
pub fn named(key: &str) -> Option<(&str, Option<&str>)> {
    let area = || key.strip_prefix(AREA)?.rsplit_once(':').filter(|(_, at)| super::pairs::SURFACE.contains(at));
    let point = key.strip_prefix(POINT).map(|name| (name, None));
    point.or_else(|| area().map(|(name, at)| (name, Some(at)))).filter(|(name, _)| !name.is_empty())
}

/// The points of the role `role` the part of the item has.
pub fn of(item: &PanelItem, parts: &[Part], role: PointRole) -> Vec<MountPoint> {
    let Some(part) = part_of(item, parts) else { return Vec::new() };
    let part = &*resolve(part, &|n| parts.iter().chain(catalog()).find(|p| p.number == n));
    let place = |[x, y, z]: [f32; 3]| {
        let q = turned_with(item, part, p(x, y));
        [q.x, q.y, item.z + z]
    };
    let mut out = Vec::new();
    for pt in part.mounting_data.points.iter().filter(|pt| pt.role == role) {
        let [x, y, z] = pt.at;
        match pt.size {
            None => out.push(MountPoint { key: format!("{POINT}{}", pt.name).into(), at: place(pt.at), to: None }),
            Some([w, h]) => out.extend(
                surface_points(R { min: p(x, y), max: p(x + w, y + h) }, z).into_iter().map(|q| MountPoint { key: format!("{AREA}{}:{}", pt.name, q.key).into(), at: place(q.at), to: None }),
            ),
        }
    }
    out
}

#[cfg(test)]
mod tests;
