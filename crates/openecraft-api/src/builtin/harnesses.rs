//! Harness commands: the harnesses with their figures, making, changing and deleting one
//! and putting connections into it, the harness interface data, the
//! 3D topology (stored or derived) and its editing (nodes, segments, protections,
//! fixings), the end treatment of the connectors and the further parts.

use crate::builtin::common::{enclosure_index, int_in, num_in, NO_MAX};
use crate::params::{optional, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::harness::space;
use openecraft_core::harness::topology::{self, Problem};
use openecraft_core::harness::{self, End, ExtraPart, Fixing, FixingKind, Harness, PartKind, Protection, ProtectionKind, Wired};
use openecraft_core::model::harness::{Node, Place, Segment};
use openecraft_core::model::Project;
use openecraft_core::netlist::ConnectionKey;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct Harnesses;

impl Plugin for Harnesses {
    fn info(&self) -> Info {
        info("harnesses", tr_const!("Harnesses"), tr_const!("Harness data for machines and tools, 3D topology, protections, fixings and end treatment"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

const HARNESS: Param = param("harness", Kind::Str, tr_const!("Harness tag, e.g. -WH1"));
const DESCRIPTION: Param = optional("description", Kind::Str, tr_const!("Description"));
const PART: Param = optional("part", Kind::Str, tr_const!("Part number"));
const LENGTH: Param = optional("length", Kind::Num, tr_const!("Length of wires that are not routed in the panel layout, m"));
const REMOVE: Param = optional("remove", Kind::Bool, tr_const!("Remove it"));

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project through it.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec { name: "list_harnesses", help: tr_const!("Lists the harnesses with wires, connectors, wire length, bundle diameter and where their 3D topology comes from"), params: &[], run: |c, a| list_harnesses(c.project(), a) },
    CtxSpec {
        name: "create_harness",
        help: tr_const!("Makes a harness without wires (assign_harness puts connections into it)"),
        params: &[
            optional("tag", Kind::Str, tr_const!("Harness tag, e.g. -WH1 (default: the next free one)")),
            optional("structure", Kind::Str, tr_const!("Structure the next free tag is given in, e.g. =A1+C1 (only without tag)")),
            DESCRIPTION,
            PART,
            LENGTH,
        ],
        run: create,
    },
    CtxSpec {
        name: "edit_harness",
        help: tr_const!("Changes the tag, description, part number or field length of a harness"),
        params: &[HARNESS, optional("tag", Kind::Str, tr_const!("New tag")), DESCRIPTION, PART, LENGTH],
        run: edit,
    },
    CtxSpec { name: "delete_harness", help: tr_const!("Deletes a harness; its connections and lines stay and belong to no harness"), params: &[HARNESS], run: delete },
    CtxSpec {
        name: "assign_harness",
        help: tr_const!("Puts connections into a harness, or takes them out of theirs. A connection a line carries takes its whole line along"),
        params: &[
            param("harness", Kind::Str, tr_const!("Harness tag, e.g. -WH1 (empty: takes them out)")),
            param("connections", Kind::Str, tr_const!("Connections separated by semicolons, each by its two ends (-S1:13|-K1:A1) or by the key of list_connections")),
        ],
        run: assign,
    },
    CtxSpec {
        name: "harness_data",
        help: tr_const!("Harness interface for machines and tools: connectors with end treatment, wires with lengths and cut lengths, 3D topology, protections, fixings and parts (JSON format openecraft.harness)"),
        params: &[optional("harness", Kind::Str, tr_const!("Harness tag, e.g. -WH1 (default: all harnesses)"))],
        run: |c, a| harness_data(c.project(), a),
    },
    CtxSpec { name: "harness_topology", help: tr_const!("3D topology of a harness: nodes, segments with centre curve, length and bundle diameter, the way of each wire and the problems"), params: &[HARNESS], run: |c, a| harness_topology(c.project(), a) },
    CtxSpec { name: "store_harness_topology", help: tr_const!("Stores the derived 3D topology of a harness for editing (replaces a stored one)"), params: &[HARNESS], run: store_topology },
    CtxSpec { name: "clear_harness_topology", help: tr_const!("Drops the stored 3D topology of a harness; it is derived from the panel layout again"), params: &[HARNESS], run: clear_topology },
    CtxSpec {
        name: "place_harness",
        help: tr_const!("Lays a harness out in an enclosure (cabinet or room): its topology, stored if it is derived, moves with the enclosure, its positions are coordinates of the enclosure, and its connector nodes stand where their devices stand"),
        params: &[HARNESS, param("enclosure", Kind::Str, tr_const!("Enclosure (location, e.g. +CAB1)"))],
        run: place,
    },
    CtxSpec { name: "release_harness", help: tr_const!("Takes a harness out of its enclosure: its stored topology stays where it is, in coordinates of the panel layout again"), params: &[HARNESS], run: release },
    CtxSpec {
        name: "set_harness_node",
        help: tr_const!("Adds or changes a node of the stored topology (the derived one is stored first), or removes it"),
        params: &[
            HARNESS,
            param("id", Kind::Str, tr_const!("Node id, e.g. N1")),
            optional("x", Kind::Num, tr_const!("Position x, mm")),
            optional("y", Kind::Num, tr_const!("Position y, mm")),
            optional("z", Kind::Num, tr_const!("Position z, mm")),
            optional("connectors", Kind::Str, tr_const!("Device tags of the connectors at the node, separated by commas")),
            optional("bend_radius", Kind::Num, tr_const!("Bend radius of the bundle at the node, mm")),
            REMOVE,
        ],
        run: set_node,
    },
    CtxSpec {
        name: "set_harness_segment",
        help: tr_const!("Adds or changes a segment of the stored topology (the derived one is stored first), or removes it"),
        params: &[
            HARNESS,
            param("id", Kind::Str, tr_const!("Segment id, e.g. S1")),
            optional("start", Kind::Str, tr_const!("Node id at the start")),
            optional("end", Kind::Str, tr_const!("Node id at the end")),
            optional("points", Kind::Str, tr_const!("Points of the centre curve between the nodes: x,y,z separated by semicolons, mm")),
            optional("length", Kind::Num, tr_const!("Formboard length, mm (0: length of the centre curve)")),
            optional("closed", Kind::Bool, tr_const!("Closed: nothing is routed along it")),
            REMOVE,
        ],
        run: set_segment,
    },
    CtxSpec {
        name: "set_harness_protection",
        help: tr_const!("Adds or changes a wire protection on a segment (or on all segments), or removes it"),
        params: &[
            HARNESS,
            param("id", Kind::Str, tr_const!("Id of the protection, e.g. P1")),
            optional("kind", Kind::Str, tr_const!("tape, tube, corrugated_tube, sleeve or heat_shrink")),
            optional("part", Kind::Str, tr_const!("Part number")),
            optional("segment", Kind::Str, tr_const!("Segment id (empty: all segments)")),
            optional("start", Kind::Num, tr_const!("Start along the segment, 0 … 1")),
            optional("end", Kind::Num, tr_const!("End along the segment, 0 … 1")),
            REMOVE,
        ],
        run: set_protection,
    },
    CtxSpec {
        name: "set_harness_fixing",
        help: tr_const!("Adds or changes a fixing on a segment, or removes it"),
        params: &[
            HARNESS,
            param("id", Kind::Str, tr_const!("Id of the fixing, e.g. F1")),
            optional("kind", Kind::Str, tr_const!("clip, cable_tie, grommet or bracket")),
            optional("part", Kind::Str, tr_const!("Part number")),
            optional("segment", Kind::Str, tr_const!("Segment id")),
            optional("location", Kind::Num, tr_const!("Location along the segment, 0 … 1")),
            REMOVE,
        ],
        run: set_fixing,
    },
    CtxSpec {
        name: "set_harness_end",
        help: tr_const!("Sets the end treatment of a connector or of one of its pins: terminal, seal, cavity plug, stripping length, KBL usage"),
        params: &[
            HARNESS,
            param("device", Kind::Str, tr_const!("Device tag of the connector")),
            optional("pin", Kind::Str, tr_const!("Connection point (empty: all pins of the device)")),
            optional("terminal", Kind::Str, tr_const!("Part number of the terminal (crimp contact, ferrule, ring terminal)")),
            optional("seal", Kind::Str, tr_const!("Part number of the single wire seal")),
            optional("cavity_plug", Kind::Str, tr_const!("Part number of the plugs of unused cavities")),
            optional("strip", Kind::Num, tr_const!("Stripping length, mm (0: from the cross-section)")),
            optional("usage", Kind::Str, tr_const!("KBL usage: no end, ring terminal, splice or dangler (empty: none)")),
            REMOVE,
        ],
        run: set_end,
    },
    CtxSpec {
        name: "set_harness_part",
        help: tr_const!("Adds or changes a further part of a harness (accessory, co-pack part, assembly, component), or removes it"),
        params: &[
            HARNESS,
            param("part", Kind::Str, tr_const!("Part number")),
            optional("kind", Kind::Str, tr_const!("accessory, co_pack, assembly or component")),
            optional("count", Kind::Int, tr_const!("Quantity")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("node", Kind::Str, tr_const!("Node id the part sits at")),
            REMOVE,
        ],
        run: set_part,
    },
    CtxSpec {
        name: "set_harness_line",
        help: tr_const!("Makes a line (cable, conduit, hose …) a member of a harness: the connections its cores carry are wires of the harness; it leaves any other harness. Or takes it out"),
        params: &[HARNESS, param("line", Kind::Str, tr_const!("Cable tag, e.g. -W1")), REMOVE],
        run: set_line,
    },
];

fn harness_mut<'a>(prj: &'a mut Project, tag: &str) -> Result<&'a mut Harness, String> {
    prj.harnesses.iter_mut().find(|h| h.tag == tag.trim()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No harness {}", tag.trim())))
}

fn round(v: f32) -> f64 {
    (f64::from(v) * 10.0).round() / 10.0
}

fn list_harnesses(prj: &Project, _: &Args) -> Result<Value, String> {
    let an = openecraft_analysis::checked_analysis(prj);
    let list: Vec<Value> = prj
        .harnesses
        .iter()
        .map(|h| {
            let (ws, t) = (an.harness_wires(prj, h), an.harness_topology(prj, h));
            json!({
                "tag": h.tag, "description": h.description, "part": h.part, "wires": ws.len(), "connectors": harness::connectors(&ws).len(),
                "lines": prj.cables.iter().filter(|c| h.lines.contains(&c.id)).map(|c| c.tag.as_str()).collect::<Vec<_>>(),
                "wire_length_m": round(ws.iter().map(|w| w.length).sum::<f32>() / 100.0) / 10.0,
                "bundle_diameter_mm": round(if ws.is_empty() { 0.0 } else { harness::bundle_diameter(&ws) }),
                "topology": t.source.key(), "nodes": t.nodes.len(), "segments": t.segments.len(),
                "protections": h.protections.len(), "fixings": h.fixings.len(),
            })
        })
        .collect();
    Ok(json!({ "harnesses": list }))
}

/// The new tag of a harness; `own` is the id of the harness that has it already.
fn new_tag(prj: &Project, tag: &str, own: Option<u64>) -> Result<String, String> {
    let tag = tag.trim();
    if tag.is_empty() {
        return Err(tr("A harness needs a tag").into());
    }
    if prj.harnesses.iter().any(|h| h.tag.trim() == tag && Some(h.id) != own) {
        return Err(tr_fmt!("Harness {} already exists", tag));
    }
    Ok(tag.into())
}

/// Writes the description, part number and field length given.
fn put_data(h: &mut Harness, a: &Args) -> Result<Value, String> {
    if let Some(v) = a.str("description") {
        h.description = v.trim().into();
    }
    if let Some(v) = a.str("part") {
        h.part = v.trim().into();
    }
    if let Some(v) = num_in(a, "length", 0.0, 1000.0)? {
        h.length = v;
    }
    Ok(json!({ "harness": h.tag, "description": h.description, "part": h.part, "field_length_m": h.length }))
}

fn create(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = match a.str("tag") {
            Some(tag) => new_tag(prj, tag, None)?,
            None => prj.allocate_tag(a.str("structure").unwrap_or_default().trim(), "WH"),
        };
        let mut h = Harness { id: prj.new_id(), tag, ..Default::default() };
        let made = put_data(&mut h, a)?;
        prj.harnesses.push(h);
        Ok(made)
    })
}

fn edit(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = harness_mut(prj, a.req("harness"))?.id;
        let tag = a.str("tag").map(|t| new_tag(prj, t, Some(id))).transpose()?;
        let h = harness_mut(prj, a.req("harness"))?;
        if let Some(tag) = tag {
            h.tag = tag;
        }
        put_data(h, a)
    })
}

fn delete(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = harness_mut(prj, a.req("harness"))?.tag.clone();
        let at = prj.harnesses.iter().position(|h| h.tag == tag);
        at.map(|i| prj.harnesses.remove(i));
        Ok(json!({ "deleted": tag }))
    })
}

/// The connections named in `list`, each once. Those to put into a harness are connections of the schematic; one to take
/// out may also be a wire of a harness the schematic no longer has.
fn connections(prj: &Project, list: &str, out: bool) -> Result<Vec<ConnectionKey>, String> {
    let names: Vec<&str> = list.split(';').map(str::trim).filter(|c| !c.is_empty()).collect();
    let pair = |name: &str| name.split_once('|').map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).unwrap_or_default();
    let drawn: std::collections::HashSet<ConnectionKey> = openecraft_analysis::checked_analysis(prj).connections.iter().map(|c| c.key).collect();
    let by_ends = openecraft_core::netlist::keys_of(prj, &names.iter().map(|n| pair(n)).collect::<Vec<_>>());
    let wires: Vec<ConnectionKey> = if out { prj.harnesses.iter().flat_map(|h| h.wires.iter().copied()).collect() } else { Vec::new() };
    let mut keys = Vec::new();
    for (name, by_ends) in names.iter().zip(by_ends) {
        let (a, b) = pair(name);
        let ends = harness::key(&a, &b);
        let wire = || wires.iter().copied().find(|k| {
            let [x, y] = harness::ends_of(prj, *k);
            harness::key(&x, &y) == ends
        });
        let key = name.parse().ok().or(by_ends.filter(|_| name.contains('|'))).filter(|k| drawn.contains(k) || wires.contains(k)).or_else(wire);
        let key = key.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection {}", name)))?;
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    if keys.is_empty() {
        return Err(tr("No connection given").into());
    }
    Ok(keys)
}

fn assign(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("harness").trim().to_string();
        if !tag.is_empty() {
            harness_mut(prj, &tag)?;
        }
        let keys = connections(prj, a.req("connections"), tag.is_empty())?;
        let lines: Vec<String> = prj.cables.iter().filter(|c| keys.iter().any(|k| c.core_of(*k).is_some())).map(|c| c.tag.clone()).collect();
        keys.iter().for_each(|k| harness::assign(prj, *k, &tag));
        Ok(json!({ "harness": tag, "connections": keys.len(), "lines": lines }))
    })
}

fn harness_data(prj: &Project, a: &Args) -> Result<Value, String> {
    let an = openecraft_analysis::checked_analysis(prj);
    openecraft_harness_formats::harness_export::document(prj, &an, a.str("harness"))
}

fn problem_json(p: &Problem) -> Value {
    match p {
        Problem::DuplicateId(id) => json!({ "problem": "duplicate_id", "id": id }),
        Problem::UnknownNode(s, n) => json!({ "problem": "unknown_node", "segment": s, "node": n }),
        Problem::UnknownSegment(id, s) => json!({ "problem": "unknown_segment", "id": id, "segment": s }),
        Problem::OutOfRange(id) => json!({ "problem": "out_of_range", "id": id }),
        Problem::ConnectorWithoutNode(d) => json!({ "problem": "connector_without_node", "connector": d }),
        Problem::NotRouted(n, a, b) => json!({ "problem": "not_routed", "wire": n, "from": a, "to": b }),
        Problem::SpaceGone => json!({ "problem": "space_gone" }),
        Problem::ItemGone(n) => json!({ "problem": "item_gone", "node": n }),
        Problem::OutOfReach(d) => json!({ "problem": "out_of_reach", "connector": d }),
        Problem::CableApart(c) => json!({ "problem": "cable_apart", "cable": c }),
        Problem::ByHand(a, b) => json!({ "problem": "laid_by_hand", "from": a, "to": b }),
        Problem::BendRadius(n, r, min) => json!({ "problem": "bend_radius", "node": n, "radius_mm": round(*r), "smallest_mm": round(*min) }),
    }
}

fn harness_topology(prj: &Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("harness").trim().to_string();
    let an = openecraft_analysis::checked_analysis(prj);
    let h = prj.harnesses.iter().find(|h| h.tag == tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No harness {}", tag)))?;
    let (ws, t) = (an.harness_wires(prj, h), an.harness_topology(prj, h));
    // Of a harness in an enclosure in its coordinates, as they are stored and set.
    let origin = space::origin(&prj.layout, h);
    let enclosure = space::space_of(&prj.layout, h).map(|k| prj.layout.enclosures[k].name.as_str());
    let point = |q: [f32; 3]| json!([round(q[0] - origin[0]), round(q[1] - origin[1]), round(q[2] - origin[2])]);
    let nodes: Vec<Value> = t.nodes.iter().map(|n| json!({ "id": n.name, "position": point(n.pos), "connectors": n.connectors, "bend_radius_mm": round(n.bend_radius) })).collect();
    let segments: Vec<Value> = t
        .segments
        .iter()
        .map(|s| {
            json!({
                "id": s.name, "closed": s.closed, "start": t.nodes[s.start].name, "end": t.nodes[s.end].name, "length_mm": round(s.length), "physical_length_mm": round(s.physical),
                "diameter_mm": round(s.diameter), "points": s.points.iter().map(|q| point(*q)).collect::<Vec<_>>(), "wires": s.wires.iter().map(|&w| ws[w].number.clone()).collect::<Vec<_>>(),
            })
        })
        .collect();
    let routes: Vec<Value> = ws
        .iter()
        .zip(&t.routes)
        .enumerate()
        .map(|(i, (w, r))| {
            json!({
                "wire": w.number, "from": harness::joined(&w.from), "to": harness::joined(&w.to),
                "segments": r.as_ref().map(|r| r.iter().map(|&s| t.segments[s].name.clone()).collect::<Vec<_>>()),
                "length_mm": t.wire_length(i).map(round),
            })
        })
        .collect();
    let problems: Vec<Value> = topology::problems_in(prj, h, &ws, &t).iter().map(problem_json).collect();
    Ok(json!({ "harness": tag, "enclosure": enclosure, "source": t.source.key(), "length_mm": round(t.length()), "nodes": nodes, "segments": segments, "routes": routes, "problems": problems }))
}

fn store_topology(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("harness").trim().to_string();
        // The wires of one laid out run in its bundle: it is derived from the ways the panel gives them without it.
        let mut free = prj.clone();
        free.harnesses.iter_mut().filter(|h| h.tag == tag).for_each(|h| h.space = 0);
        let an = openecraft_analysis::checked_analysis(&free);
        let (nodes, segments) = topology::store(prj, &an, &tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No harness {}", tag)))?;
        Ok(json!({ "harness": tag, "nodes": nodes, "segments": segments }))
    })
}

fn place(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = harness_mut(prj, a.req("harness"))?.tag.clone();
        let enclosure = enclosure_index(prj, a.req("enclosure").trim())?;
        let an = openecraft_analysis::checked_analysis(prj);
        space::place(prj, &an, &tag, enclosure);
        harness_topology(prj, a)
    })
}

fn release(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = harness_mut(prj, a.req("harness"))?.tag.clone();
        let an = openecraft_analysis::checked_analysis(prj);
        Ok(json!({ "harness": tag, "released": space::release(prj, &an, &tag) }))
    })
}

fn set_line(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("harness").trim().to_string();
        harness_mut(prj, &tag)?;
        let line = a.req("line").trim().to_string();
        let id = prj.cables.iter().find(|c| c.tag == line).map(|c| c.id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}", line)))?;
        if a.flag("remove") {
            harness_mut(prj, &tag)?.lines.retain(|l| *l != id);
        } else {
            harness::assign_line(prj, id, &tag);
        }
        Ok(json!({ "harness": tag, "line": line, "member": !a.flag("remove") }))
    })
}

fn clear_topology(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("harness").trim().to_string();
        harness_mut(prj, &tag)?;
        Ok(json!({ "harness": tag, "cleared": topology::clear(prj, &tag) }))
    })
}

/// The harness with a stored topology (the derived one stored first).
fn stored<'a>(prj: &'a mut Project, tag: &str) -> Result<&'a mut Harness, String> {
    if harness_mut(prj, tag)?.nodes.is_empty() {
        let an = openecraft_analysis::checked_analysis(prj);
        topology::store(prj, &an, tag.trim());
    }
    harness_mut(prj, tag)
}

/// The name of a node, segment, protection or fixing, which the commands and the harness interface call its id.
fn name_of(a: &Args) -> Result<String, String> {
    let id = a.req("id").trim().to_string();
    if id.is_empty() {
        return Err(tr_fmt!("Parameter {} has the wrong type", "id"));
    }
    Ok(id)
}

/// The segment given for a protection or fixing. One on a single segment needs a stored topology, whose segments keep their
/// IDs: the derived one is stored first.
fn segment_of(prj: &mut Project, a: &Args) -> Result<Option<Place>, String> {
    let Some(name) = a.str("segment").map(str::trim) else { return Ok(None) };
    if name.is_empty() {
        return Ok(Some(Place::Unset));
    }
    let h = stored(prj, a.req("harness"))?;
    Ok(Some(h.segments.iter().find(|s| s.name == name).map_or_else(|| name.into(), |s| Place::of(s.id, &s.name))))
}

fn segment_name(h: &Harness, segment: &Place) -> String {
    segment.shown(h.segments.iter().map(|s| (s.id, s.name.as_str())))
}

fn fraction(a: &Args, name: &str) -> Result<Option<f32>, String> {
    match a.num(name) {
        Some(v) if !(0.0..=1.0).contains(&v) => Err(crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("{} must be between 0 and 1", name))),
        v => Ok(v),
    }
}

fn set_node(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = name_of(a)?;
        let h = stored(prj, a.req("harness"))?;
        if a.flag("remove") {
            let before = h.nodes.len();
            let gone: Vec<Place> = h.nodes.iter().filter(|n| n.name == name).map(|n| Place::Id(n.id)).collect();
            h.nodes.retain(|n| n.name != name);
            if h.nodes.len() == before {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No node {}", name)));
            }
            h.segments.retain(|s| !gone.contains(&s.start) && !gone.contains(&s.end));
            return harness_topology(prj, a);
        }
        let i = match h.nodes.iter().position(|n| n.name == name) {
            Some(i) => i,
            None => {
                let id = prj.new_id();
                let h = harness_mut(prj, a.req("harness"))?;
                h.nodes.push(Node { id, name, ..Default::default() });
                h.nodes.len() - 1
            }
        };
        let by_hand = ["x", "y", "z"].iter().any(|axis| a.num(axis).is_some());
        let h = harness_mut(prj, a.req("harness"))?;
        let (tag, id) = (h.tag.clone(), h.nodes[i].id);
        if by_hand && h.nodes[i].item != 0 {
            let an = openecraft_analysis::checked_analysis(prj);
            space::mount(prj, &an, &tag, &[id], false);
        }
        let h = harness_mut(prj, &tag)?;
        let n = &mut h.nodes[i];
        for (k, axis) in ["x", "y", "z"].iter().enumerate() {
            if let Some(v) = a.num(axis) {
                n.pos[k] = v;
            }
        }
        if let Some(v) = num_in(a, "bend_radius", 0.0, NO_MAX)? {
            n.bend_radius = v;
        }
        // The nodes whose devices change stand at those they have now.
        let mut mount: Vec<u64> = Vec::new();
        if let Some(list) = a.str("connectors") {
            let connectors: Vec<String> = crate::builtin::common::words(list).into_iter().map(String::from).collect();
            for (_, other) in h.nodes.iter_mut().enumerate().filter(|(k, _)| *k != i) {
                let before = other.connectors.len();
                other.connectors.retain(|c| !connectors.iter().any(|t| c == t));
                if other.item != 0 && other.connectors.len() != before {
                    mount.push(other.id);
                }
            }
            h.nodes[i].connectors = connectors.into_iter().map(Into::into).collect();
            if !by_hand {
                mount.push(id);
            }
        }
        h.bind_places();
        if h.space != 0 && !mount.is_empty() {
            let an = openecraft_analysis::checked_analysis(prj);
            space::mount(prj, &an, &tag, &mount, true);
        }
        harness_topology(prj, a)
    })
}

fn parse_points(s: &str) -> Result<Vec<[f32; 3]>, String> {
    s.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let v: Vec<f32> = p.split(',').map(|c| c.trim().parse::<f32>()).collect::<Result<_, _>>().map_err(|_| tr_fmt!("Not a point: {}", p))?;
            match v.as_slice() {
                v if v.iter().any(|c| !c.is_finite()) => Err(tr_fmt!("Not a point: {}", p)),
                [x, y, z] => Ok([*x, *y, *z]),
                [x, y] => Ok([*x, *y, 0.0]),
                _ => Err(tr_fmt!("Not a point: {}", p)),
            }
        })
        .collect()
}

fn set_segment(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = name_of(a)?;
        let h = stored(prj, a.req("harness"))?;
        if a.flag("remove") {
            let before = h.segments.len();
            h.segments.retain(|s| s.name != name);
            if h.segments.len() == before {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No segment {}", name)));
            }
            return harness_topology(prj, a);
        }
        let points = a.str("points").map(parse_points).transpose()?;
        let node = |end: &str| {
            let named = |n: &str| h.nodes.iter().find(|x| x.name == n).map(|x| Place::of(x.id, &x.name)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No node {}", n)));
            a.str(end).map(|n| named(n.trim())).transpose()
        };
        let (start, end) = (node("start")?, node("end")?);
        let i = match h.segments.iter().position(|s| s.name == name) {
            Some(i) => i,
            None => {
                if start.is_none() || end.is_none() {
                    return Err(tr("A new segment needs its start and end node").into());
                }
                let id = prj.new_id();
                let h = harness_mut(prj, a.req("harness"))?;
                h.segments.push(Segment { id, name, ..Default::default() });
                h.segments.len() - 1
            }
        };
        let h = harness_mut(prj, a.req("harness"))?;
        let s = &mut h.segments[i];
        if let Some(n) = start {
            s.start = n;
        }
        if let Some(n) = end {
            s.end = n;
        }
        if let Some(p) = points {
            s.points = p;
        }
        if let Some(l) = num_in(a, "length", 0.0, NO_MAX)? {
            s.length = l;
        }
        if let Some(closed) = a.value("closed").and_then(Value::as_bool) {
            s.closed = closed;
        }
        h.bind_places();
        harness_topology(prj, a)
    })
}

fn set_protection(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = name_of(a)?;
        let kind = a.str("kind").map(|k| ProtectionKind::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown protection: {}", k)))).transpose()?;
        let (start, end) = (fraction(a, "start")?, fraction(a, "end")?);
        let h = harness_mut(prj, a.req("harness"))?;
        if a.flag("remove") {
            let before = h.protections.len();
            h.protections.retain(|p| p.name != name);
            if h.protections.len() == before {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No protection {}", name)));
            }
            return Ok(json!({ "removed": name }));
        }
        let i = match h.protections.iter().position(|p| p.name == name) {
            Some(i) => i,
            None => {
                let id = prj.new_id();
                let h = harness_mut(prj, a.req("harness"))?;
                h.protections.push(Protection { id, name, end: 1.0, ..Default::default() });
                h.protections.len() - 1
            }
        };
        let segment = segment_of(prj, a)?;
        let h = harness_mut(prj, a.req("harness"))?;
        let p = &mut h.protections[i];
        if let Some(k) = kind {
            p.kind = k;
        }
        if let Some(v) = a.str("part") {
            p.part = v.trim().into();
        }
        if let Some(v) = segment {
            p.segment = v;
        }
        if let Some(v) = start {
            p.start = v;
        }
        if let Some(v) = end {
            p.end = v;
        }
        let p = &h.protections[i];
        Ok(json!({ "id": p.name, "kind": p.kind.key(), "part": p.part, "segment": segment_name(h, &p.segment), "start": p.start, "end": p.end }))
    })
}

fn set_fixing(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = name_of(a)?;
        let kind = a.str("kind").map(|k| FixingKind::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown fixing: {}", k)))).transpose()?;
        let location = fraction(a, "location")?;
        let h = harness_mut(prj, a.req("harness"))?;
        if a.flag("remove") {
            let before = h.fixings.len();
            h.fixings.retain(|f| f.name != name);
            if h.fixings.len() == before {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No fixing {}", name)));
            }
            return Ok(json!({ "removed": name }));
        }
        let i = match h.fixings.iter().position(|f| f.name == name) {
            Some(i) => i,
            None => {
                let id = prj.new_id();
                let h = harness_mut(prj, a.req("harness"))?;
                h.fixings.push(Fixing { id, name, location: 0.5, ..Default::default() });
                h.fixings.len() - 1
            }
        };
        let segment = segment_of(prj, a)?;
        let h = harness_mut(prj, a.req("harness"))?;
        let f = &mut h.fixings[i];
        if let Some(k) = kind {
            f.kind = k;
        }
        if let Some(v) = a.str("part") {
            f.part = v.trim().into();
        }
        if let Some(v) = segment {
            f.segment = v;
        }
        if let Some(v) = location {
            f.location = v;
        }
        let f = &h.fixings[i];
        Ok(json!({ "id": f.name, "kind": f.kind.key(), "part": f.part, "segment": segment_name(h, &f.segment), "location": f.location }))
    })
}

fn set_end(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let device = a.req("device").trim().to_string();
        let pin = a.str("pin").unwrap_or_default().trim().to_string();
        let usage = a.str("usage").map(|u| u.trim().to_string());
        if let Some(u) = usage.as_deref().filter(|u| !u.is_empty() && !harness::USAGES.contains(u)) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown usage: {}", u)));
        }
        let h = harness_mut(prj, a.req("harness"))?;
        if a.flag("remove") {
            let before = h.ends.len();
            h.ends.retain(|e| !(e.device == device && e.pin == pin));
            return Ok(json!({ "removed": before - h.ends.len() }));
        }
        let e = match h.ends.iter().position(|e| e.device == device && e.pin == pin) {
            Some(i) => &mut h.ends[i],
            None => {
                h.ends.push(End { device: device.clone(), pin: pin.clone(), ..Default::default() });
                h.ends.last_mut().unwrap()
            }
        };
        if let Some(v) = a.str("terminal") {
            e.terminal = v.trim().into();
        }
        if let Some(v) = a.str("seal") {
            e.seal = v.trim().into();
        }
        if let Some(v) = a.str("cavity_plug") {
            e.cavity_plug = v.trim().into();
        }
        if let Some(v) = num_in(a, "strip", 0.0, NO_MAX)? {
            e.strip = v;
        }
        if let Some(u) = usage {
            e.usage = u;
        }
        Ok(json!({ "device": e.device, "pin": e.pin, "terminal": e.terminal, "seal": e.seal, "cavity_plug": e.cavity_plug, "strip_mm": e.strip, "usage": e.usage }))
    })
}

fn set_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let part = a.req("part").trim().to_string();
        let kind = match a.str("kind") {
            Some(k) => PartKind::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part kind: {}", k)))?,
            None => PartKind::Accessory,
        };
        let h = harness_mut(prj, a.req("harness"))?;
        if a.flag("remove") {
            let before = h.parts.len();
            h.parts.retain(|p| !(p.part == part && p.kind == kind));
            return Ok(json!({ "removed": before - h.parts.len() }));
        }
        let p = match h.parts.iter().position(|p| p.part == part && p.kind == kind) {
            Some(i) => &mut h.parts[i],
            None => {
                h.parts.push(ExtraPart { kind, part: part.clone(), ..Default::default() });
                h.parts.last_mut().unwrap()
            }
        };
        if let Some(n) = int_in(a, "count", 1, u32::MAX.into())? {
            p.count = n as u32;
        }
        if let Some(v) = a.str("description") {
            p.description = v.trim().into();
        }
        if let Some(v) = a.str("node") {
            p.node = v.trim().into();
        }
        let i = h.parts.iter().position(|p| p.part == part && p.kind == kind).unwrap_or_default();
        h.bind_places();
        let p = &h.parts[i];
        let node = p.node.shown(h.nodes.iter().map(|n| (n.id, n.name.as_str())));
        Ok(json!({ "kind": p.kind.key(), "part": p.part, "count": p.count, "description": p.description, "node": node }))
    })
}

#[cfg(test)]
mod tests;
