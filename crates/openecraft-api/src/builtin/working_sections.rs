//! Working sections: named parts of a project as saved filters ([`openecraft_core::working_sections`]),
//! which the exports and the `report` tool can be limited to.

use super::{add_ctx_commands, info, CtxSpec};
use crate::params::{optional, optional_values, param, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry};
use openecraft_core::collab::held;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::model::Project;
use openecraft_core::properties::keep_device_symbols;
use openecraft_core::working_sections::{all, check, find, members, Members};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct WorkingSections;

impl Plugin for WorkingSections {
    fn info(&self) -> Info {
        info("working_sections", tr_const!("Working sections"), tr_const!("Parts of the project as saved filters, which exports and reports can be limited to"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_working_sections",
        help: tr_const!("Lists the working sections of the project with their filters, the number of their objects, their pages and the sections they overlap"),
        params: &[],
        run: |ctx, _| Ok(list(ctx.project())),
    },
    CtxSpec {
        name: "define_working_section",
        help: tr_const!("Creates a working section, a part of the project as a saved filter, or changes the values given of the one of this name"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the working section (snake_case)")),
            optional("title", Kind::Str, tr_const!("Title of the working section as it is shown")),
            optional_values("objects", tr_const!("What the working section selects: page (default for a new one), device or cable"), &["page", "device", "cable"]),
            optional("filter", Kind::Str, tr_const!("A format that gives true for the objects of the working section, e.g. page.location = \"+CAB1\"; empty: all of them")),
        ],
        run: define,
    },
    CtxSpec {
        name: "delete_working_section",
        help: tr_const!("Deletes a working section; the objects it selects stay"),
        params: &[param("name", Kind::Str, tr_const!("Name of the working section"))],
        run: delete,
    },
    CtxSpec {
        name: held::RELEASE,
        help: tr_const!("Gives back a working section that a branch holds, without merging it: the project may change it again, the branch stays"),
        params: &[param("name", Kind::Str, tr_const!("Name of the working section"))],
        run: release,
    },
];

/// The answer of `list_working_sections`.
pub fn list(prj: &Project) -> Value {
    let _kept = keep_device_symbols(prj);
    let found: Vec<(&ViewDef, Result<Members, String>)> = all(prj).map(|d| (d, members(prj, d))).collect();
    let section = |(i, (def, held)): (usize, &(&ViewDef, Result<Members, String>))| {
        let mut v = json!({ "name": def.name, "title": if def.title.is_empty() { &def.name } else { &*def.title }, "objects": def.root, "filter": def.filter });
        if let Some(h) = prj.held_sections().find(|h| h.section == def.name) {
            v["held_by"] = json!(h.branch);
        }
        match held {
            Ok(m) => {
                let others = found.iter().enumerate().filter(|(k, _)| *k != i).filter_map(|(_, (d, o))| Some((d, m.overlap(prj, o.as_ref().ok()?))));
                v["count"] = json!(m.len());
                v["pages"] = m.pages(prj).into_iter().map(|p| prj.pages[p].name.as_str()).collect();
                v["overlaps"] = others.filter(|(_, n)| *n > 0).map(|(d, n)| json!({ "name": d.name, "count": n })).collect();
            }
            Err(e) => v["error"] = json!(e),
        }
        v
    };
    found.iter().enumerate().map(section).collect()
}

/// A filter that fails at an object is stored and named in the answer: it depends on the data of the moment.
fn define(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let name = a.req("name");
    if !crate::is_snake_case(name) {
        return Err(tr_fmt!("The name of a working section must be snake_case: {}", name));
    }
    let prj = ctx.project();
    let stored = find(prj, name).ok();
    if stored.is_none() && (prj.forms.view_defs.iter().any(|d| d.name == name) || openecraft_view::shipped().iter().any(|v| v.name == name)) {
        return Err(tr_fmt!("{} is the name of a view", name));
    }
    let mut def = stored.cloned().unwrap_or_else(|| ViewDef { name: name.into(), root: ReportRoot::Page, working_section: true, ..Default::default() });
    if let Some(title) = a.str("title") {
        def.title = title.trim().to_string().into();
    }
    if let Some(objects) = a.str("objects") {
        def.root = match objects {
            "device" => ReportRoot::Device,
            "cable" => ReportRoot::Cable,
            _ => ReportRoot::Page,
        };
    }
    if let Some(filter) = a.str("filter") {
        def.filter = filter.trim().into();
    }
    check(&def)?;
    let (count, error) = match members(prj, &def) {
        Ok(m) => (Some(m.len()), None),
        Err(e) => (None, Some(e)),
    };
    ctx.edit(|prj| {
        let defs = &mut prj.forms.view_defs;
        match defs.iter_mut().find(|d| d.name == def.name) {
            Some(d) => *d = def.clone(),
            None => defs.push(def.clone()),
        }
        Ok(json!({ "name": def.name, "count": count, "error": error }))
    })
}

fn delete(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let name = a.req("name");
    find(ctx.project(), name).map_err(|e| crate::coded(crate::ErrorKind::NotFound, e))?;
    ctx.edit(|prj| {
        prj.forms.view_defs.retain(|d| d.name != name);
        Ok(json!({ "removed": name }))
    })
}

fn release(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let name = a.req("name");
    let branch = ctx.project().held_sections().find(|h| h.section == name).map(|h| h.branch.clone());
    let branch = branch.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The open project holds no working section named {} for a branch; on a branch, switch back to the project first", name)))?;
    ctx.edit(|prj| {
        held::release(&mut prj.subprojects, &branch);
        Ok(json!({ "released": name, "branch": branch }))
    })
}

#[cfg(test)]
mod tests;
