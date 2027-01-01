//! The commands of the saved views of the 3D view ([`LayoutView`], roadmap F16.6).

use crate::builtin::common::{enclosure_index, num_in, NO_MAX};
use crate::params::Args;
use crate::Ctx;
use openecraft_core::model::panel::LayoutView;
use openecraft_core::model::{Axis3, Project, SectionPlane};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

fn view_json(prj: &Project, v: &LayoutView) -> Value {
    json!({
        "id": v.id,
        "name": v.name,
        "enclosure": prj.layout.enclosures.iter().find(|e| e.id == v.enclosure).map(|e| &e.name),
        "yaw": v.yaw,
        "pitch": v.pitch,
        "distance": v.distance,
        "x": v.target[0],
        "y": v.target[1],
        "z": v.target[2],
        "shown": v.shown,
        "section": v.section.map(|p| json!({ "axis": p.axis.key(), "at": p.at, "flip": p.flip })),
        "home": v.home,
    })
}

fn position(prj: &Project, name: &str) -> Result<usize, String> {
    prj.layout.views.iter().position(|v| v.name == name.trim()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No saved view named {}", name)))
}

/// The view settings of `shown`, each once in the order of [`LayoutView::SETTINGS`]; without them those a new 3D view has.
fn shown_arg(a: &Args) -> Result<Vec<String>, String> {
    let Some(given) = a.value("shown").and_then(Value::as_array) else {
        return Ok(["layout_wires", "layout_duct_fill", "layout_lineup", "layout_door_open", "layout_paper_plan"].map(String::from).to_vec());
    };
    if let Some(bad) = given.iter().find(|k| !k.as_str().is_some_and(|k| LayoutView::SETTINGS.contains(&k))) {
        return Err(tr_fmt!("Unknown view setting: {} ({})", bad.as_str().map_or_else(|| bad.to_string(), String::from), LayoutView::SETTINGS.join(", ")));
    }
    Ok(LayoutView::SETTINGS.iter().filter(|k| given.iter().any(|g| g.as_str() == Some(**k))).map(|k| k.to_string()).collect())
}

/// The section the arguments give.
fn section_arg(a: &Args) -> Result<Option<SectionPlane>, String> {
    let Some(key) = a.str("section_axis") else {
        if a.value("section_at").is_some() || a.value("section_flip").is_some() {
            return Err(tr("Set section_axis first").into());
        }
        return Ok(None);
    };
    let axis = Axis3::ALL.into_iter().find(|x| x.key() == key).ok_or_else(|| tr_fmt!("Unknown axis: {} (x, y or z)", key))?;
    let at = num_in(a, "section_at", -NO_MAX, NO_MAX)?.ok_or_else(|| tr("A section needs section_at").to_string())?;
    Ok(Some(SectionPlane { axis, at, flip: a.flag("section_flip") }))
}

/// Makes the view at `i` the one Home goes to for its enclosure, or no longer.
fn set_home(prj: &mut Project, i: usize, home: bool) {
    let enclosure = prj.layout.views[i].enclosure;
    if home {
        prj.layout.views.iter_mut().filter(|v| v.enclosure == enclosure).for_each(|v| v.home = false);
    }
    prj.layout.views[i].home = home;
}

pub(super) fn list(prj: &Project) -> Result<Value, String> {
    Ok(json!({ "views": prj.layout.views.iter().map(|v| view_json(prj, v)).collect::<Vec<_>>() }))
}

pub(super) fn save(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("view").trim();
        if name.is_empty() {
            return Err(tr("A saved view needs a name").into());
        }
        let enclosure = prj.layout.enclosures[enclosure_index(prj, a.req("enclosure"))?].id;
        let place = |key| num_in(a, key, -NO_MAX, NO_MAX).map(Option::unwrap_or_default);
        let mut view = LayoutView {
            id: 0,
            name: name.to_string(),
            enclosure,
            yaw: num_in(a, "yaw", -360.0, 360.0)?.unwrap_or(30.0),
            pitch: num_in(a, "pitch", -LayoutView::MAX_PITCH, LayoutView::MAX_PITCH)?.unwrap_or(20.0),
            distance: num_in(a, "distance", 0.0, NO_MAX)?.unwrap_or_default(),
            target: [place("x")?, place("y")?, place("z")?],
            shown: shown_arg(a)?,
            section: section_arg(a)?,
            home: false,
        };
        let (i, was_home) = match prj.layout.views.iter().position(|v| v.name == name) {
            Some(i) => {
                let old = &mut prj.layout.views[i];
                let home = old.home && old.enclosure == enclosure;
                view.id = old.id;
                *old = view;
                (i, home)
            }
            None => {
                view.id = prj.new_id();
                prj.layout.views.push(view);
                (prj.layout.views.len() - 1, false)
            }
        };
        set_home(prj, i, a.value("home").and_then(Value::as_bool).unwrap_or(was_home));
        Ok(view_json(prj, &prj.layout.views[i]))
    })
}

pub(super) fn set(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let i = position(prj, a.req("view"))?;
        if let Some(name) = a.str("new_name").map(str::trim) {
            if name.is_empty() {
                return Err(tr("A saved view needs a name").into());
            }
            if prj.layout.views.iter().enumerate().any(|(k, v)| k != i && v.name == name) {
                return Err(tr_fmt!("There is already a saved view named {}", name));
            }
            prj.layout.views[i].name = name.to_string();
        }
        if let Some(home) = a.value("home").and_then(Value::as_bool) {
            set_home(prj, i, home);
        }
        Ok(view_json(prj, &prj.layout.views[i]))
    })
}

pub(super) fn delete(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let i = position(prj, a.req("view"))?;
        let v = prj.layout.views.remove(i);
        Ok(json!({ "deleted": v.id }))
    })
}
