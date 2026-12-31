//! Dimensions drawn on the faces of an enclosure ([`LayoutDimension`]): where their ends are now,
//! the points they snap to and the dimension of a page they are drawn as. An end put on a point of
//! an item (or of the face) follows it: the corners, edge middles and the middle of every item, and
//! the handles and mounting points of [`pairs`].

use super::constraints::point_on;
use super::{face_point, pairs, point_on_face, snap, Enclosure, EnclosureExt, Face, PanelItem};
use crate::geom::{p, P};
use crate::model::panel::{ConstraintRef, DimensionEnd, LayoutDimension};
use crate::model::{DimKind, Dimension, Project};
use crate::parts::Part;

/// Where the point an end follows is on `face`; `None` without one or while it does not exist.
/// A point of an item that went to another face is seen from `face`.
fn followed(parts: &[Part], e: &Enclosure, face: Face, end: &DimensionEnd) -> Option<P> {
    let on = end.on.as_ref()?;
    if on.item == 0 {
        return pairs::face_points(e, face).into_iter().find(|m| m.key == on.point).map(|m| p(m.at[0], m.at[1]));
    }
    let item = e.item(on.item)?;
    // Every item has the nine points of its outline here, a rail or duct too.
    let corner = pairs::surface_points(item.rect(), item.z).into_iter().find(|m| m.key == on.point);
    let at = corner.map(|m| m.at).or_else(|| point_on(parts, item, &on.point))?;
    let at = if item.face == face { at } else { point_on_face(e, face, face_point(e, item.face, at)) };
    Some(p(at[0], at[1]))
}

/// Where an end of a dimension on `face` is now.
pub fn place(parts: &[Part], e: &Enclosure, face: Face, end: &DimensionEnd) -> P {
    followed(parts, e, face, end).unwrap_or(end.at)
}

/// The dimension between the present places of its ends, in the coordinates of its face; its
/// text is the measured length in the units of the layout.
pub fn drawn(prj: &Project, e: &Enclosure, d: &LayoutDimension) -> Dimension {
    let [a, b] = [&d.a, &d.b].map(|end| place(&prj.parts, e, d.face, end));
    let length = match d.kind {
        DimKind::Horizontal => (b.x - a.x).abs(),
        DimKind::Vertical => (b.y - a.y).abs(),
        DimKind::Aligned => a.dist(b),
    };
    Dimension { id: d.id, kind: d.kind, a, b, offset: d.offset, text: prj.layout.units.dimension(length), ..Default::default() }
}

/// The points on a face near `q`, in reach of `reach`: those of the items `shown` on it, of its
/// mounting area, and the corners of its outline.
fn points_near(parts: &[Part], e: &Enclosure, face: Face, shown: &dyn Fn(&PanelItem) -> bool, q: P, reach: f32) -> Vec<DimensionEnd> {
    let end = |item: u64, m: pairs::MountPoint| DimensionEnd { at: p(m.at[0], m.at[1]), on: Some(ConstraintRef { item, point: m.key.into_owned() }) };
    let mut found = Vec::new();
    for item in e.items.iter().filter(|i| i.face == face && shown(i) && i.rect().expand(reach).contains(q)) {
        found.extend(pairs::surface_points(item.rect(), item.z).into_iter().map(|m| end(item.id, m)));
        let others = pairs::handles(item, item.rail_vertical, parts).into_iter().chain(pairs::receivers(item, parts));
        found.extend(others.filter(|m| m.to.is_none() && !pairs::SURFACE.contains(&m.key.as_ref())).map(|m| end(item.id, m)));
    }
    found.extend(pairs::face_points(e, face).into_iter().map(|m| end(0, m)));
    let (m, (w, h)) = (e.face_offset(face), e.view_size(face));
    found.extend([p(0.0, 0.0), p(w, 0.0), p(0.0, h), p(w, h)].map(|q| DimensionEnd { at: q - m, on: None }));
    found.retain(|x| x.at.dist(q) <= reach);
    found
}

/// The end of a dimension put at `q` on a face: on the nearest point within `reach`, else on
/// the grid.
pub fn end_at(parts: &[Part], e: &Enclosure, face: Face, shown: &dyn Fn(&PanelItem) -> bool, q: P, reach: f32) -> DimensionEnd {
    let nearest = points_near(parts, e, face, shown, q, reach).into_iter().min_by(|a, b| a.at.dist(q).total_cmp(&b.at.dist(q)));
    nearest.unwrap_or_else(|| DimensionEnd { at: p(snap(q.x), snap(q.y)), on: None })
}

/// The end on the point `key` of an item, or with item 0 of the face; `None` where there is none.
pub fn end_on(parts: &[Part], e: &Enclosure, face: Face, item: u64, key: &str) -> Option<DimensionEnd> {
    let mut end = DimensionEnd { at: P::default(), on: Some(ConstraintRef { item, point: key.into() }) };
    end.at = followed(parts, e, face, &end)?;
    Some(end)
}

/// The ends that follow one of the items stay where they are: the items are about to go.
/// Without the `parts` those on drill holes are left as they are.
pub fn release(e: &mut Enclosure, parts: &[Part], ids: &[u64]) {
    if e.face_dimensions.is_empty() {
        return;
    }
    let mut dimensions = std::mem::take(&mut e.face_dimensions);
    for d in &mut dimensions {
        let face = d.face;
        for end in [&mut d.a, &mut d.b] {
            if end.on.as_ref().is_some_and(|on| on.item != 0 && ids.contains(&on.item)) {
                if let Some(at) = followed(parts, e, face, end) {
                    *end = DimensionEnd { at, on: None };
                }
            }
        }
    }
    e.face_dimensions = dimensions;
}

#[cfg(test)]
mod tests;
