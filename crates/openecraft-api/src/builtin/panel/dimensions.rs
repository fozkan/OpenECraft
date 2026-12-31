//! The commands of the dimensions of the panel layout ([`openecraft_core::panel::dimensions`]).

use super::face_arg;
use crate::builtin::common::{enclosure_index, num_in, NO_MAX};
use crate::params::Args;
use crate::Ctx;
use openecraft_core::geom::p;
use openecraft_core::graphics;
use openecraft_core::model::panel::DimensionEnd;
use openecraft_core::model::{DimKind, Project};
use openecraft_core::panel::{dimensions, Enclosure, EnclosureExt, Face, LayoutDimension, LayoutUnits};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

const KINDS: [(DimKind, &str); 3] = [(DimKind::Horizontal, "horizontal"), (DimKind::Vertical, "vertical"), (DimKind::Aligned, "aligned")];

fn kind_arg(a: &Args) -> Result<Option<DimKind>, String> {
    let kind = |text: &str| KINDS.into_iter().find(|(_, key)| *key == text).map(|(k, _)| k);
    a.str("kind").map(|text| kind(text).ok_or_else(|| tr_fmt!("Unknown kind of dimension: {} (horizontal, vertical or aligned)", text))).transpose()
}

fn dimension_json(prj: &Project, e: &Enclosure, d: &LayoutDimension) -> Value {
    let drawn = dimensions::drawn(prj, e, d);
    let end = |at: openecraft_core::geom::P, end: &DimensionEnd| json!({ "x": at.x, "y": at.y, "on": end.on });
    json!({
        "id": d.id,
        "face": e.face_key(d.face),
        "kind": KINDS.iter().find(|(k, _)| *k == d.kind).map(|(_, key)| key),
        "a": end(drawn.a, &d.a),
        "b": end(drawn.b, &d.b),
        "offset": d.offset,
        "length": graphics::dim_length(&drawn).abs(),
        "text": drawn.text,
    })
}

const FIRST: [&str; 4] = ["item", "point", "x1", "y1"];
const SECOND: [&str; 4] = ["other", "other_point", "x2", "y2"];

/// The end the arguments give: on a point of an item (0: of the face), or at a place.
fn end_arg(prj: &Project, e: &Enclosure, face: Face, a: &Args, [item, point, x, y]: [&str; 4]) -> Result<DimensionEnd, String> {
    let (x, y) = (num_in(a, x, -NO_MAX, NO_MAX)?, num_in(a, y, -NO_MAX, NO_MAX)?);
    match (a.int(item), x, y) {
        (None, Some(x), Some(y)) => Ok(DimensionEnd { at: p(x, y), on: None }),
        (Some(id), None, None) => {
            if id != 0 && e.item(id as u64).is_none() {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", id)));
            }
            let key = a.str(point).unwrap_or("top_left");
            dimensions::end_on(&prj.parts, e, face, id as u64, key).ok_or_else(|| tr_fmt!("Item {} has no point {}", id, key))
        }
        _ => Err(tr("Each end of a dimension needs a place (x and y) or an item").into()),
    }
}

fn apart(prj: &Project, e: &Enclosure, d: &LayoutDimension) -> Result<(), String> {
    let length = graphics::dim_length(&dimensions::drawn(prj, e, d)).abs();
    if length < 0.05 { Err(tr("The two ends of the dimension have no distance in its direction").into()) } else { Ok(()) }
}

fn position(e: &Enclosure, a: &Args) -> Result<usize, String> {
    let id = a.int("id").unwrap_or(0) as u64;
    e.face_dimensions.iter().position(|d| d.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No dimension {}", id)))
}

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let e = &prj.layout.enclosures[enclosure_index(prj, a.req("enclosure"))?];
    Ok(json!({ "units": prj.layout.units.key(), "dimensions": e.face_dimensions.iter().map(|d| dimension_json(prj, e, d)).collect::<Vec<_>>() }))
}

pub(super) fn add(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let e = &prj.layout.enclosures[ei];
        let face = face_arg(e, a, "face")?.unwrap_or_default();
        if !e.faces().contains(&face) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face: {}", a.str("face").unwrap_or("plate"))));
        }
        let mut d = LayoutDimension {
            face,
            kind: kind_arg(a)?.unwrap_or_default(),
            a: end_arg(prj, e, face, a, FIRST)?,
            b: end_arg(prj, e, face, a, SECOND)?,
            offset: num_in(a, "offset", -NO_MAX, NO_MAX)?.unwrap_or(30.0),
            ..Default::default()
        };
        apart(prj, e, &d)?;
        d.id = prj.new_id();
        prj.layout.enclosures[ei].face_dimensions.push(d.clone());
        Ok(dimension_json(prj, &prj.layout.enclosures[ei], &d))
    })
}

pub(super) fn edit(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let i = position(&prj.layout.enclosures[ei], a)?;
        let e = &prj.layout.enclosures[ei];
        let mut d = e.face_dimensions[i].clone();
        for (end, names) in [(&mut d.a, FIRST), (&mut d.b, SECOND)] {
            if names.iter().any(|n| a.value(n).is_some()) {
                *end = end_arg(prj, e, d.face, a, names)?;
            }
        }
        if let Some(kind) = kind_arg(a)? {
            d.kind = kind;
        }
        if let Some(offset) = num_in(a, "offset", -NO_MAX, NO_MAX)? {
            d.offset = offset;
        }
        apart(prj, e, &d)?;
        prj.layout.enclosures[ei].face_dimensions[i] = d;
        let e = &prj.layout.enclosures[ei];
        Ok(dimension_json(prj, e, &e.face_dimensions[i]))
    })
}

pub(super) fn delete(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let i = position(&prj.layout.enclosures[ei], a)?;
        let d = prj.layout.enclosures[ei].face_dimensions.remove(i);
        Ok(json!({ "deleted": d.id }))
    })
}

pub(super) fn set_units(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let units = LayoutUnits::from_key(a.req("units")).ok_or_else(|| tr_fmt!("Unknown units: {} (mm, in or fraction)", a.req("units")))?;
    ctx.edit(|prj| {
        prj.layout.units = units;
        Ok(json!({ "units": units.key() }))
    })
}
