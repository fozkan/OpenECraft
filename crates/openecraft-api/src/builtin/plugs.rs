//! Plug commands: plugs with their pins, both sides of each pin and unused pins, counterpart
//! plugs, the definition of a plug with its pins and contacts, the pin-out on the mating face and flat cables on IDC connectors.

use crate::builtin::common::edit_unreleased;
use crate::params::{optional, optional_values, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::terminals::{numbered, numbering, target, MOVE_BEFORE, MOVE_STEPS, NUMBER_BY_PART, NUMBER_GAPS, NUMBER_LETTERS, NUMBER_N, NUMBER_OPEN, NUMBER_PE, NUMBER_PREFIX, NUMBER_SCHEME, NUMBER_SORT, NUMBER_START, NUMBER_STEP, NUMBER_SUFFIX};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::analysis::Analysis;
use openecraft_core::member_numbers;
use openecraft_core::member_order::{self, SortBy};
use openecraft_core::model::Project;
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::PinSide;
use openecraft_core::pinout::{self, Side};
use openecraft_core::plugs;
use openecraft_core::symbols::PinKind;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct Plugs;

impl Plugin for Plugs {
    fn info(&self) -> Info {
        info("plugs", tr_const!("Plugs"), tr_const!("Plugs and their pins"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_plugs",
        help: tr_const!("Lists the plugs with the number of pins used, the pin count of their parts and the parts"),
        params: &[],
        run: |c, a| list_plugs(c.project(), a),
    },
    CtxSpec {
        name: "get_plug",
        help: tr_const!("Shows the pins of a plug in plug order: what is connected on the socket side and on the pin side, potential, unused pins"),
        params: &[param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10"))],
        run: |c, a| get_plug(c.project(), a),
    },
    CtxSpec {
        name: "get_pinout",
        help: tr_const!("Shows the mating face of a plug: pin layout of its part, the position of each pin on the face (mm, seen on the pin side) with potential, wire colour and cable core of both sides"),
        params: &[param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10"))],
        run: |c, a| get_pinout(c.project(), a),
    },
    CtxSpec {
        name: "connect_flat_cable",
        help: tr_const!("Makes the wires at the pins of a plug cores of a flat (ribbon) cable: pin n takes core n, as on IDC connectors"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag, e.g. -W20")),
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            optional("side", Kind::Str, tr_const!("Side of the plug the cable leaves: socket or pin (default: socket)")),
        ],
        run: connect_flat_cable,
    },
    CtxSpec {
        name: "move_plug_pin",
        help: tr_const!("Moves a pin of a plug before another pin; nothing is renumbered"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            param("pin", Kind::Str, tr_const!("Pin designation")),
            optional("before", Kind::Str, tr_const!("Pin designation to put it before; without it: at the end")),
        ],
        run: |c, a| {
            c.edit(|prj| {
                require_plug(prj, a.req("plug"))?;
                // As written: an empty designation is one; without `before` the end.
                plugs::move_pin(prj, a.req("plug"), a.req("pin"), a.str("before"))?;
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "move_plug_pins",
        help: tr_const!("Moves several pins of a plug in one step: together before another one, or each some places on; nothing is renumbered"),
        params: &[param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")), param("ids", Kind::Ids, tr_const!("Ids of the symbols of the pins to move (see get_plug)")), MOVE_BEFORE, MOVE_STEPS],
        run: |c, a| {
            let target = target(a)?;
            edit_unreleased(c, |prj| {
                require_plug(prj, a.req("plug"))?;
                member_order::move_pins(prj, a.req("plug"), &a.ids("ids"), target)?;
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "sort_plug_pins",
        help: tr_const!("Sorts the pins of a plug once by a criterion; without one by their designations, and the order made by hand is forgotten"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            optional_values("by", tr_const!("designation (default), page (page by page, left to right), cable (by the cables and their cores) or numeric (by the first number)"), &["designation", "page", "cable", "numeric"]),
        ],
        run: |c, a| {
            let by = SortBy::PLUG.into_iter().find(|b| Some(b.key()) == a.str("by")).unwrap_or_default();
            edit_unreleased(c, |prj| {
                require_plug(prj, a.req("plug"))?;
                let conns = if by == SortBy::Cable { Analysis::build(prj).connections } else { Default::default() };
                member_order::sort_plug(prj, &conns, a.req("plug"), by);
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "number_plug_pins",
        help: tr_const!("Numbers the pins of a plug by rule, as number_terminals does for a strip; the pins of a coupled counterpart that mate with them take the same designations"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            optional("ids", Kind::Ids, tr_const!("Ids of the symbols of the pins to number (see get_plug); without them all")),
            NUMBER_SCHEME,
            NUMBER_START,
            NUMBER_STEP,
            NUMBER_PREFIX,
            NUMBER_SUFFIX,
            optional_values("sequence", tr_const!("Sequence of the numbers: order (that of the plug; default), page (page by page, left to right) or cable (by the cables and their cores)"), &["order", "page", "cable"]),
            NUMBER_LETTERS,
            NUMBER_N,
            NUMBER_PE,
            NUMBER_OPEN,
            NUMBER_GAPS,
            NUMBER_SORT,
            NUMBER_BY_PART,
        ],
        run: |c, a| {
            let rule = numbering(c.project(), a)?;
            edit_unreleased(c, |prj| {
                require_plug(prj, a.req("plug"))?;
                let an = Analysis::build(prj);
                let changes = member_numbers::number_pins(prj, &an.netlist, &an.connections, a.req("plug"), &a.ids("ids"), &rule)?;
                let mut out = get_plug(prj, a)?;
                out["numbered"] = numbered(&changes);
                Ok(out)
            })
        },
    },
    CtxSpec {
        name: "couple_plugs",
        help: tr_const!("Couples a plug with its counterpart plug of another tag: the pins of the same designation mate (male and female housing of one connector); a plug coupled before is uncoupled from its former counterpart"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            param("counterpart", Kind::Str, tr_const!("Tag of the counterpart plug, e.g. -X11")),
        ],
        run: |c, a| {
            c.edit(|prj| {
                require_plug(prj, a.req("plug"))?;
                require_plug(prj, a.req("counterpart"))?;
                plugs::couple(prj, a.req("plug"), a.req("counterpart"))?;
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "uncouple_plugs",
        help: tr_const!("Uncouples a plug from its counterpart plug, on both plugs"),
        params: &[param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10"))],
        run: |c, a| {
            c.edit(|prj| {
                require_plug(prj, a.req("plug"))?;
                // A counterpart that was deleted has no tag any more; the coupling is cleared all the same.
                if prj.plugs.get(a.req("plug")).and_then(|d| d.mate).is_none() {
                    return Err(tr_fmt!("Plug {} has no counterpart", a.req("plug")));
                }
                plugs::uncouple(prj, a.req("plug"));
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "define_plug",
        help: tr_const!("Defines a plug, also without a placed pin, or changes its definition (only the given settings). A definition without pins gets those of the function definitions of its housings"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            optional("kind", Kind::Str, tr_const!("What it is: plug, coupling or receptacle (default: plug)")),
            optional("side", Kind::Str, tr_const!("The side of its pins: male, female or both (default: that of its pins, else both)")),
            optional("function_text", Kind::Str, tr_const!("Function text of the plug")),
            optional("part", Kind::Str, tr_const!("Part number of a housing, added to the parts of the plug")),
        ],
        run: |c, a| c.edit(|prj| define_plug(prj, a)),
    },
    CtxSpec {
        name: "add_plug_pins",
        help: tr_const!("Adds pins to the definition of a plug; without designations those of the function definitions of its housings it lacks"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            optional("pins", Kind::Str, tr_const!("Pin designations, separated by commas")),
            optional("side", Kind::Str, tr_const!("The side of the pins: male, female or both (default: that of the definition)")),
        ],
        run: |c, a| {
            c.edit(|prj| {
                require_plug(prj, a.req("plug"))?;
                match labels(a) {
                    pins if pins.is_empty() => {
                        plugs::add_part_pins(prj, a.req("plug"))?;
                    }
                    pins => plugs::add_pins(prj, a.req("plug"), &pins, side(a)?)?,
                }
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "remove_plug_pins",
        help: tr_const!("Removes pins from the definition of a plug with the contacts on them; their symbols stay"),
        params: &[param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")), PINS],
        run: |c, a| {
            c.edit(|prj| {
                require_plug(prj, a.req("plug"))?;
                plugs::remove_pins(prj, a.req("plug"), &labels(a))?;
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "rename_plug_pin",
        help: tr_const!("Gives a pin of the definition of a plug another designation, on its symbols and its contacts too"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            param("pin", Kind::Str, tr_const!("Pin designation")),
            param("new", Kind::Str, tr_const!("New pin designation")),
        ],
        run: |c, a| {
            c.edit(|prj| {
                require_plug(prj, a.req("plug"))?;
                plugs::rename_pin(prj, a.req("plug"), a.req("pin"), a.req("new"))?;
                get_plug(prj, a)
            })
        },
    },
    CtxSpec {
        name: "set_plug_contacts",
        help: tr_const!("Puts contacts on pins of the definition of a plug, in the place of those there: parts of the plug counted once per pin"),
        params: &[
            param("plug", Kind::Str, tr_const!("Plug tag, e.g. -X10")),
            PINS,
            optional("parts", Kind::Str, tr_const!("Part numbers of the contacts on each pin, separated by commas; none takes the contacts off")),
            optional("side", Kind::Str, tr_const!("The side of pins that have both: male or female; the contacts of the other side stay (default: both)")),
        ],
        run: |c, a| {
            let contact_side = side(a)?.and_then(|k| PinSide::ALL.into_iter().find(|s| s.name() == kind(k)));
            c.edit(|prj| {
                require_plug(prj, a.req("plug"))?;
                plugs::set_contacts(prj, &super::devices::accessory_db(), a.req("plug"), &labels(a), &list(a.str("parts")), contact_side)?;
                get_plug(prj, a)
            })
        },
    },
];

const PINS: Param = param("pins", Kind::Str, tr_const!("Pin designations, separated by commas"));

/// The entries of a list separated by commas.
fn list(text: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for x in text.unwrap_or_default().split(',').map(str::trim).filter(|x| !x.is_empty()) {
        if !v.iter().any(|y| y == x) {
            v.push(x.to_string());
        }
    }
    v
}

fn labels(a: &Args) -> Vec<String> {
    list(a.str("pins"))
}

/// The side named by `side`; `pair`, as the symbols of `get_plug` name it, is both.
fn side(a: &Args) -> Result<Option<PinKind>, String> {
    Ok(match a.str("side") {
        None => None,
        Some("male") => Some(PinKind::Male),
        Some("female") => Some(PinKind::Female),
        Some("both" | "pair") => Some(PinKind::Pair),
        Some(other) => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown side {} (male, female or both)", other))),
    })
}

fn define_plug(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let kind = match a.str("kind") {
        None => None,
        Some(k) => Some(plugs::PlugKind::ALL.into_iter().find(|x| x.code() == k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown kind {} (plug, coupling or receptacle)", k)))?),
    };
    let side = side(a)?;
    let plug = a.req("plug").trim();
    let db = super::devices::accessory_db();
    let part = a.str("part").map(str::trim).filter(|n| !n.is_empty());
    if let Some(n) = part.filter(|n| openecraft_core::parts::find_part(prj, Some(&db), n).is_none()) {
        return Err(super::devices::unknown_part(Some(prj), n, None));
    }
    let new = plugs::definition(prj, plug).is_none();
    plugs::define(prj, plug, plugs::Definition { kind, side, text: a.str("function_text").map(String::from) })?;
    if let Some(n) = part.filter(|n| !prj.devices.get(plug).is_some_and(|d| d.parts.iter().any(|r| r.of_device() && r.number == **n))) {
        openecraft_core::parts::add_to_device(prj, &db, plug, n, 1);
        prj.settle_part_refs();
    }
    if (new || part.is_some()) && plugs::definition(prj, plug).is_some_and(|d| d.pins.is_empty()) {
        plugs::add_part_pins(prj, plug)?;
        // The side asked for holds, whatever the housing says.
        plugs::define(prj, plug, plugs::Definition { side, ..Default::default() })?;
    }
    plug_json(prj, plug)
}

fn list_plugs(prj: &Project, _: &Args) -> Result<Value, String> {
    Ok(plugs::plug_tags(prj)
        .into_iter()
        .map(|tag| {
            let parts: Vec<String> = prj.devices.get(&tag).map(|d| d.parts.iter().map(|r| r.number.clone()).collect()).unwrap_or_default();
            let mut v = json!({
                "plug": tag,
                "pins_used": plugs::designations(prj, &tag).len(),
                "pin_count": plugs::capacity(prj, &tag),
                "parts": parts,
            });
            if let Some(d) = plugs::definition(prj, &tag) {
                v["definition"] = definition_json(d);
                v["pins_defined"] = json!(d.pins.len());
            }
            v
        })
        .collect())
}

fn kind(k: PinKind) -> &'static str {
    match k {
        PinKind::Pair => "pair",
        PinKind::Male => "male",
        PinKind::Female => "female",
    }
}

fn definition_json(d: &plugs::PlugDef) -> Value {
    json!({ "kind": d.kind.code(), "side": if d.side == PinKind::Pair { "both" } else { kind(d.side) }, "function_text": d.text })
}

fn get_plug(prj: &Project, a: &Args) -> Result<Value, String> {
    plug_json(prj, a.req("plug"))
}

fn plug_json(prj: &Project, plug: &str) -> Result<Value, String> {
    require_plug(prj, plug)?;
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let definition = plugs::definition(prj, plug);
    let rows: Vec<Value> = plugs::rows(prj, plug, &openecraft_core::netlist::as_drawn(prj, &nl), &open)
        .into_iter()
        .map(|r| {
            let mut v = json!({
                "pin": r.label,
                "spare": r.pins.is_empty(),
                "symbols": r.pins.iter().map(|p| json!({ "id": p.id, "page": prj.pages[p.page].name, "kind": kind(p.kind) })).collect::<Vec<_>>(),
                "socket_side": r.socket,
                "pin_side": r.pin,
                "potential": r.potential,
                "function_text": r.function_text,
            });
            if let Some(k) = definition.and_then(|d| d.pins.get(&r.label)) {
                v["defined"] = json!(kind(*k));
                v["not_placed"] = json!(r.open.map(kind));
                v["contacts"] = json!(plugs::contacts(prj, plug, &r.label));
            }
            v
        })
        .collect();
    let mut v = json!({ "plug": plug, "counterpart": counterpart(prj, plug), "pin_count": plugs::capacity(prj, plug), "pins": rows });
    if let Some(d) = definition {
        v["definition"] = definition_json(d);
    }
    Ok(v)
}

/// The counterpart of a plug by the hidden id of its device, with its tag; `null` without one.
fn counterpart(prj: &Project, plug: &str) -> Value {
    match prj.plugs.get(plug).and_then(|d| d.mate) {
        Some(id) => json!({ "id": id, "plug": prj.names.tag_of(id) }),
        None => Value::Null,
    }
}

fn require_plug(prj: &Project, plug: &str) -> Result<(), String> {
    if plugs::plug_tags(prj).iter().any(|t| t == plug) { Ok(()) } else { Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No plug {}", plug))) }
}

fn get_pinout(prj: &Project, a: &Args) -> Result<Value, String> {
    let plug = a.req("plug");
    require_plug(prj, plug)?;
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let po = pinout::pinout(prj, plug, &openecraft_core::netlist::as_drawn(prj, &nl), &open, &openecraft_core::netlist::cored(prj, &nl, &open));
    let end = |e: &pinout::End| json!({ "targets": e.targets, "color": e.color, "core": e.core });
    let pins: Vec<Value> = po
        .pins
        .iter()
        .map(|p| {
            let at = p.slot.and_then(|s| po.face.slots.get(s)).map(|[x, y]| json!([(x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0]));
            json!({ "pin": p.label, "spare": !p.used(), "at": at, "potential": p.potential, "function_text": p.function_text, "pin_side": end(&p.pin), "socket_side": end(&p.socket) })
        })
        .collect();
    let parts: Vec<Value> = po.parts.iter().map(|(n, d, g)| json!({ "part": n, "description": d, "gender": g })).collect();
    Ok(json!({ "plug": plug, "parts": parts, "layout": po.layout.as_ref().map(|l| l.text()), "coding": po.coding, "pins": pins }))
}

fn connect_flat_cable(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let plug = a.req("plug");
        require_plug(prj, plug)?;
        let side = match a.str("side").unwrap_or("socket") {
            "socket" => Side::Socket,
            "pin" => Side::Pin,
            other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown side {} (socket or pin)", other))),
        };
        let wires = pinout::connect_flat_cable(prj, a.req("cable"), plug, side)?;
        Ok(json!({ "cable": a.req("cable"), "plug": plug, "wires": wires }))
    })
}

#[cfg(test)]
mod tests;
