//! Numbering schemes of wires and devices (roadmap F25.3, library kind `designation_scheme`): kept by a name, used as
//! the project's copy and exchanged as the files of the pane *Schemes*.

use super::CtxSpec;
use crate::params::{optional, optional_values, param, Args, Kind};
use crate::scheme_kinds::{self, SchemeKind};
use openecraft_core::model::designation_schemes::{self as schemes, ConnectionFilter, DesignationScheme, GroupDevice, NumberGroup, KIND};
use openecraft_core::model::{Project, WireNumbering};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_designation_schemes",
        help: tr_const!("Lists the numbering schemes of wires and devices with what each holds, whether the project numbers by it (in_use), the function definitions its filters name and the project does not have, and the standard it comes from (general: the project's own)"),
        params: &[],
        run: |c, _| Ok(list(c.project())),
    },
    CtxSpec {
        name: "set_designation_scheme",
        help: tr_const!("Adds or changes a numbering scheme of wires and devices, a library item; what is not given stays. It holds the wire numbering, the tags of new devices, a filter for runs of renumber_wires, or several of them. The project numbers by a copy: use_designation_scheme takes it"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scheme")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("copy_of", Kind::Str, tr_const!("Name of a scheme to start a new one from")),
            optional_values("current", tr_const!("Takes what the project numbers by now into the scheme: wires (wire numbering), devices (tags of new devices) or both"), &["wires", "devices", "both"]),
            optional("wires", Kind::Object, tr_const!("As list_designation_schemes shows it")),
            optional("devices", Kind::Object, tr_const!("As list_designation_schemes shows it")),
            optional("filter", Kind::Object, tr_const!("The connections a run by the name of the scheme covers: skip_kinds (potential kinds left out: L, N, Pe, DcPlus, DcMinus, Signal, Other), trades (electrical, fluid, process), functions (keys of function definitions) and conductors (wire, cable, bundle), each a list, empty: all. Without it the filter of its wire numbering")),
            optional("remove", Kind::Bool, tr_const!("Remove the scheme instead")),
        ],
        run: |c, a| c.beside_pages().edit(|p| set(p, a)),
    },
    CtxSpec {
        name: "use_designation_scheme",
        help: tr_const!("Lets the project number by a copy of a numbering scheme: its wire numbering, its settings for the tags of new devices or both. Numbers and tags that exist stay until the next run"),
        params: &[param("name", Kind::Str, tr_const!("Name of the scheme"))],
        run: |c, a| {
            c.edit(|p| {
                let scheme = find(p, a.req("name").trim())?.clone();
                schemes::take(p, &scheme)?;
                Ok(list(p))
            })
        },
    },
    CtxSpec {
        name: "export_designation_scheme",
        help: tr_const!("Gives a numbering scheme of wires and devices as the text of a file, which import_designation_scheme and the pane Schemes read into another project"),
        params: &[param("name", Kind::Str, tr_const!("Name of the scheme"))],
        run: |c, a| Ok(json!({ "json": kind().to_file(&json!(find(c.project(), a.req("name").trim())?)) })),
    },
    CtxSpec {
        name: "import_designation_scheme",
        help: tr_const!("Adds the numbering scheme of a file of export_designation_scheme or the pane Schemes to the project, in place of the one of its name"),
        params: &[param("json", Kind::Str, tr_const!("Text of the file")).no_file()],
        run: |c, a| {
            let (read, scheme) = scheme_kinds::from_file(a.req("json"))?;
            if read.kind != KIND {
                return Err(tr("The file holds no scheme").into());
            }
            let scheme: DesignationScheme = serde_json::from_value(scheme).map_err(|e| e.to_string())?;
            c.beside_pages().edit(|p| {
                schemes::set(p, scheme)?;
                Ok(list(p))
            })
        },
    },
];

fn kind() -> &'static SchemeKind {
    scheme_kinds::kind(KIND).expect("a kind of the scheme editor")
}

fn find<'a>(prj: &'a Project, name: &str) -> Result<&'a DesignationScheme, String> {
    prj.library_designation_scheme(name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The project has no numbering scheme {}", name)))
}

/// The filter of a run by the scheme `name`.
pub(super) fn run_filter(prj: &Project, name: &str) -> Result<ConnectionFilter, String> {
    find(prj, name)?.run_filter().cloned().ok_or_else(|| tr_fmt!("The scheme {} holds no filter of wires", name))
}

fn list(prj: &Project) -> Value {
    let schemes = schemes::all(prj).into_iter().map(|s| {
        let of_groups = s.wires.iter().flat_map(|w| &w.groups).map(|g| &g.filter);
        let named = s.filter.iter().chain(s.wires.as_ref().map(|w| &w.filter)).chain(of_groups).flat_map(|f| &f.functions);
        let unknown: std::collections::BTreeSet<&String> = named.filter(|key| openecraft_core::functions::get(prj, key).is_none()).collect();
        json!({
            "name": s.name, "description": s.description, "wires": s.wires.as_ref().map(|w| wires_json(prj, w)), "devices": s.devices, "filter": s.filter,
            "in_use": s.in_use(prj), "unknown_functions": unknown, "groups_without_device": s.wires.as_ref().map(|w| w.without_device(prj)).unwrap_or_default(), "standard": prj.resolve(KIND, &s.name).map(|r| r.standard)
        })
    });
    json!({ "schemes": schemes.collect::<Vec<_>>() })
}

fn wires_json(prj: &Project, w: &WireNumbering) -> Value {
    let mut out = json!(w);
    if !w.groups.is_empty() {
        out["groups"] = groups_json(prj, &w.groups);
    }
    out
}

/// The groups of a wire numbering, a group by device with the tag it has now (`device_tag`, none: not in this project).
pub(super) fn groups_json(prj: &Project, groups: &[NumberGroup]) -> Value {
    let group = |g: &NumberGroup| {
        let mut out = json!(g);
        if let Some(device) = &g.device {
            out["device_tag"] = json!(device.tag(prj));
        }
        out
    };
    groups.iter().map(group).collect()
}

/// The groups `given` with the devices named by their tag as the project has them.
pub(super) fn groups_of(prj: &Project, given: &Value) -> Result<Vec<NumberGroup>, String> {
    let mut given = given.clone();
    for group in given.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        if let Some(tag) = group.get("device").and_then(Value::as_str) {
            let device = GroupDevice::of(prj, tag.trim())?;
            group.insert("device".into(), json!(device));
        }
    }
    serde_json::from_value(given).map_err(|e| format!("groups: {e}"))
}

fn set(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    if a.flag("remove") {
        schemes::remove(prj, name)?;
        return Ok(list(prj));
    }
    let mut scheme = match (prj.library_designation_scheme(name), a.str("copy_of").map(str::trim).filter(|c| !c.is_empty())) {
        (Some(_), Some(_)) => return Err(tr_fmt!("{} exists already", name)),
        (Some(own), None) => own.clone(),
        (None, Some(from)) => find(prj, from)?.clone(),
        (None, None) => DesignationScheme::default(),
    };
    scheme.name = name.into();
    if let Some(d) = a.str("description") {
        scheme.description = d.trim().into();
    }
    if let Some(given) = a.value("wires") {
        let mut wires = given.clone();
        if let Some(groups) = wires.get_mut("groups").filter(|g| !g.is_null()) {
            *groups = json!(groups_of(prj, groups)?);
        }
        scheme.wires = serde_json::from_value(wires).map_err(|e| format!("wires: {e}"))?;
    }
    part(a, "devices", &mut scheme.devices)?;
    part(a, "filter", &mut scheme.filter)?;
    // As the settings of the project: a blank format is the one they start with.
    if let Some(d) = scheme.devices.as_mut().filter(|d| d.format.trim().is_empty()) {
        d.format = openecraft_core::allocation::BY_PLACE.into();
    }
    let current = a.str("current").map(|c| c.trim().to_ascii_lowercase()).unwrap_or_default();
    if matches!(current.as_str(), "wires" | "both") {
        scheme.wires = Some(prj.wire_numbering.clone());
    }
    if matches!(current.as_str(), "devices" | "both") {
        scheme.devices = Some(prj.device_tags.clone());
    }
    schemes::set(prj, scheme)?;
    Ok(list(prj))
}

/// What a scheme holds under `key` as given; null: nothing any more, left out: as it is.
fn part<T: DeserializeOwned>(a: &Args, key: &str, to: &mut Option<T>) -> Result<(), String> {
    if let Some(given) = a.value(key) {
        *to = serde_json::from_value(given.clone()).map_err(|e| format!("{key}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
