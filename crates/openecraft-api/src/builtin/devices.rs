//! Device commands: list, rename, delete, assign parts, accessories of their parts.

use crate::builtin::common::{int_in, num_in, page_index};
use crate::params::{optional, param, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::allocation::{upgrade, DeviceTags, Reuse, TagFormat};
use openecraft_core::geom::p;
use openecraft_core::index::Index;
use openecraft_core::letter_codes;
use openecraft_core::model::Project;
use openecraft_core::numbering::{self, DeviceNumbering};
use openecraft_core::ops;
use openecraft_core::panel;
use openecraft_core::parts::{self, PartsDb};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct Devices;

impl Plugin for Devices {
    fn info(&self) -> Info {
        info("devices", tr_const!("Devices"), tr_const!("Lists and renames devices, adds accessories to their parts"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_devices",
        help: tr_const!("Lists the devices with cross references and assigned parts"),
        params: &[],
        run: |c, a| list_devices(c.project(), a),
    },
    CtxSpec {
        name: "list_placements",
        help: tr_const!("Lists where a device appears: its symbols on pages and its items in the panel layout, each with its representation type (multi_line, single_line, overview, panel_2d, layout_3d …)"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: |c, a| list_placements(c.project(), a),
    },
    CtxSpec {
        name: "list_accessories",
        help: tr_const!("Lists the accessories that fit a part or the parts of a device, and the parts an accessory fits (project parts, built-in and bundled catalogs)"),
        params: &[
            optional("tag", Kind::Str, tr_const!("Device tag: the accessories that can still be added to its parts")),
            optional("part", Kind::Str, tr_const!("Part number")),
        ],
        run: |c, a| list_accessories(c.project(), a),
    },
    CtxSpec {
        name: "list_unplaced",
        help: tr_const!("Lists PLC channels and functions of the assigned parts that are not placed yet, with the symbol, tag, label and pins for place_symbol"),
        params: &[],
        run: |c, a| list_unplaced(c.project(), a),
    },
    CtxSpec {
        name:"add_device_part",
        help:tr_const!("Assigns a part with a per-terminal or total quantity to a device"),
        params:&[param("tag",Kind::Str,tr_const!("Device tag")),param("part",Kind::Str,tr_const!("Part number")),
            optional("count",Kind::Int,tr_const!("Quantity (default 1)")),optional("total",Kind::Bool,tr_const!("Count once for the whole device or terminal strip"))],
        run:add_device_part,
    },
    CtxSpec {
        name:"set_device_part_quantity",
        help:tr_const!("Changes the quantity and counting mode of an assigned part"),
        params:&[param("tag",Kind::Str,tr_const!("Device tag")),param("index",Kind::Int,tr_const!("Assigned part index (1-based)")),
            optional("count",Kind::Int,tr_const!("Quantity (default 1)")),optional("total",Kind::Bool,tr_const!("Count once for the whole device or terminal strip"))],
        run:set_device_part_quantity,
    },
    CtxSpec {
        name: "remove_device_part",
        help: tr_const!("Removes a part reference of a device by its id, with the accessories that accompany it"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag")), param("id", Kind::Int, tr_const!("Id of the part reference (list_devices)"))],
        run: remove_device_part,
    },
    CtxSpec {
        name: "replace_device_part",
        help: tr_const!("Gives a part reference of a device another part; the reference keeps its id, quantity and accessories"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("id", Kind::Int, tr_const!("Id of the part reference (list_devices)")),
            param("part", Kind::Str, tr_const!("Part number")),
        ],
        run: replace_device_part,
    },
    CtxSpec {
        name: "rename_device",
        help: tr_const!("Renames a device with all its functions"),
        params: &[
            param("tag", Kind::Str, tr_const!("Current device tag")),
            param("new_tag", Kind::Str, tr_const!("New device tag")),
            optional("merge", Kind::Bool, tr_const!("Join the device of the new tag when it exists: functions, parts and data go to it (default off)")),
        ],
        run: rename_device,
    },
    CtxSpec {
        name: "delete_device",
        help: tr_const!("Deletes a device from the whole project: its functions on all pages, its places in the panel layout and its device data"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: delete_device,
    },
    CtxSpec {
        name: "rename_symbol_device",
        help: tr_const!("Renames the device or cable referenced by a placed function"),
        params: &[
            param("id", Kind::Int, tr_const!("Symbol id")),
            param("new_tag", Kind::Str, tr_const!("New device tag")),
        ],
        run: rename_symbol_device,
    },
    CtxSpec {
        name: "add_accessory",
        help: tr_const!("Adds an accessory to a device; it must fit one of the device's parts"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("part", Kind::Str, tr_const!("Part number of the accessory")),
            optional("count", Kind::Int, tr_const!("Quantity (default 1)")),
        ],
        run: add_accessory,
    },
    CtxSpec {
        name: "select_part",
        help: tr_const!("Device selection: makes a part the main part of a device and fills its placed functions from the part's function templates; lists the templates paired with functions, the open ones, the functions no template provides and the functions whose designations it replaced"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("part", Kind::Str, tr_const!("Part number")),
        ],
        run: select_part,
    },
    CtxSpec {
        name: "add_accessories",
        help: tr_const!("Adds the required accessories the parts of a device lack, each as an accessory of the part that requires it"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: add_accessories,
    },
    CtxSpec {
        name: "open_templates",
        help: tr_const!("Lists the function templates of a device's parts that no placed function fills, each with its number among the templates of the parts"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: |c, a| open_templates(c.project(), a),
    },
    CtxSpec {
        name: "unpaired_functions",
        help: tr_const!("Lists the placed functions of a device that no function template of its parts provides"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: |c, a| unpaired_functions(c.project(), a),
    },
    CtxSpec {
        name: "place_open_template",
        help: tr_const!("Places a function of a device from a function template no placed function fills yet, with the template's connection point designations; the function keeps the template"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            optional("template", Kind::Int, tr_const!("Number of the template as open_templates lists it (default: the first open one)")),
            crate::builtin::common::PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
        ],
        run: |c, a| c.edit(|p| place_open_template(p, a)),
    },
    CtxSpec {
        name: "replace_part",
        help: tr_const!("Replaces a part assigned to a device by another part: it keeps the place, the quantity and the functions bound to the part it replaces; the connection point designations stay"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("old", Kind::Str, tr_const!("Part number assigned now")),
            param("part", Kind::Str, tr_const!("New part number")),
        ],
        run: replace_part,
    },
    CtxSpec {
        name: "renumber_devices",
        help: tr_const!("Numbers the device tags per structure and identifying letter in schematic order (page, column, top to bottom)"),
        params: &[
            optional("format", Kind::Str, tr_const!("Format of the device name, an expression of the format language: letter, n (counter, alone or as pad(n, width)), page, column and row joined with &; default the project's tag format (device_tags), else letter & n")),
            optional("start", Kind::Int, tr_const!("First counter value (default 1)")),
            optional("step", Kind::Int, tr_const!("Counting step (default 1)")),
            optional("pages", Kind::Str, tr_const!("Only devices on these pages (names separated by commas)")),
            optional("letters", Kind::Str, tr_const!("Only these identifying letters (separated by commas, e.g. K,Q)")),
            optional("terminals", Kind::Bool, tr_const!("Also renumber terminal strips, plugs and PLC cards")),
            optional("dry_run", Kind::Bool, tr_const!("Only list the new tags, change nothing")),
            optional("letter_codes", Kind::Bool, tr_const!("First give the devices whose letters do not fit the project's letter codes the code of their class (-K3 to -QA3, with all their functions)")),
        ],
        run: renumber_devices,
    },
    CtxSpec {
        name: "device_tags",
        help: tr_const!("Sets how new devices get their tags (only the given settings) and shows it: by the format, which may name the page, column and row where the device is placed, or by identifying letters and a counter"),
        params: &[
            optional("by_format", Kind::Bool, tr_const!("Tag new devices by the format (default off: letter & n)")),
            optional("format", Kind::Str, tr_const!("Format of the device name, an expression of the format language: letter, n (counter, alone or as pad(n, width)), page, column and row joined with &; e.g. letter & pad_digits(page, 2) & \".\" & column & row gives -Q09.2B")),
            optional("letter", Kind::Str, tr_const!("Identifying letters whose own format letter_format sets (e.g. Q)")),
            optional("letter_format", Kind::Str, tr_const!("Format of the identifying letters of letter; empty: the general format")),
            optional("start", Kind::Int, tr_const!("First counter value (default 1)")),
            optional("step", Kind::Int, tr_const!("Counting step (default 1)")),
            optional("reuse", Kind::Str, tr_const!("never (a freed number is not given again) or fill_gaps (the lowest free number)")),
        ],
        run: device_tags,
    },
    CtxSpec {
        name: "next_device_tag",
        help: tr_const!("Shows the tag a new device of the identifying letters would get, placed at a point of a page (nothing changes)"),
        params: &[
            param("letter", Kind::Str, tr_const!("Identifying letters (e.g. Q)")),
            optional("page", Kind::Str, tr_const!("Page name; without one the tag has no place")),
            optional("x", Kind::Num, tr_const!("X in mm")),
            optional("y", Kind::Num, tr_const!("Y in mm")),
        ],
        run: |c, a| next_device_tag(c.project(), a),
    },
];

fn reuse_code(r: Reuse) -> &'static str {
    match r {
        Reuse::Never => "never",
        Reuse::FillGaps => "fill_gaps",
    }
}

fn device_tags_json(s: &DeviceTags) -> Value {
    json!({ "by_format": s.by_format, "format": s.format, "letters": s.letters, "start": s.start, "step": s.step, "reuse": reuse_code(s.reuse) })
}

fn device_tags(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let mut s = ctx.project().device_tags.clone();
    if let Some(v) = a.value("by_format") {
        s.by_format = v.as_bool().unwrap_or_default();
    }
    // A format in the syntax of older versions is stored as the expression it stands for.
    let expr = |f: &str| upgrade(f).unwrap_or_else(|| f.to_string());
    if let Some(v) = a.str("format") {
        s.format = expr(v.trim());
    }
    match (a.str("letter").map(str::trim), a.str("letter_format").map(str::trim)) {
        (Some(letter), Some("")) => _ = s.letters.remove(letter),
        (Some(letter), Some(f)) => _ = s.letters.insert(letter.to_string(), expr(f)),
        (None, None) => {}
        _ => return Err(tr("Give letter and letter_format together").into()),
    }
    if let Some(v) = int_in(a, "start", 0, u32::MAX.into())? {
        s.start = v as u32;
    }
    if let Some(v) = int_in(a, "step", 1, u32::MAX.into())? {
        s.step = v as u32;
    }
    if let Some(v) = a.str("reuse") {
        let v = v.trim().to_ascii_lowercase();
        s.reuse = [Reuse::Never, Reuse::FillGaps].into_iter().find(|r| reuse_code(*r) == v).ok_or_else(|| tr_fmt!("Unknown value for reuse: {} (never or fill_gaps)", v))?;
    }
    s.check()?;
    let shown = device_tags_json(&s);
    ctx.edit(|prj| {
        prj.device_tags = s;
        Ok(())
    })?;
    Ok(shown)
}

fn next_device_tag(prj: &Project, a: &Args) -> Result<Value, String> {
    let letter = a.req("letter").trim();
    if letter.is_empty() || !letter.chars().all(char::is_alphabetic) {
        return Err(tr_fmt!("'{}' is not an identifying letter", letter));
    }
    let at = match a.str("page") {
        Some(name) => {
            let page = page_index(prj, name)?;
            let (x, y) = (num_in(a, "x", -1e6, 1e6)?.unwrap_or_default(), num_in(a, "y", -1e6, 1e6)?.unwrap_or_default());
            Some((page, p(x, y)))
        }
        None => None,
    };
    let structure = at.map(|(page, pos)| openecraft_core::structure::scope(&prj.pages[page], pos).structure()).unwrap_or_default();
    Ok(json!({ "tag": prj.preview_device_tag(at, &structure, letter, &Default::default()) }))
}

/// The parts accessories are looked up in: the generic catalog and the manufacturer
/// catalogs shipped with OpenECraft.
fn accessory_db() -> PartsDb {
    PartsDb::new(parts::bundled::default_parts())
}

fn add_device_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag=a.req("tag").trim();let number=a.req("part").trim();
    if tag.is_empty() {return Err(tr("Device tag must not be empty").into());}
    let part=prj.parts.iter().chain(parts::catalog()).find(|p|p.number==number).cloned().ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}",number)))?;
    let count=int_in(a,"count",0,u32::MAX.into())?.unwrap_or(1) as u32;let total=a.flag("total");
    if count==0 && !total {return Err(tr("Zero quantity requires total counting mode").into());}
    if !prj.parts.iter().any(|p|p.number==number) {prj.parts.push(part);}
    let data=prj.devices.entry(tag.into()).or_default();
    let index=if let Some(index)=data.parts.iter().position(|p|p.number==number && p.total==total) {
        data.parts[index].count=data.parts[index].count.checked_add(count).ok_or_else(||tr("Part quantity exceeds the supported range").to_string())?;index
    } else {data.parts.push(parts::PartRef {number:number.into(),count,total, ..Default::default()});data.parts.len()-1};
    // The new row gets its id and role now, so that the answer names them.
    prj.settle_part_refs();
    Ok(json!({"tag":tag,"index":index+1,"part":prj.devices[tag].parts[index]}))
    })
}

fn set_device_part_quantity(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag=a.req("tag");let index=int_in(a,"index",1,u32::MAX.into())?.unwrap_or(1) as usize-1;
    let count=int_in(a,"count",0,u32::MAX.into())?.map(|v|v as u32);
    let total=a.value("total").and_then(Value::as_bool);
    let data=prj.devices.get_mut(tag).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}",tag)))?;
    let part=data.parts.get_mut(index).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No part assignment {} on device {}",index+1,tag)))?;
    if count.unwrap_or(part.count)==0 && !total.unwrap_or(part.total) {return Err(tr("Zero quantity requires total counting mode").into());}
    if let Some(count)=count {part.count=count;}
    if let Some(total)=total {part.total=total;}
    Ok(json!({"tag":tag,"index":index+1,"part":part}))
    })
}

/// The row `id` of the parts of device `tag`, by its position.
fn part_row(prj: &Project, tag: &str, id: u64) -> Result<usize, String> {
    let data = prj.devices.get(tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)))?;
    data.parts.iter().position(|r| r.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No part reference {} on device {}", id, tag)))
}

fn remove_device_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("tag");
        let id = int_in(a, "id", 1, i64::MAX)?.unwrap_or_default() as u64;
        part_row(prj, tag, id)?;
        let removed = openecraft_core::model::part_refs::remove(&mut prj.devices.get_mut(tag).expect("checked").parts, id);
        Ok(json!({ "tag": tag, "removed": removed }))
    })
}

fn replace_device_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (tag, number) = (a.req("tag"), a.req("part").trim());
        let id = int_in(a, "id", 1, i64::MAX)?.unwrap_or_default() as u64;
        let at = part_row(prj, tag, id)?;
        let db = accessory_db();
        let accessory = parts::find_part(prj, Some(&db), number).map(|p| p.accessory).ok_or_else(|| unknown_part(Some(prj), number, None))?;
        let row = &prj.devices[tag].parts[at];
        if accessory != (row.role == parts::PartRole::Accessory) {
            return Err(tr_fmt!("{} cannot take the place of {}: one is an accessory, the other is not", number, row.number));
        }
        let total = row.total;
        // The same replacement as `replace_part`: bound functions follow, a row of the part there already takes the quantity.
        let required = !openecraft_core::settings::get_bool(prj, openecraft_core::settings::SKIP_REQUIRED_ACCESSORIES);
        parts::replace_row(prj, &db, tag, id, number, required)?;
        let rows = &prj.devices[tag].parts;
        let row = rows.iter().find(|r| r.id == id).or_else(|| rows.iter().find(|r| r.number == number && r.total == total));
        Ok(json!({ "tag": tag, "part": row }))
    })
}

fn brief(p: &parts::Part) -> Value {
    json!({ "number": p.number, "description": p.description, "mount": p.accessory_mount.key() })
}

fn list_accessories(prj: &Project, a: &Args) -> Result<Value, String> {
    let db = accessory_db();
    if let Some(tag) = a.str("tag").filter(|t| !t.trim().is_empty()) {
        if !prj.devices.contains_key(tag) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
        }
        let choices: Vec<Value> = parts::accessory_choices(prj, Some(&db), tag).into_iter().map(|(p, main)| json!({ "fits": main, "accessory": brief(&p) })).collect();
        return Ok(json!({ "tag": tag, "accessories": choices }));
    }
    let number = a.str("part").filter(|n| !n.trim().is_empty()).ok_or_else(|| tr("Give a device tag or a part number").to_string())?;
    let pool: Vec<parts::Part> = prj.parts.iter().cloned().chain(db.into_parts().into_iter().filter(|p| !prj.parts.iter().any(|q| q.number == p.number))).collect();
    let part = pool.iter().find(|p| p.number == number).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}", number)))?;
    let accessories: Vec<Value> = parts::accessory::accessories_of(&pool, part).into_iter().map(brief).collect();
    let fits: Vec<Value> = parts::accessory::mains_of(&pool, part).into_iter().map(|p| json!({ "number": p.number, "description": p.description })).collect();
    Ok(json!({ "part": number, "accessory": part.accessory, "mount": part.accessory_mount.key(), "accessories": accessories, "fits": fits }))
}

fn add_accessory(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let (tag, number) = (a.req("tag").trim(), a.req("part").trim());
    let count = int_in(a, "count", 1, 999)?.unwrap_or(1) as u32;
    let main = parts::add_accessory(prj, &accessory_db(), tag, number, count)?;
    let assigned: Vec<Value> = prj.devices[tag].parts.iter().map(|r| json!({ "number": r.number, "count": r.count })).collect();
    Ok(json!({ "tag": tag, "accessory": number, "fits": main, "parts": assigned }))
    })
}

fn add_accessories(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag = a.req("tag").trim();
    check_tag(prj, tag)?;
    let added = parts::add_required_accessories(prj, &accessory_db(), tag, None);
    Ok(json!({ "tag": tag, "added": added }))
    })
}

fn select_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let (tag, number) = (a.req("tag").trim(), a.req("part").trim());
    check_tag(prj, tag)?;
    let db = accessory_db();
    if parts::find_part(prj, Some(&db), number).is_none() {
        return Err(unknown_part(Some(prj), number, None));
    }
    let required = !openecraft_core::settings::get_bool(prj, openecraft_core::settings::SKIP_REQUIRED_ACCESSORIES);
    let had: Vec<u64> = prj.devices.get(tag).map(|d| d.parts.iter().map(|r| r.id).collect()).unwrap_or_default();
    let parts::Selection { pairing, replaced } = parts::select_part(prj, &db, tag, number, required)?;
    // The required accessories the selection added (roadmap 2.22).
    let accessories: Vec<&str> = prj.devices[tag].parts.iter().filter(|r| r.role == parts::PartRole::Accessory && !had.contains(&r.id)).map(|r| r.number.as_str()).collect();
    // The channels of a PLC card share the card's id: they carry their channel index.
    let function = |f: &parts::PlacedFn| {
        let mut v = json!({ "id": f.id });
        if let Some(c) = f.channel {
            v["channel"] = json!(c);
        }
        v
    };
    let pairs: Vec<Value> = pairing.pairs.iter().map(|(f, t)| {
        let mut v = function(f);
        v["template"] = json!(t);
        v
    }).collect();
    let unpaired: Vec<Value> = pairing.unpaired.iter().map(function).collect();
    // Designations the function had of its own and the template replaced.
    let replaced: Vec<Value> = replaced.iter().map(|(id, was)| json!({ "id": id, "was": was })).collect();
    Ok(json!({ "tag": tag, "part": number, "paired": pairs, "open": pairing.open, "unpaired": unpaired, "replaced": replaced, "accessories": accessories }))
    })
}

/// A device with functions or with parts (roadmap 2.22: templates can be open before a function is placed).
fn check_device(prj: &Project, tag: &str) -> Result<(), String> {
    if prj.devices.contains_key(tag) { Ok(()) } else { check_tag(prj, tag) }
}

fn open_json(open: &[(u32, parts::FunctionTemplate)]) -> Value {
    let template = |n: &u32, t: &parts::FunctionTemplate| {
        let mut v = json!({ "template": n, "kind": t.kind, "pins": t.pins });
        // The channel the template stands for ("Channel A"): the function text of a function placed from it.
        if !t.description.trim().is_empty() {
            v["description"] = json!(t.description.trim());
        }
        v
    };
    Value::Array(open.iter().map(|(n, t)| template(n, t)).collect())
}

fn open_templates(prj: &Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    check_device(prj, tag)?;
    Ok(open_json(&parts::open_templates(prj, Some(&accessory_db()), tag)))
}

fn unpaired_functions(prj: &Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    check_device(prj, tag)?;
    let function = |f: &parts::PlacedFn| match f.channel {
        Some(c) => json!({ "id": f.id, "channel": c }),
        None => json!({ "id": f.id }),
    };
    Ok(Value::Array(parts::unpaired_functions(prj, Some(&accessory_db()), tag).iter().map(function).collect()))
}

fn place_open_template(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    check_device(prj, tag)?;
    let db = accessory_db();
    let open = parts::open_templates(prj, Some(&db), tag);
    let (n, t) = match a.int("template") {
        Some(n) => open.iter().find(|(i, _)| i64::from(*i) == n).ok_or_else(|| tr_fmt!("Template {} of {} is not open", n, tag))?,
        None => open.first().ok_or_else(|| tr_fmt!("{} has no open function template", tag))?,
    };
    let (n, pins, channel) = (*n, t.pin_list(), t.description.trim().to_string());
    // Terminals, plug pins and PLC points have their own numbering (strips, plugs, PLC cards).
    if matches!(t.kind, parts::FnKind::Terminal | parts::FnKind::PlugPin | parts::FnKind::PlcInput | parts::FnKind::PlcOutput | parts::FnKind::PlcAnalogInput | parts::FnKind::PlcAnalogOutput) {
        return Err(tr_fmt!("{} functions are placed with their strip, plug or card", tr(t.kind.title())));
    }
    let symbol = openecraft_core::unplaced::symbol_with_pins(t.kind, pins.len()).ok_or_else(|| tr_fmt!("No symbol draws a {} function with {} connection points", tr(t.kind.title()), pins.len()))?;
    let mut args = serde_json::Map::new();
    for (k, v) in [("page", json!(a.req("page"))), ("symbol", json!(symbol)), ("x", json!(a.num("x").unwrap_or_default())), ("y", json!(a.num("y").unwrap_or_default())), ("tag", json!(tag)), ("pins", json!(pins.join(","))), ("function_text", json!(channel))] {
        args.insert(k.into(), v);
    }
    let mut out = super::drawing::place_symbol(prj, &Args(&args))?;
    // A short tag takes the structure of the page: there it may name another device.
    if let Some(placed) = out["tag"].as_str().filter(|t| *t != tag) {
        return Err(tr_fmt!("{} would be {} on page {}: place the function on a page of its structure", tag, placed, a.req("page")));
    }
    let id = out["id"].as_u64().ok_or("placed symbol without id")?;
    if let Some(s) = prj.pages.iter_mut().filter(|pg| pg.symbols.iter().any(|s| s.id == id)).flat_map(|pg| pg.symbols.iter_mut()).find(|s| s.id == id) {
        s.template = n;
    }
    out["template"] = json!(n);
    out["open"] = open_json(&parts::open_templates(prj, Some(&db), tag));
    Ok(out)
}

fn replace_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let (tag, old, number) = (a.req("tag").trim(), a.req("old").trim(), a.req("part").trim());
    check_tag(prj, tag)?;
    let db = accessory_db();
    if parts::find_part(prj, Some(&db), number).is_none() {
        return Err(unknown_part(Some(prj), number, None));
    }
    let required = !openecraft_core::settings::get_bool(prj, openecraft_core::settings::SKIP_REQUIRED_ACCESSORIES);
    parts::replace_part(prj, &db, tag, old, number, required)?;
    let assigned: Vec<Value> = prj.devices[tag].parts.iter().map(|r| json!({ "number": r.number, "count": r.count })).collect();
    Ok(json!({ "tag": tag, "old": old, "part": number, "parts": assigned }))
    })
}

fn list_unplaced(prj: &Project, _: &Args) -> Result<Value, String> {
    let item = |kind: &str, u: openecraft_core::unplaced::Unplaced| json!({ "kind": kind, "tag": u.tag, "symbol": u.symbol, "label": u.label, "pins": u.pins, "title": u.title });
    let mut v: Vec<Value> = openecraft_core::unplaced::plc_channels(prj).into_iter().map(|u| item("plc_channel", u)).collect();
    v.extend(openecraft_core::unplaced::device_functions(prj, None).into_iter().map(|u| item("function", u)));
    v.extend(openecraft_core::unplaced::potentials(prj).into_iter().map(|u| item("potential", u)));
    Ok(Value::Array(v))
}

/// Page indices of a comma separated list of page names.
pub(crate) fn page_list(prj: &Project, list: Option<&str>) -> Result<Vec<usize>, String> {
    list.unwrap_or_default().split(',').map(str::trim).filter(|s| !s.is_empty()).map(|name| page_index(prj, name)).collect()
}

fn renumber_devices(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let defaults = DeviceNumbering::default();
    let own = &prj.device_tags;
    let format = a.str("format").map(str::trim).filter(|f| !f.is_empty()).map(str::to_string)
        .unwrap_or_else(|| if own.by_format { own.format.clone() } else { defaults.format });
    TagFormat::parse(&format)?;
    let opts = DeviceNumbering {
        format,
        start: int_in(a, "start", 0, u32::MAX.into())?.map_or(defaults.start, |v| v as u32),
        step: int_in(a, "step", 1, u32::MAX.into())?.map_or(defaults.step, |v| v as u32),
        pages: page_list(prj, a.str("pages"))?,
        letters: crate::builtin::common::words(a.str("letters").unwrap_or_default()).into_iter().map(String::from).collect(),
        skip_terminals: !a.flag("terminals"),
    };
    let (dry, retag) = (a.flag("dry_run"), a.flag("letter_codes"));
    let mut copy = None;
    let prj = if dry && retag { copy.insert(prj.clone()) } else { prj };
    let retagged = match retag.then(|| letter_codes::scheme(prj)) {
        Some(Some(s)) => letter_codes::convert(prj, &s)?,
        Some(None) => return Err(tr("The project has no letter codes: choose a scheme or set the codes of the classes").into()),
        None => Vec::new(),
    };
    let renamed = if dry && !retag { numbering::plan_devices(prj, &opts) } else { numbering::renumber_devices(prj, &opts) };
    let pairs = |v: &[(String, String)]| v.iter().map(|(old, new)| json!({ "old": old, "new": new })).collect::<Vec<_>>();
    let mut v = json!({ "renamed": pairs(&renamed) });
    if retag {
        v["letter_codes"] = pairs(&retagged).into();
    }
    Ok(v)
    })
}

fn list_placements(prj: &Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::cross_select::placements::{placements, Container};
    let tag = a.req("tag").trim();
    let found = placements(prj, tag);
    // A device of the project that is placed nowhere has an empty list.
    if found.is_empty() && !prj.unplaced_tags().any(|t| t == tag) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
    }
    let mains = openecraft_core::placements::main_candidates(prj, tag);
    let sites = if found.iter().any(|p| p.ty.key == "layout_3d") { panel::site_poses(prj) } else { Vec::new() };
    Ok(Value::Array(
        found
            .iter()
            .map(|p| {
                let (page, enclosure) = match p.container {
                    Container::Page(i) => (Some(prj.pages[i].name.as_str()), None),
                    Container::Enclosure(e) => (None, Some(prj.layout.enclosures[e].name.as_str())),
                };
                let mut v = json!({ "type": p.ty.key, "page": page, "enclosure": enclosure, "id": p.id, "x": p.x, "y": p.y, "main_allowed": p.ty.main_allowed, "analysed": p.analysed });
                let function = match p.container {
                    Container::Page(_) => Some(prj.function_id(p.id).unwrap_or(p.id)),
                    Container::Enclosure(e) => prj.layout.enclosures[e].item(p.id).and_then(|it| openecraft_core::placements::item_function(prj, it)),
                };
                v["function"] = function.into();
                v["main"] = function.is_some_and(|f| mains.contains(&f)).into();
                if let (Container::Enclosure(e), "layout_3d") = (p.container, p.ty.key) {
                    add_poses(prj, &sites, e, p.id, &mut v);
                }
                v
            })
            .collect(),
    ))
}

/// The pose of the panel item `id` of the enclosure `ei` as `pose` (with its `size`), `support` and `room`.
fn add_poses(prj: &Project, sites: &[panel::SitePose], ei: usize, id: u64, v: &mut Value) {
    use openecraft_core::panel::poses::{pose, pose_in_room, pose_on_support, Pose};
    // Without the noise of the last digits.
    let rounded = |list: &[f32]| list.iter().map(|x| (f64::from(*x) * 1e4).round() / 1e4 + 0.0).collect::<Vec<_>>();
    let pose_json = |p: &Pose| json!({ "at": rounded(&p.at), "rotation": rounded(&p.rotation) });
    let e = &prj.layout.enclosures[ei];
    let Some(it) = e.item(id) else { return };
    let (own, size) = pose(prj, e, it);
    v["pose"] = pose_json(&own);
    v["size"] = json!(rounded(&size));
    v["support"] = pose_on_support(prj, e, it).map(|(on, p)| {
        let mut s = pose_json(&p);
        s["id"] = on.into();
        s
    }).into();
    v["room"] = pose_in_room(prj, sites, ei).map(|(room, p)| {
        let mut r = pose_json(&p.then(&own));
        r["name"] = prj.layout.enclosures[room].name.as_str().into();
        r
    }).into();
}

fn list_devices(prj: &Project, _: &Args) -> Result<Value, String> {
    let idx = Index::build(prj);
    let refs = |locs: &[openecraft_core::index::Loc]| locs.iter().map(|l| l.reference(prj)).collect::<Vec<_>>();
    let mut tags=idx.sorted_tags();tags.extend(prj.devices.iter().filter(|(tag,d)|!idx.devices.contains_key(*tag) && parts::is_material_device(prj, tag, d)).map(|(tag,_)|tag));
    tags.extend(openecraft_core::panel::material_tags(prj));tags.sort();tags.dedup();
    tags.sort_by(|a,b|openecraft_core::model::natural_cmp(a,b));
    let empty=openecraft_core::index::DeviceEntry::default();
    let list = tags.into_iter().map(|tag| {
        let e = idx.devices.get(tag).unwrap_or(&empty);
        let data = prj.devices.get(tag);
        let parts: Vec<Value> = data
            .map(|d| {
                d.parts
                    .iter()
                    .map(|r| {
                        let mut v = json!({ "id": r.id, "number": r.number, "count": r.count, "total": r.total, "role": r.role.name() });
                        if let Some(main) = d.parts.iter().find(|m| r.role == parts::PartRole::Accessory && m.id == r.accessory_of) {
                            v["accessory_of"] = main.number.clone().into();
                        }
                        v
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "tag": tag,
            "description": data.map(|d| d.description.as_str()).unwrap_or_default(),
            "owner_device":prj.device_own(tag,"device.material_owner").map(|v|v.into_owned()).unwrap_or_default(),
            "bom_excluded":parts::excluded_from_bom(prj,tag),
            "parts": parts,
            "main": refs(&e.mains),
            "auxiliary": refs(&e.auxs),
            "other": refs(&e.others),
            "overview": refs(&e.overviews),
        })
    });
    Ok(Value::Array(list.collect()))
}

fn rename_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let (old, new) = (a.req("tag").trim(), a.req("new_tag").trim());
    if !prj.all_tags().iter().any(|t| t == old) && !prj.unplaced_tags().any(|t|t==old) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", old)));
    }
    let exists = openecraft_core::placement_ops::meets_device(prj, old, new);
    let shared = prj.cable(new).is_some() || prj.harnesses.iter().any(|h| h.tag == *new);
    if new != old && a.flag("merge") && (exists || shared) {
        if let Some(problem) = openecraft_core::placement_ops::merge_problem(prj, old, new) {
            return Err(problem);
        }
        let released = ops::rename_released(prj, old);
        if !released.is_empty() {
            return Err(released.refuse());
        }
        openecraft_core::placement_ops::merge_device(prj, old, new);
        openecraft_core::netlist::ends::align_routes(prj);
        return Ok(json!({ "old": old, "new": new, "merged": true }));
    }
    if exists && openecraft_core::placement_ops::merge_problem(prj, old, new).is_none() {
        return Err(tr_fmt!("Device {} already exists; with merge, {} joins it", new, old));
    }
    if let Some(problem) = ops::rename_problem_typed(prj, old, new) {
        return Err(problem);
    }
    ops::rename_device(prj, old, new);
    // By tag order a renamed end may come first now: its route turns round with it.
    openecraft_core::netlist::ends::align_routes(prj);
    Ok(json!({ "old": old, "new": new }))
    })
}

fn delete_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag = a.req("tag").trim();
    if tag.is_empty() || (!prj.all_tags().iter().any(|t| t == tag) && !prj.unplaced_tags().any(|t| t == tag) && !prj.devices.contains_key(tag)) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
    }
    let done = openecraft_core::cross_select::delete_device(prj, tag);
    Ok(json!({ "tag": tag, "symbols": done.symbols, "items": done.items, "kept": done.kept }))
    })
}

fn rename_symbol_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let id=a.int("id").unwrap_or_default() as u64;let new=a.req("new_tag").trim();
    let changed=ops::rename_symbol_device(prj,id,new)?;
    Ok(json!({"id":id,"new_tag":new,"changed":changed}))
    })
}

/// The part `number` of the project or the built-in catalog, for `assign_part`; the
/// front end may ask a parts server for one not found.
pub fn find_part(prj: &Project, number: &str) -> Option<parts::Part> {
    parts::lookup(prj, Some(&PartsDb::default()), number).cloned()
}

/// Why `assign_part` found no part `number`; `server`: the error of the parts server asked.
pub fn unknown_part(prj: Option<&Project>, number: &str, server: Option<String>) -> String {
    let similar: Vec<&str> = parts::similar(prj, number, 8).into_iter().map(|p| p.number.as_str()).collect();
    match (server, similar.is_empty()) {
        (_, false) => crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}; similar parts of the project and the built-in catalog: {}", number, similar.join(", "))),
        (Some(e), true) => crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part {} (parts server: {})", number, e)),
        (None, true) => crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}", number)),
    }
}

/// That `tag` is a device of the project: `assign_part` asks before it looks for the part.
pub fn check_tag(prj: &Project, tag: &str) -> Result<(), String> {
    match prj.all_tags().iter().any(|t| t == tag) {
        true => Ok(()),
        false => Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag))),
    }
}

/// `assign_part` of the device `tag` in `a` with `part`, found by the front end.
pub fn assign_part(prj: &mut Project, part: parts::Part, a: &Args) -> Result<Value, String> {
    let (tag, number) = (a.req("tag"), a.req("number"));
    check_tag(prj, tag)?;
    let count = u32::try_from(a.int("count").unwrap_or(1).max(1)).map_err(|_| crate::builtin::common::too_large("count", a.value("count")))?;
    let mut db = PartsDb::default();
    db.upsert(part);
    if a.flag("replace") {
        prj.devices.entry(tag.to_string()).or_default().parts.clear();
    }
    parts::add_to_device(prj, &db, tag, number, count);
    let assigned: Vec<Value> = prj.devices[tag].parts.iter().map(|r| json!({ "number": r.number, "count": r.count })).collect();
    let designated = parts::apply_designations(prj, Some(&db), tag);
    Ok(json!({ "tag": tag, "parts": assigned, "designations_applied": designated }))
}

#[cfg(test)]
mod tests;
