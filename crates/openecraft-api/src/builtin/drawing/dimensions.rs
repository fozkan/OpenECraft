//! The commands of the dimensions drawn on a page ([`Dimension`], roadmap F02.11).

use super::{on_page, raw_points};
use crate::builtin::common::{drawable, num_in, page_index, NO_MAX};
use crate::params::{optional, Args, Kind, Param};
use openecraft_core::geom::P;
use openecraft_core::graphics;
use openecraft_core::model::{DimEnd, DimKind, Dimension, Project};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub(super) const OFFSET: Param = optional("offset", Kind::Num, tr_const!("Distance of the line from the points in mm, 8 by default: above a distance to the right, negative below. Radius and diameter: how far the line goes on outside the circle, negative for the text inside. Angle: the radius of the arc, negative for the angle above 180°"));
pub(super) const TEXT: Param = optional("text", Kind::Str, tr_const!("Shown instead of the measured value; empty: the measured value"));
pub(super) const PREFIX: Param = optional("prefix", Kind::Str, tr_const!("Text before the measured value, e.g. 4 x"));
pub(super) const SUFFIX: Param = optional("suffix", Kind::Str, tr_const!("Text after the measured value, e.g. a tolerance"));
pub(super) const END: Param = optional("end", Kind::Str, tr_const!("What the line ends with: filled, closed, open, oblique, dot or none"));
pub(super) const SCALE: Param = optional("scale", Kind::Num, tr_const!("Real length per millimetre on the page; the drawing scale of the page by default"));
pub(super) const DECIMALS: Param = optional("decimals", Kind::Int, tr_const!("Decimal places of the value, 0 to 4"));
pub(super) const UNIT: Param = optional("unit", Kind::Str, tr_const!("Unit written after the value; not of an angle"));
pub(super) const LAYER: Param = optional("layer", Kind::Str, tr_const!("Layer name, as listed (empty: the default layer); without it a new dimension lands on the layer for new dimensions and a changed one keeps its layer"));

fn to_json(d: &Dimension) -> Value {
    let mut points = vec![d.a, d.b];
    if d.kind == DimKind::Angle {
        points.push(d.a + d.leg);
    }
    json!({
        "id": d.id,
        "kind": d.kind.key(),
        "points": points.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>(),
        "offset": d.offset,
        "measured": graphics::dim_length(d).abs() * if d.kind == DimKind::Angle { 1.0 } else { d.scale },
        "shown": graphics::dim_text(d),
        "text": d.text,
        "prefix": d.prefix,
        "suffix": d.suffix,
        "end": d.end.key(),
        "scale": d.scale,
        "decimals": d.decimals,
        "unit": d.unit,
        "layer": d.layer,
    })
}

fn kind_arg(a: &Args) -> Result<Option<DimKind>, String> {
    let kind = |text: &str| DimKind::ALL.into_iter().find(|k| k.key() == text);
    a.str("kind").map(|text| kind(text.trim()).ok_or_else(|| tr_fmt!("Unknown kind of dimension: {} (aligned, horizontal, vertical, radius, diameter or angle)", text))).transpose()
}

fn points_arg(prj: &Project, page: usize, a: &Args) -> Result<Vec<P>, String> {
    raw_points(a, "points").into_iter().map(|[x, y]| on_page(prj, page, x, y)).collect()
}

/// Gives the dimension the points of its kind.
fn set_points(d: &mut Dimension, pts: &[P]) -> Result<(), String> {
    let needed = if d.kind == DimKind::Angle { 3 } else { 2 };
    if pts.len() != needed {
        return Err(tr_fmt!("This kind of dimension takes {} points, not {}", needed, pts.len()));
    }
    (d.a, d.b) = (pts[0], pts[1]);
    d.leg = pts.get(2).map_or_else(P::default, |q| *q - d.a);
    Ok(())
}

/// What is not of the points: text, line ends, scale, unit and layer.
fn look_args(prj: &Project, d: &mut Dimension, a: &Args) -> Result<(), String> {
    if let Some(offset) = num_in(a, "offset", -NO_MAX, NO_MAX)? {
        d.offset = offset;
    }
    for (name, field) in [("text", &mut d.text), ("prefix", &mut d.prefix), ("suffix", &mut d.suffix), ("unit", &mut d.unit)] {
        if let Some(v) = a.str(name) {
            *field = v.to_string();
        }
    }
    if let Some(t) = a.str("end") {
        d.end = DimEnd::ALL.into_iter().find(|e| e.key() == t.trim()).ok_or_else(|| tr_fmt!("Not an end of a dimension line: {} (filled, closed, open, oblique, dot, none)", t))?;
    }
    if let Some(scale) = num_in(a, "scale", 0.001, 10_000.0)? {
        d.scale = scale;
    }
    if let Some(n) = num_in(a, "decimals", 0.0, 4.0)? {
        d.decimals = n as u8;
    }
    if let Some(l) = a.str("layer") {
        if let Some(problem) = (!l.trim().is_empty()).then(|| graphics::layer_problem(prj, l)).flatten() {
            return Err(problem);
        }
        d.layer = if l.trim().is_empty() { String::new() } else { l.to_string() };
    }
    Ok(())
}

/// A dimension that measures nothing would be a point on the page.
fn measures(d: &Dimension) -> Result<(), String> {
    if graphics::dim_length(d).abs() < 0.01 {
        return Err(tr("The points of the dimension have no distance or angle between them").into());
    }
    if d.kind == DimKind::Angle && d.offset.abs() < 0.01 {
        return Err(tr("The arc of an angle needs a radius").into());
    }
    Ok(())
}

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let i = page_index(prj, a.req("page"))?;
    Ok(json!({ "dimensions": prj.pages[i].graphics().dimensions().iter().map(to_json).collect::<Vec<_>>() }))
}

pub(super) fn add(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let kind = kind_arg(a)?.unwrap_or_default();
    let pts = points_arg(prj, i, a)?;
    let layer = graphics::new_item_layer(prj, "", graphics::GraphicKind::Dimension);
    let mut first = Dimension { kind, layer, ..openecraft_core::us::new_dimension(prj, graphics::page_scale(&prj.pages[i])) };
    look_args(prj, &mut first, a)?;
    let chain = a.str("chain").map(str::trim);
    if chain.is_some() && !kind.is_linear() {
        return Err(tr("Only distances are measured in a chain").into());
    }
    let baseline = match chain {
        None | Some("continued") => false,
        Some("baseline") => true,
        Some(other) => return Err(tr_fmt!("Unknown chain: {} (continued or baseline)", other)),
    };
    let spacing = num_in(a, "spacing", 0.0, NO_MAX)?.unwrap_or_else(|| openecraft_core::settings::dimension_spacing(prj, graphics::BASELINE_SPACING));
    let mut made = if kind.is_linear() && pts.len() > 2 {
        if kind == DimKind::Aligned && !in_line(&pts) {
            return Err(tr("The points of an aligned chain must lie on one line; measure it horizontally or vertically").into());
        }
        graphics::dim_chain(&first, &pts, baseline.then_some(spacing))
    } else {
        set_points(&mut first, &pts)?;
        vec![first]
    };
    made.iter().try_for_each(measures)?;
    for d in &mut made {
        d.id = prj.new_id();
    }
    let out = made.iter().map(to_json).collect::<Vec<_>>();
    prj.pages[i].graphics_mut().dimensions_mut().extend(made);
    Ok(json!({ "dimensions": out }))
}

/// Whether the points follow each other on one line, in one direction.
fn in_line(pts: &[P]) -> bool {
    let v = pts[1] - pts[0];
    pts.windows(2).all(|w| {
        let d = w[1] - w[0];
        (v.x * d.y - v.y * d.x).abs() <= 0.01 * v.len() * d.len() && v.x * d.x + v.y * d.y > 0.0
    })
}

pub(super) fn update(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let none = || crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No dimension {}", id));
    let mut d = prj.pages[i].graphics().dimensions().iter().find(|d| d.id == id).cloned().ok_or_else(none)?;
    if let Some(kind) = kind_arg(a)? {
        let same_points = kind.is_linear() == d.kind.is_linear() && (kind == DimKind::Angle) == (d.kind == DimKind::Angle);
        if !same_points && a.value("points").is_none() {
            return Err(tr("This kind of dimension has other points: give them too").into());
        }
        d.kind = kind;
    }
    if a.value("points").is_some() {
        set_points(&mut d, &points_arg(prj, i, a)?)?;
    }
    look_args(prj, &mut d, a)?;
    measures(&d)?;
    let out = to_json(&d);
    *prj.pages[i].graphics_mut().dimensions_mut().iter_mut().find(|x| x.id == id).ok_or_else(none)? = d;
    Ok(out)
}

#[cfg(test)]
mod tests;
