//! Workflow bundles (roadmap 2.53, library kind `workflow_bundle`): a bundle names one scheme per kind, by its ID, and
//! `use_workflow_bundle` lets the project use them all in one step.

use super::CtxSpec;
use crate::params::{optional, param, Args, Kind};
use openecraft_core::model::workflow_bundle::{Named, WorkflowBundle, KIND, SCHEMES};
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_workflow_bundles",
        help: tr_const!("Lists the workflow bundles of the project and of its standards with the schemes each names and the ones missing, and the scheme the project uses of every kind"),
        params: &[],
        run: |c, _| Ok(list(c.project())),
    },
    CtxSpec {
        name: "set_workflow_bundle",
        help: tr_const!("Adds or changes a workflow bundle, a library item that names one scheme per kind so that one choice sets them all; with remove it removes the bundle of the name"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the bundle")),
            optional("description", Kind::Str, tr_const!("Description of the bundle")),
            optional("schemes", Kind::Object, tr_const!("The schemes by kind (check_scheme, comparison_scheme, import_scheme, labeling_scheme, revision_style, revision_index_scheme), each by its name or ID; a kind left out keeps the scheme the project uses. Left out: those the bundle has")),
            optional("remove", Kind::Bool, tr_const!("Remove the bundle instead")),
        ],
        run: |c, a| c.edit(|p| set(p, a)),
    },
    CtxSpec {
        name: "use_workflow_bundle",
        help: tr_const!("Lets the project use every scheme a workflow bundle names, in one step: the check scheme, the comparison scheme of compare_projects and verify_incoming, the import scheme of import_into, the labeling scheme, the revision style and the numbering of the revision index. A kind it does not name keeps its scheme; with a scheme missing nothing changes"),
        params: &[param("name", Kind::Str, tr_const!("Name or ID of the bundle"))],
        run: |c, a| c.edit(|p| use_bundle(p, a)),
    },
];

/// The title of a kind of scheme a bundle can name.
pub fn title(kind: &str) -> &'static str {
    openecraft_core::unused_items::title(kind)
}

fn bundle_json(prj: &Project, b: &WorkflowBundle) -> Value {
    let schemes: serde_json::Map<String, Value> = b
        .schemes
        .iter()
        .map(|(kind, s)| {
            let found = prj.bundled_scheme(kind, s);
            let now = found.as_ref().unwrap_or(s);
            (kind.clone(), json!({ "id": now.id, "name": now.name, "missing": found.is_none() }))
        })
        .collect();
    json!({ "id": prj.id_of_key(KIND, &b.name), "standard": prj.resolve(KIND, &b.name).map(|r| r.standard), "name": b.name, "description": b.description, "schemes": schemes })
}

fn list(prj: &Project) -> Value {
    let used: serde_json::Map<String, Value> = SCHEMES.iter().map(|k| (k.to_string(), json!(prj.scheme_in_use(k).unwrap_or_default()))).collect();
    let bundles = prj.resolved_items(KIND, |s| s.workflow_bundle);
    json!({ "used": used, "bundles": bundles.into_iter().map(|b| bundle_json(prj, b)).collect::<Vec<_>>() })
}

fn unknown(name: &str) -> String {
    crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No workflow bundle is named {}", name))
}

fn set(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    if name.is_empty() {
        return Err(tr("A workflow bundle needs a name").to_string());
    }
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.scheme_bundles.bundles.iter().position(|b| b.name == name);
    if a.flag("remove") {
        let i = at.ok_or_else(|| unknown(name))?;
        prj.scheme_bundles.bundles.remove(i);
        prj.drop_general_pin(KIND, name);
        return Ok(list(prj));
    }
    let mut bundle = at.map_or_else(|| WorkflowBundle { name: name.to_string(), ..Default::default() }, |i| prj.scheme_bundles.bundles[i].clone());
    if let Some(d) = a.str("description") {
        bundle.description = d.trim().to_string();
    }
    if let Some(schemes) = a.value("schemes").and_then(Value::as_object) {
        let before = std::mem::take(&mut bundle.schemes);
        for (kind, v) in schemes {
            if !SCHEMES.contains(&kind.as_str()) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("A workflow bundle names no scheme of the kind {} ({})", kind, SCHEMES.join(", "))));
            }
            // A name, an ID or, as the bundle has it, both.
            let asked: Named = match v {
                Value::String(key) => Named { id: key.trim().to_string(), name: key.trim().to_string() },
                v => serde_json::from_value(v.clone()).unwrap_or_default(),
            };
            if asked.id.is_empty() && asked.name.is_empty() {
                continue;
            }
            // One that is missing already stays named: the rest of the bundle can be changed beside it.
            let kept = || before.get(kind).filter(|b| b.id == asked.id).cloned();
            let found = prj.bundled_scheme(kind, &asked).or_else(kept).ok_or_else(|| missing(&[(kind.clone(), asked.name.clone())]))?;
            bundle.schemes.insert(kind.clone(), found);
        }
    }
    match at {
        Some(i) => prj.scheme_bundles.bundles[i] = bundle,
        None => prj.scheme_bundles.bundles.push(bundle),
    }
    Ok(list(prj))
}

fn missing(schemes: &[(String, String)]) -> String {
    let names: Vec<String> = schemes.iter().map(|(kind, name)| format!("{}: {name}", title(kind))).collect();
    crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The project does not have these schemes: {}", names.join(", ")))
}

fn use_bundle(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let key = a.req("name").trim();
    let name = prj.key_of_id(KIND, key).unwrap_or_else(|| key.to_string());
    let bundle = prj.library_workflow_bundle(&name).cloned().ok_or_else(|| unknown(key))?;
    prj.use_workflow_bundle(&bundle).map_err(|m| missing(&m))?;
    Ok(list(prj))
}

#[cfg(test)]
mod tests;
