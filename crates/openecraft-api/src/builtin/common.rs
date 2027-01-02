//! Helpers shared by the built-in commands and the tools of the command line: pages by
//! name, JSON of pages and symbols, reports by name.

use crate::params::{optional, param, Args, Kind, Param};
use crate::{Ctx, Plugins};
use openecraft_core::geom::P;
use openecraft_core::model::*;
use openecraft_core::structure;
use openecraft_core::symlib::Symbols;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub const PAGE: Param = param("page", Kind::Str, tr_const!("Page name as shown by list_pages"));
pub const SECTION: Param = param("section", Kind::Str, tr_const!("Section number as shown by list_sections, e.g. 2.3"));

pub const LINE_LAYER: Param = optional("line_layer", Kind::Str, tr_const!("Layer whose colour, line type and line weight the connections are drawn with (empty = none)"));

/// The layer the parameter `line_layer` names when given: one of the project or empty.
pub fn line_layer_arg(prj: &Project, a: &Args) -> Result<Option<String>, String> {
    let Some(v) = a.str("line_layer").map(str::trim) else { return Ok(None) };
    if !v.is_empty() {
        if let Some(e) = openecraft_core::graphics::layer_problem(prj, v) {
            return Err(crate::coded(crate::ErrorKind::NotFound, e));
        }
    }
    Ok(Some(v.to_string()))
}

/// `DeviceList` → `device_list`.
pub fn snake(debug: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for (i, c) in format!("{debug:?}").chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// A report of the registry (built-in or of a plugin) by name, or one of the project
/// ([`Plugins::reports_of`]).
pub fn report_id(plugins: &Plugins, prj: Option<&Project>, name: &str) -> Result<ReportId, String> {
    let name = report_key(name);
    let known = plugins.report(&name).map(|r| r.name.clone()).or_else(|| prj.and_then(|p| plugins.report_of(p, &name)).map(|r| r.name));
    known.map(|n| ReportId::new(&n)).ok_or_else(|| unknown_report(&name))
}

/// The report of `reports` ([`Plugins::reports_of`]) by its name as [`report_id`] takes it.
pub fn report_named<'a>(reports: &'a [crate::Report], name: &str) -> Result<&'a crate::Report, String> {
    let name = report_key(name);
    reports.iter().find(|r| r.name == name).ok_or_else(|| unknown_report(&name))
}

fn report_key(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('-', "_")
}

fn unknown_report(name: &str) -> String {
    crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown report: {}", name))
}

pub fn kind_name(kind: PageKind) -> String {
    match kind {
        PageKind::Schematic => "schematic".into(),
        PageKind::Cover => "cover".into(),
        PageKind::Report(r) => r.as_str().into(),
        PageKind::Mounting(_) => "mounting".into(),
        PageKind::Drilling(_) => "drilling".into(),
        PageKind::Overview => "overview".into(),
        PageKind::Graphic => "graphic".into(),
        PageKind::Document => "document".into(),
        PageKind::InstallationPlan(_) => "installation_plan".into(),
        PageKind::Model(_) => "model_view".into(),
    }
}

/// A page by its full name (`=A1&EFS/3`) or its number.
pub fn page_index(prj: &Project, name: &str) -> Result<usize, String> {
    openecraft_core::structure::find_page(prj, name)?.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No page named {}", name)))
}

/// Section by its full number (`2.3`); empty = the top level (0).
pub fn section_id(prj: &Project, number: &str) -> Result<u64, String> {
    let number = number.trim();
    if number.is_empty() {
        return Ok(0);
    }
    prj.sections.iter().map(|s| s.id).find(|&id| openecraft_core::sections::full_number(prj, id) == number).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No section numbered {}", number)))
}

/// The subproject page `i` is taken out in (it is locked here meanwhile).
pub fn out_in_subproject(prj: &Project, i: usize) -> Option<&str> {
    prj.subproject_holding(prj.pages[i].id)
}

/// Page whose properties may be changed (not released). A released page is refused with the list of
/// pages the next revision would unlock (`openecraft_core::model::released`).
pub fn unlocked(prj: &Project, name: &str) -> Result<usize, String> {
    let i = page_index(prj, name)?;
    if prj.pages[i].locked {
        return Err(openecraft_core::model::released::Refusal::of(prj, [prj.pages[i].id]).refuse());
    }
    Ok(i)
}

/// The words of a list: separated by commas, semicolons or blanks (codes, tags,
/// kinds and classes contain none of them).
pub fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|w| !w.is_empty()).collect()
}

/// A wire colour of IEC 60757 or of the project (`BK`, `LBU`, also two colours such as
/// `GNYE` or `WH/BU`); empty stays empty (the default).
pub fn wire_color(prj: &Project, v: &str) -> Result<String, String> {
    use openecraft_core::potentials::{normalize_color, Palette, COLORS};
    let v = v.trim();
    let palette = Palette::of(prj);
    if v.is_empty() || palette.knows(v) {
        return Ok(v.to_string());
    }
    let iec: Vec<&str> = COLORS.iter().map(|c| c.0).collect();
    let own: Vec<String> = palette.own().iter().filter(|c| !c.code.is_empty()).map(|c| normalize_color(&c.code)).collect();
    if own.is_empty() {
        Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown wire colour {} (IEC 60757: {})", v, iec.join(", "))))
    } else {
        Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown wire colour {} (IEC 60757: {}; project: {})", v, iec.join(", "), own.join(", "))))
    }
}

/// A cross-section such as `1.5 mm²` or `2,5`; empty stays empty (the default).
pub fn cross_section(v: &str) -> Result<String, String> {
    let v = v.trim();
    if v.is_empty() || openecraft_core::production::cross_section_mm2(v).is_some() {
        Ok(v.to_string())
    } else {
        Err(tr_fmt!("Not a cross-section: {} (e.g. 1.5 mm²)", v))
    }
}

/// The `{…}` placeholders of a format must be among `known`.
pub fn check_placeholders(format: &str, known: &[&str]) -> Result<(), String> {
    let mut rest = format;
    while let Some(start) = rest.find('{') {
        let Some(len) = rest[start..].find('}') else { break };
        let name = &rest[start + 1..start + len];
        if !known.contains(&name) {
            let list: Vec<String> = known.iter().map(|k| format!("{{{k}}}")).collect();
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown placeholder {}: possible are {}", format!("{{{name}}}"), list.join(", "))));
        }
        rest = &rest[start + len + 1..];
    }
    Ok(())
}

/// Page whose content may be changed: like in the editor only unreleased pages drawn
/// by hand ([`Project::page_editable`]), the others are generated.
pub fn editable(prj: &Project, name: &str) -> Result<usize, String> {
    let i = unlocked(prj, name)?;
    if !prj.page_editable(&prj.pages[i]) {
        return Err(generated(prj, i));
    }
    Ok(i)
}

/// Page whose texts and graphics may be changed: as [`editable`], mounting layout pages too.
pub fn drawable(prj: &Project, name: &str) -> Result<usize, String> {
    let i = unlocked(prj, name)?;
    if prj.pages[i].takes_graphics() { Ok(i) } else { editable(prj, name) }
}

/// Why the content of page `i`, which the program draws, cannot be changed.
pub fn generated(prj: &Project, i: usize) -> String {
    let page = &prj.pages[i];
    crate::coded(crate::ErrorKind::Locked, prj.built_in_cover_hint(page).unwrap_or_else(|| tr_fmt!("Page {} is generated and cannot be edited", page.name)))
}

/// [`Ctx::edit`] for a command that goes through the whole project: one that would change released pages is refused with
/// those, so that `start_revision` can start the next revision for them.
pub fn edit_unreleased<R>(ctx: &mut Ctx, f: impl FnOnce(&mut Project) -> Result<R, String>) -> Result<R, String> {
    let released: Vec<_> = ctx.project().pages.as_arcs().iter().filter(|pg| pg.locked).cloned().collect();
    ctx.edit(|prj| {
        let out = f(prj)?;
        let changed: Vec<u64> = prj.pages.as_arcs().iter().filter(|pg| released.iter().any(|old| old.id == pg.id && !std::sync::Arc::ptr_eq(old, pg) && old != *pg)).map(|pg| pg.id).collect();
        if changed.is_empty() { Ok(out) } else { Err(openecraft_core::model::released::Refusal::of(prj, changed).refuse()) }
    })
}

/// A colour written `#RRGGBB` (the `#` may be left out).
pub fn hex_color(s: &str) -> Result<[u8; 3], String> {
    let h = s.trim().trim_start_matches('#');
    let byte = |i: usize| h.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok());
    match (h.len(), byte(0), byte(2), byte(4)) {
        (6, Some(r), Some(g), Some(b)) => Ok([r, g, b]),
        _ => Err(tr_fmt!("Not a colour (#RRGGBB): {}", s)),
    }
}

pub fn xy(q: P) -> Value {
    json!([q.x, q.y])
}

/// Connection point designations and page positions of a placed symbol. Points
/// without designation (terminals) are numbered 1, 2, …
pub fn pins_of(symbols: &Symbols, s: &SymbolInst) -> Vec<(String, P)> {
    let Some(def) = symbols.get(&s.sym) else { return Vec::new() };
    def.pins
        .iter()
        .enumerate()
        .map(|(i, pd)| {
            let label = s.pins.get(i).map(String::as_str).unwrap_or(pd.label);
            let label = if label.is_empty() { (i + 1).to_string() } else { label.to_string() };
            (label, def.pin_world(i, s.pos, s.rot, s.mirror))
        })
        .collect()
}

/// A placed symbol; a further placement of a function has the label and the text of its function
/// and names it (`placement_of`, its item id).
pub fn symbol_json(prj: &Project, symbols: &Symbols, s: &SymbolInst) -> Value {
    let f = prj.function_of(s);
    let pins: Vec<Value> = pins_of(symbols, s).into_iter().map(|(label, q)| json!({ "pin": label, "x": q.x, "y": q.y })).collect();
    let mut v = json!({
        "id": s.id,
        "symbol": s.sym,
        "tag": s.tag,
        "label": f.label,
        "level": symbols.get(&s.sym).filter(|d| s.func(d) == openecraft_core::symbols::Func::Terminal).and(s.own_level()),
        "function_text": f.function_text,
        "x": s.pos.x,
        "y": s.pos.y,
        "rotation": s.rot as u32 * 90,
        "mirror": s.mirror,
        "scale": openecraft_core::symlib::scale_of(&s.sym).1,
        "pins": pins,
    });
    if s.adopted {
        v["tag_adopted"] = true.into();
    }
    if s.is_placement() {
        v["placement_of"] = s.function.into();
    }
    if s.is_shield_point() {
        v["shield"] = s.shield.into();
    }
    let inputs = openecraft_core::symlib::inputs::values_of(&s.sym);
    if !inputs.is_empty() {
        v["inputs"] = json!(inputs);
    }
    v
}

pub fn page_json(prj: &Project, pg: &Page) -> Value {
    let mut v = json!({
        "name": pg.name,
        "description": pg.description,
        "kind": kind_name(pg.kind),
        "structure": structure::page_structure(pg),
        "full_name": prj.page_full_name(pg),
        "function": pg.function,
        "installation": pg.installation,
        "location": pg.location,
        "product": pg.product,
        "locked": pg.locked,
        "frame": pg.frame,
        "scale": pg.scale,
        "document": pg.graphics().document().map(|d| d.name.clone()),
    });
    for (key, value) in [("assignment", &pg.assignment), ("other", &pg.other)] {
        if !value.is_empty() {
            v[key] = value.clone().into();
        }
    }
    if let Some(g) = pg.own_grid() {
        v["grid"] = g.into();
    }
    if !pg.condition.is_empty() {
        v["condition"] = pg.condition.clone().into();
    }
    if !pg.designation.is_empty() {
        v["designation"] = json!(pg.designation);
    }
    if let PageKind::InstallationPlan(level) = pg.kind {
        v["level"] = level.into();
        let parts: Vec<&str> = openecraft_core::structure::Aspect::ALL.into_iter().filter(|a| pg.plan.tag_parts.get(*a)).map(|a| a.key()).collect();
        v["plan"] = json!({ "tags": pg.plan.tags, "circuit_colors": pg.plan.circuit_colors, "connections": pg.plan.connections, "room_names": pg.plan.room_names, "room_descriptions": pg.plan.room_descriptions, "legend": pg.plan.legend, "legend_at": pg.plan.legend_at.key(), "tag_size": pg.plan.tag_size, "room_size": pg.plan.room_size, "legend_size": pg.plan.legend_size, "symbol_scale": pg.plan.symbol_scale, "cabinet_scale": pg.plan.cabinet_scale, "tag_parts": parts, "rooms": pg.plan.rooms });
    }
    if let PageKind::Mounting(_) = pg.kind {
        v["tag_legend_at"] = json!(pg.tag_legend_at);
        v["enclosure_info"] = json!(!pg.hide_enclosure_info);
        v["show_scale"] = json!(!pg.hide_scale);
        v["mounting_defaults"] = mounting_defaults_json(&pg.mounting_defaults);
        v["mounting_face"] = pg.mounting_face.map_or("all", |f| f.key()).into();
        if !pg.mounting_views.is_empty() {
            v["views"] = pg.mounting_views.iter().map(|x| face_view_json(x, "enclosure_id", json!(x.enclosure.or(pg.kind.enclosure())), x.face.key())).collect();
        }
    }
    if let PageKind::Model(_) = pg.kind {
        let m = &pg.model;
        v["tag_legend_at"] = json!(pg.tag_legend_at);
        v["enclosure_info"] = json!(!pg.hide_enclosure_info);
        v["show_scale"] = json!(!pg.hide_scale);
        v["model_defaults"] = mounting_defaults_json(&m.defaults);
        v["model"] = json!({
            "dir": m.dir.key(),
            "section": m.section.map(|p| json!({ "axis": p.axis.key(), "at": p.at, "flip": p.flip })),
            "explode": m.explode,
            "explode_axis": m.explode_axis.key(),
            "dimensions": m.dimensions.iter().map(|d| json!({ "a": d.a, "b": d.b })).collect::<Vec<_>>(),
            "lineup": m.lineup,
            "views": if m.placed.is_empty() {
                model_views_json(m)
            } else {
                m.placed.iter().map(|x| model_view_place_json(x, "enclosure_id", json!(x.enclosure.or(pg.kind.enclosure())))).collect()
            },
        });
    }
    v
}

/// A gap: mm on the page, `none` where the views stand as they were put, null as the level above has it.
fn gap_json(gap: Option<openecraft_core::model::Gap>) -> Value {
    match gap {
        None => Value::Null,
        Some(openecraft_core::model::Gap::Placed) => json!("none"),
        Some(openecraft_core::model::Gap::Mm(mm)) => json!(mm),
    }
}

fn decimals_key(d: openecraft_core::model::Decimals) -> String {
    match d {
        openecraft_core::model::Decimals::Auto => "auto".to_string(),
        openecraft_core::model::Decimals::Places(n) => n.to_string(),
    }
}

fn hex_key([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn unit_key(u: openecraft_core::model::DimUnit) -> &'static str {
    if u == openecraft_core::model::DimUnit::None { "none" } else { u.symbol() }
}

/// What the views and dimensions of a mounting layout page take from it; null: as the program has it.
pub fn mounting_defaults_json(d: &openecraft_core::model::MountingDefaults) -> Value {
    json!({
        "title": d.title, "name_height": d.title_height, "description_height": d.below_height, "name_color": d.title_color.map(hex_key), "plate_height": d.plate_height, "horizontal_gap": gap_json(d.gaps[0]), "vertical_gap": gap_json(d.gaps[1]), "tag_height": d.tag_height, "smallest_tag": d.tag_min, "tag_orientation": d.tag_orientation.map(|o| o.key()), "tag_background": d.tag_background,
        "overall_width": overall_json(&d.overall_width, ["bottom", "top"]), "overall_height": overall_json(&d.overall_height, ["left", "right"]),
        "dimensions": dim_look_json(&d.look),
    })
}

fn dim_look_json(look: &openecraft_core::model::DimLook) -> Value {
    json!({ "text": look.text, "text_height": look.height, "decimals": look.decimals.map(decimals_key), "unit": look.unit.map(unit_key), "line_end": look.end.map(|e| e.key()), "line_end_size": look.end_size, "color": look.color.map(hex_key) })
}

fn face_dims_json(dims: &[openecraft_core::model::FaceDim]) -> Value {
    use openecraft_core::model::DimKind;
    let one = |d: &openecraft_core::model::FaceDim| {
        let direction = match d.kind {
            DimKind::Horizontal => "horizontal",
            DimKind::Vertical => "vertical",
            _ => "aligned",
        };
        json!({ "from": d.a, "to": d.b, "direction": direction, "offset": d.offset, "length": openecraft_core::render::face_dims::length(d), "look": dim_look_json(&d.look) })
    };
    dims.iter().map(one).collect()
}

fn overall_json(of: &openecraft_core::model::OverallDim, names: [&str; 2]) -> Value {
    use openecraft_core::model::DimSide;
    let side = of.side.map(|side| match side {
        DimSide::Near => names[0],
        DimSide::Far => names[1],
        DimSide::None => "none",
    });
    json!({ "side": side, "offset": of.offset, "look": dim_look_json(&of.look) })
}

/// A view placed by hand, its enclosure given as `key`.
fn face_view_json(v: &openecraft_core::model::FaceView, key: &str, enclosure: Value, face: &str) -> Value {
    let hidden: Vec<&str> = [(v.hide_devices, "devices"), (v.hide_profiles, "rails"), (v.hide_tags, "tags"), (v.hide_plates, "plates")].into_iter().filter(|h| h.0).map(|h| h.1).collect();
    let mut out = json!({
        "face": face, "at": v.at, "scale": v.scale, "independent": v.independent, "region": v.region, "detail": v.detail,
        "overall_dimensions": v.overall, "dimensions": face_dims_json(&v.dims),
        "overall_width": overall_json(&v.overall_width, ["bottom", "top"]), "overall_height": overall_json(&v.overall_height, ["left", "right"]),
        "horizontal_gap": gap_json(v.gaps[0]), "vertical_gap": gap_json(v.gaps[1]), "title": v.title, "title_below": v.title_below,
        "name_height": v.title_height, "description_height": v.below_height, "name_color": v.title_color.map(hex_key), "plate_height": v.plate_height,
        "hide": hidden, "door_outline": v.door_outline, "door_inside": v.door_inside, "numbers": !v.own_tags, "tag_height": v.tag_height,
        "smallest_tag": v.tag_min, "tag_orientation": v.tag_orientation.map(|o| o.key()), "tag_background": v.tag_background,
    });
    out[key] = enclosure;
    out
}

pub fn face_views_json(prj: &Project, kind: PageKind, views: &[openecraft_core::model::FaceView]) -> Value {
    use openecraft_core::panel::EnclosureExt;
    let one = |v: &openecraft_core::model::FaceView| {
        let e = openecraft_core::render::view_enclosure(prj, kind, v);
        let face = e.map_or_else(|| v.face.key().to_string(), |e| e.face_key(v.face).to_string());
        face_view_json(v, "enclosure", json!(e.map(|e| &e.name)), &face)
    };
    views.iter().map(one).collect()
}

/// The views of a model view page, the first one first.
pub fn model_views_json(m: &openecraft_core::model::ModelView) -> Value {
    m.places().iter().map(|v| json!({ "dir": v.dir.key(), "doors": v.doors, "overall_dimensions": v.overall, "at": v.at })).collect()
}

/// One placed 3D model view, its enclosure given as `key`.
fn model_view_place_json(v: &openecraft_core::model::ViewPlace, key: &str, enclosure: Value) -> Value {
    let hidden: Vec<&str> = [(v.hide_devices, "devices"), (v.hide_profiles, "rails"), (v.hide_tags, "tags"), (v.hide_plates, "plates")].into_iter().filter(|h| h.0).map(|h| h.1).collect();
    let mut out = json!({
        "dir": v.dir.key(), "doors": v.doors, "lineup": v.lineup,
        "section": v.section.map(|p| json!({ "axis": p.axis.key(), "at": p.at, "flip": p.flip })),
        "explode": v.explode, "explode_axis": v.explode_axis.key(),
        "at": v.at, "scale": v.scale, "independent": v.independent, "region": v.region, "detail": v.detail,
        "overall_dimensions": v.overall, "dimensions": face_dims_json(&v.dims),
        "overall_width": overall_json(&v.overall_width, ["bottom", "top"]), "overall_height": overall_json(&v.overall_height, ["left", "right"]),
        "horizontal_gap": gap_json(v.gaps[0]), "vertical_gap": gap_json(v.gaps[1]), "title": v.title, "title_below": v.title_below,
        "name_height": v.title_height, "description_height": v.below_height, "name_color": v.title_color.map(hex_key), "plate_height": v.plate_height,
        "hide": hidden, "numbers": !v.own_tags, "tag_height": v.tag_height,
        "smallest_tag": v.tag_min, "tag_orientation": v.tag_orientation.map(|o| o.key()), "tag_background": v.tag_background,
    });
    out[key] = enclosure;
    out
}

pub fn model_placed_views_json(prj: &Project, kind: PageKind, views: &[openecraft_core::model::ViewPlace]) -> Value {
    let one = |v: &openecraft_core::model::ViewPlace| {
        let e = openecraft_core::render::model_views::view_enclosure(prj, kind, v);
        model_view_place_json(v, "enclosure", json!(e.map(|e| &e.name)))
    };
    views.iter().map(one).collect()
}

/// No upper bound for [`num_in`].
pub const NO_MAX: f32 = f32::MAX;
/// No upper bound for [`int_in`].
pub const NO_LIMIT: i64 = i64::MAX;

fn range_error(name: &str, min: f64, max: f64, unbounded: bool) -> String {
    let message = match (unbounded, min == 0.0) {
        (true, true) => tr_fmt!("{} must not be negative", name),
        (true, false) => tr_fmt!("{} must be at least {}", name, min),
        (false, _) => tr_fmt!("{} must be between {} and {}", name, min, max),
    };
    crate::coded(crate::ErrorKind::OutOfRange, message)
}

/// A number parameter from `min` to `max` ([`NO_MAX`]: no upper bound); a value out
/// of range is an error instead of a silent correction.
pub fn num_in(a: &Args, name: &str, min: f32, max: f32) -> Result<Option<f32>, String> {
    match a.num(name) {
        // A number of the JSON that no `f32` holds: `Args::num` made it infinite.
        Some(v) if v.is_infinite() => Err(too_large(name, a.value(name))),
        Some(v) if !(v.is_finite() && v >= min && v <= max) => Err(range_error(name, min.into(), max.into(), max == NO_MAX)),
        v => Ok(v),
    }
}

/// The refusal of a number `value` of parameter `name` that is finite as JSON but too large to be kept (an
/// infinite `f32`).
pub fn too_large(name: &str, value: Option<&Value>) -> String {
    crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("{}: {} is too large", name, value.map(Value::to_string).unwrap_or_default()))
}

/// An integer parameter from `min` to `max` ([`NO_LIMIT`] or the largest `u32`: no
/// upper bound worth naming).
pub fn int_in(a: &Args, name: &str, min: i64, max: i64) -> Result<Option<i64>, String> {
    match a.int(name) {
        Some(v) if !(min..=max).contains(&v) => Err(range_error(name, min as f64, max as f64, v < min && max >= i64::from(u32::MAX))),
        v => Ok(v),
    }
}

pub fn enclosure_index(prj: &Project, name: &str) -> Result<usize, String> {
    prj.layout.enclosures.iter().position(|e| e.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure named {}", name)))
}
