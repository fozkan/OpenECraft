//! The commands of the constraints between panel items ([`openecraft_core::panel::constraints`]).

use crate::builtin::common::{enclosure_index, num_in, NO_MAX};
use crate::params::Args;
use crate::Ctx;
use openecraft_core::model::panel::{Axis, Constraint, ConstraintKind, ConstraintRef};
use openecraft_core::model::Project;
use openecraft_core::panel::constraints::{evaluate, point, ORIGIN};
use openecraft_core::panel::Enclosure;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

fn constraint_json(prj: &Project, e: &Enclosure, c: &Constraint) -> Value {
    let found = evaluate(prj, e, c);
    json!({
        "id": c.id,
        "kind": c.kind.key(),
        "refs": c.refs,
        "value": measures(c.kind).then_some(c.value),
        "axis": c.axis.map(Axis::key),
        "at": c.at,
        "driving": c.driving,
        "state": if found.is_some_and(|f| f.holds()) { "satisfied" } else { "broken" },
        "measured": found.map(|f| f.measured),
    })
}

/// Whether constraints of the kind have a value.
fn measures(kind: ConstraintKind) -> bool {
    matches!(kind, ConstraintKind::Distance | ConstraintKind::Offset | ConstraintKind::Angle)
}

/// Takes the value and the axis given into the constraint, as its kind has them.
fn set(c: &mut Constraint, a: &Args) -> Result<(), String> {
    if let Some(value) = num_in(a, "value", -NO_MAX, NO_MAX)? {
        if !measures(c.kind) {
            return Err(tr("Only distance, offset and angle have a value").into());
        }
        if c.kind == ConstraintKind::Distance && value < 0.0 {
            return Err(tr("A distance is not negative").into());
        }
        c.value = if c.kind == ConstraintKind::Angle { value.rem_euclid(360.0) } else { value };
    }
    if let Some(text) = a.str("axis") {
        if !matches!(c.kind, ConstraintKind::Align | ConstraintKind::Distance | ConstraintKind::Offset) {
            return Err(tr("Only align, distance and offset have an axis").into());
        }
        c.axis = Some(Axis::ALL.into_iter().find(|x| x.key() == text).ok_or_else(|| tr_fmt!("Unknown axis: {} (x, y or z)", text))?);
    }
    if c.axis.is_none() && matches!(c.kind, ConstraintKind::Align | ConstraintKind::Offset) {
        return Err(tr("align and offset need an axis").into());
    }
    if let Some(driving) = a.value("driving").and_then(Value::as_bool) {
        c.driving = driving;
    }
    Ok(())
}

/// The point an argument pair names: the id of the item and the key of its point.
fn reference(e: &Enclosure, id: i64, key: Option<&str>) -> Result<(ConstraintRef, [f32; 3]), String> {
    let item = e.item(id as u64).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", id)))?;
    let key = key.unwrap_or(ORIGIN);
    let at = point(e, item, key).ok_or_else(|| tr_fmt!("Item {} has no point {}", id, key))?;
    Ok((ConstraintRef { item: item.id, point: key.into() }, at))
}

fn position(e: &Enclosure, a: &Args) -> Result<usize, String> {
    let id = a.int("id").unwrap_or(0) as u64;
    e.constraints.iter().position(|c| c.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No constraint {}", id)))
}

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let e = &prj.layout.enclosures[enclosure_index(prj, a.req("enclosure"))?];
    Ok(e.constraints.iter().map(|c| constraint_json(prj, e, c)).collect())
}

pub(super) fn add(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let e = &prj.layout.enclosures[ei];
        let kind = ConstraintKind::ALL.into_iter().find(|k| k.key() == a.req("kind")).ok_or_else(|| tr_fmt!("Unknown kind of constraint: {}", a.req("kind")))?;
        let (first, at) = reference(e, a.int("item").unwrap_or(0), a.str("point"))?;
        let mut c = Constraint { kind, refs: vec![first], ..Default::default() };
        match (kind, a.int("other")) {
            (ConstraintKind::Fix, None) => c.at = Some(at),
            (ConstraintKind::Fix, Some(_)) => return Err(tr("fix takes one item").into()),
            (_, None) => return Err(tr("The constraint needs a second item").into()),
            (_, Some(other)) => {
                let (second, _) = reference(e, other, a.str("other_point"))?;
                if second.item == c.refs[0].item {
                    return Err(tr("A constraint relates two different items").into());
                }
                c.refs.push(second);
            }
        }
        set(&mut c, a)?;
        if measures(kind) && a.num("value").is_none() {
            c.value = evaluate(prj, e, &c).map_or(0.0, |f| f.measured);
        }
        c.id = prj.new_id();
        prj.layout.enclosures[ei].constraints.push(c.clone());
        Ok(constraint_json(prj, &prj.layout.enclosures[ei], &c))
    })
}

pub(super) fn edit(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let i = position(&prj.layout.enclosures[ei], a)?;
        let mut c = prj.layout.enclosures[ei].constraints[i].clone();
        set(&mut c, a)?;
        prj.layout.enclosures[ei].constraints[i] = c.clone();
        Ok(constraint_json(prj, &prj.layout.enclosures[ei], &c))
    })
}

pub(super) fn delete(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let i = position(&prj.layout.enclosures[ei], a)?;
        let c = prj.layout.enclosures[ei].constraints.remove(i);
        Ok(json!({ "deleted": c.id }))
    })
}
