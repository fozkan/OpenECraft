//! The commands of similar cabinets as templates ([`similar`], roadmap F16.4).

use super::{moving, plane_json};
use crate::builtin::common::enclosure_index;
use crate::params::Args;
use crate::Ctx;
use openecraft_core::model::Project;
use openecraft_core::panel::{self, similar};
use serde_json::{json, Value};

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let found = similar::rank(prj, enclosure_index(prj, a.req("enclosure"))?)?;
    Ok(found
        .iter()
        .map(|s| {
            let e = &prj.layout.enclosures[s.enclosure];
            json!({ "id": e.id, "enclosure": e.name, "percent": s.percent, "pairs": s.pairs, "items": s.items })
        })
        .collect())
}

/// A cabinet by its name or by its ID: two may have the same name.
fn template(prj: &Project, what: &str) -> Result<usize, String> {
    let by_id = || {
        let id = what.trim().parse::<u64>().ok().filter(|id| *id != 0)?;
        prj.layout.enclosures.iter().position(|e| e.id == id)
    };
    enclosure_index(prj, what).or_else(|e| by_id().ok_or(e))
}

pub(super) fn take_over(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (ei, from) = (enclosure_index(prj, a.req("enclosure"))?, template(prj, a.req("template"))?);
        moving(prj, ei, |prj| {
            let done = similar::take_over(prj, ei, from)?;
            let e = &prj.layout.enclosures[ei];
            let planes: Vec<Value> = done.planes.iter().filter_map(|id| panel::plane(e, *id)).map(|pl| plane_json(e, pl)).collect();
            let open: Vec<Value> = done.open.iter().map(|o| json!({ "items": o.items, "reason": o.reason })).collect();
            Ok(json!({ "planes": planes, "plate": done.plate, "items_changed": done.items, "open": open }))
        })
    })
}
