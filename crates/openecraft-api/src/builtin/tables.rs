//! Table commands: devices, connections, terminals, cables, plug pins, PLC points, pages and parts as rows to read and change in bulk,
//! and the CSV round trip.

use crate::params::{optional, optional_values, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::common::page_index;
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::collab::held;
use openecraft_core::model::{connection, Cable, Project};
use openecraft_core::netlist::shorts::{self, Joint};
use openecraft_core::netlist::Netlist;
use openecraft_core::search::{self, Query};
use openecraft_core::tables::{self, TableKind};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

pub struct Tables;

impl Plugin for Tables {
    fn info(&self) -> Info {
        info("tables", tr_const!("Tables"), tr_const!("Changes the device, connection and terminal tables"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

const FIND_MODE: Param = optional_values("mode", tr_const!("How the text is read: text (default), wildcard (* any characters but blanks, ? one; begins and ends at a word, e.g. M1*) or regex (a regular expression; $1 in a replacement is its first group)"), &search::Mode::KEYS);
const FIND_PAGES: Param = optional("pages", Kind::Str, tr_const!("Only on these pages, comma-separated (default: all)"));
const FIND_STRUCTURE: Param = optional("structure", Kind::Str, tr_const!("Only in this structure node, e.g. =A1+L1: devices, terminals and cables by their tag, the rest by its page"));

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name:"trace_wire_routes",
        help:tr_const!("Traces local drawn routes between exact connection points, including interruption points"),
        params:&[param("routes",Kind::Object,tr_const!("Object with pairs of from and to symbol IDs and zero-based pin indices"))],
        run: |c, a| trace_wire_routes(c.project(), a),
    },
    CtxSpec {
        name: "list_connections",
        help: tr_const!("Lists native point-to-point wiring connections by symbol ID and pin index"),
        params: &[],
        run: |c, a| list_connections(c.project(), a),
    },
    CtxSpec {
        name: "list_nets",
        help: tr_const!("Lists native net membership by symbol ID and pin index"),
        params: &[
            optional("bridge_terminals", Kind::Bool, tr_const!("Include internal terminal bridges")),
            optional("page", Kind::Str, tr_const!("Only the nets with a connection point on this page")),
            optional("potential", Kind::Str, tr_const!("Only the nets of this potential, e.g. L1")),
        ],
        run: |c, a| list_nets(c.project(), a),
    },
    CtxSpec {
        name: "track_connection",
        help: tr_const!("Follows the connection of a wire over all pages: its net up to the next connection points, its signal on through terminals and protective devices, or its potential on through switching devices too"),
        params: &[
            param("wire", Kind::Int, tr_const!("Id of the wire")),
            optional("extent", Kind::Str, tr_const!("net, signal or potential (default)")),
        ],
        run: |c, a| track_connection(c.project(), a),
    },
    CtxSpec {
        name: "find_shorts",
        help: tr_const!("Finds what joins potentials in the wiring (the check reports \"Short circuit between potentials\"): the wires, symbols and jumpers without which the potentials are apart. With together false each of them joins the potentials alone; with together true there are several ways and all of them have to go"),
        params: &[],
        run: |c, _| Ok(find_shorts(c.project())),
    },
    CtxSpec {
        name: "find",
        help: tr_const!("Finds text in the whole project: pages, device tags, function texts, free texts, wire numbers, terminals, cables, parts, descriptions and the values of defined properties"),
        params: &[
            optional("text", Kind::Str, tr_const!("Text to find (not needed with compare)")),
            optional("case_sensitive", Kind::Bool, tr_const!("Match case")),
            optional("whole_word", Kind::Bool, tr_const!("Whole words only")),
            optional("kinds", Kind::Str, tr_const!("Only these kinds, separated by commas: page, device, function_text, text, wire_number, terminal, cable, part, description, property, potential, macro")),
            optional("property", Kind::Str, tr_const!("Only the values of this property, by key or name")),
            optional("compare", Kind::Str, tr_const!("With property: operator and value in a unit of the property instead of the text, e.g. \"> 2 kW\"")),
            FIND_MODE,
            FIND_PAGES,
            FIND_STRUCTURE,
            optional("switched_off", Kind::Bool, tr_const!("Also what inactive project options switch off; these hits name their option")),
        ],
        run: |c, a| find(c.project(), a),
    },
    CtxSpec {
        name: "replace_text",
        help: tr_const!("Replaces text in free texts, function texts, page, device and cable descriptions of the whole project; released pages stay"),
        params: &[
            param("find", Kind::Str, tr_const!("Text to find")),
            param("replace", Kind::Str, tr_const!("Replacement")),
            optional("case_sensitive", Kind::Bool, tr_const!("Match case")),
            optional("whole_word", Kind::Bool, tr_const!("Whole words only")),
            optional("kinds", Kind::Str, tr_const!("Only these kinds, separated by commas: page, function_text, text, description")),
            FIND_MODE,
            FIND_PAGES,
            FIND_STRUCTURE,
        ],
        run: replace_text,
    },
    CtxSpec {
        name: "table_set",
        help: tr_const!("Changes a cell of a table: device tag, function text, description, part; wire number, colour, cross-section, cable, core; strip, terminal"),
        params: &[KIND, param("key", Kind::Str, tr_const!("Row key (from table_get)")), param("column", Kind::Str, tr_const!("Column name, e.g. Description")), param("value", Kind::Str, tr_const!("New value"))],
        run: table_set,
    },
    CtxSpec {
        name: "table_replace",
        help: tr_const!("Finds and replaces text in a column of all (filtered) rows; without find the column is filled with the replacement"),
        params: &[
            KIND,
            param("column", Kind::Str, tr_const!("Column name, e.g. Description")),
            optional("find", Kind::Str, tr_const!("Text to find; empty: fill")),
            param("replace", Kind::Str, tr_const!("Replacement")),
            optional("filter", Kind::Str, tr_const!("Only rows containing this text, or rows whose property satisfies a comparison such as power > 2 kW")),
        ],
        run: table_replace,
    },
];

pub const KIND: Param = param("table", Kind::Str, tr_const!("devices, connections, terminals, cables, plugs, plc, pages, parts, inspection or inspection_data"));

fn list_connections(prj: &Project, _: &Args) -> Result<Value, String> {
    let potentials = Netlist::build(prj, true);
    let open = Netlist::build(prj, false);
    let endpoint = |pin: openecraft_core::netlist::PinRef| {
        json!({"symbol":prj.pages[pin.page].symbols[pin.sym].id,"pin":pin.pin})
    };
    let pairs = openecraft_core::core_rules::PairsAsked::new(prj);
    let groupings = openecraft_core::wirenum::groupings(prj, &open);
    // The first point of a connection counts.
    let planned: HashMap<connection::ConnectionKey, &str> =
        prj.pages.iter().flat_map(|pg| &pg.conn_defs).rev().filter_map(|c| c.planned().map(|(a, b)| (connection::ConnectionKey::new(a.into(), b.into()), c.group.as_str()))).collect();
    let cables: HashMap<&str, &Cable> = prj.cables.iter().rev().map(|c| (c.tag.as_str(), c)).collect();
    Ok(Value::Array(openecraft_core::netlist::connections_as_drawn(prj, &openecraft_core::netlist::connections(prj, &potentials, &open)).iter().map(|c| {
        let group = c.wires.first().map_or_else(|| planned.get(&c.key).copied(), |w| groupings.get(&w.1).map(String::as_str)).unwrap_or_default();
        json!({"key":c.key.to_string(),"from":endpoint(c.a),"to":endpoint(c.b),"potential":c.potential,"number":c.number,
               "color":c.color,"color_name":openecraft_core::potentials::Palette::of(prj).name(&c.color),"cross_section":c.cross_section,"wire_type":c.wire_type,"feedthroughs":c.feedthroughs,"part":c.part,"length":c.length,"description":c.description,"group":group,"cable":c.cable,"core":c.core,"pair":cables.get(c.cable.as_str()).map_or("", |cable| cable.pair_of(&c.core)),"pair_asked":pairs.of(c),"route_traced":c.route_traced,"kind":c.kind(),"administration":c.administration(),"wires":c.wires.iter().map(|(page,id)|json!({"page":prj.pages[*page].id,"id":id})).collect::<Vec<_>>()})
    }).collect()))
}

fn trace_wire_routes(prj:&Project,a:&Args)->Result<Value,String> {
    let invalid=||openecraft_i18n::tr("Invalid local wire route query");
    let pairs=a.value("routes").and_then(|v|v.get("pairs")).and_then(Value::as_array).ok_or_else(invalid)?;
    let open=Netlist::build(prj,false);
    let routes=openecraft_core::netlist::LocalRoutes::new(prj,&open);
    let numbers=openecraft_core::wirenum::wire_numbers(prj,&open,None);
    pairs.iter().map(|pair| {
        let endpoint=|side:&str|->Result<(u64,usize),String> {
            let symbol=pair.get(side).and_then(|v|v.get("symbol")).and_then(Value::as_u64).ok_or_else(invalid)?;
            let pin=pair.get(side).and_then(|v|v.get("pin")).and_then(Value::as_u64).and_then(|p|usize::try_from(p).ok()).ok_or_else(invalid)?;
            Ok((symbol,pin))
        };
        let route=routes.route(endpoint("from")?,endpoint("to")?);
        let wires=route.iter().flatten().filter_map(|(page,id)| {
            let p=&prj.pages[*page];let w=p.wires.iter().find(|w|w.id==*id)?;
            Some(json!({"page":p.id,"id":id,"wire_type":w.wire_type,"color":w.color,"cross_section":w.cross_section,"number":numbers.get(id).cloned().unwrap_or_default()}))
        }).collect::<Vec<_>>();
        Ok(json!({"from":pair["from"],"to":pair["to"],"route_traced":route.is_some(),"wires":wires}))
    }).collect::<Result<Vec<_>,_>>().map(Value::Array)
}

fn track_connection(prj: &Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::potentials::{track, Extent};
    let extent = match a.str("extent") {
        None => Extent::Potential,
        Some(s) => Extent::from_code(s).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown extent {}: net, signal or potential", s)))?,
    };
    let id = a.int("wire").unwrap_or_default() as u64;
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let found = track(prj, &nl, &open, id, extent).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", id)))?;
    let pages: Vec<Value> = found.wires.chunk_by(|x, y| x.0 == y.0)
        .map(|w| json!({ "page": openecraft_core::structure::page_full_name(&prj.pages[w[0].0]), "wires": w.iter().map(|w| w.1).collect::<Vec<_>>() }))
        .collect();
    let mut points: Vec<String> = found.pins.iter().map(|&q| openecraft_core::netlist::pin_designation(prj, q)).collect();
    points.sort_by(|x, y| openecraft_core::model::natural_cmp(x, y));
    points.dedup();
    Ok(json!({ "extent": extent.code(), "potential": found.potential, "pages": pages, "points": points }))
}

fn list_nets(prj: &Project, a: &Args) -> Result<Value, String> {
    let bridged = a.value("bridge_terminals").and_then(Value::as_bool).unwrap_or(true);
    let netlist = Netlist::build(prj, bridged);
    let netlist = if bridged { openecraft_core::netlist::as_drawn(prj, &netlist) } else { std::borrow::Cow::Borrowed(&netlist) };
    let on_page: Option<BTreeSet<usize>> = match a.str("page") {
        Some(name) => {
            let ids: BTreeSet<u64> = prj.pages[page_index(prj, name)?].symbols.iter().map(|s| s.id).collect();
            Some(netlist.pin_net.iter().chain(&netlist.connection_point_net).filter(|((symbol, _), _)| ids.contains(symbol)).map(|(_, net)| *net).collect())
        }
        None => None,
    };
    let wanted: Option<BTreeSet<usize>> = (on_page.is_some() || a.str("potential").is_some()).then(|| {
        let touches = |net: usize| on_page.as_ref().is_none_or(|nets| nets.contains(&net));
        let carries = |net: usize| a.str("potential").is_none_or(|p| openecraft_core::potentials::potential_at(prj, &netlist, net).as_deref() == Some(p));
        (0..netlist.nets.len()).filter(|&net| touches(net) && carries(net)).collect()
    });
    let shown = |net: usize| wanted.as_ref().is_none_or(|w| w.contains(&net));
    let mut pins: Vec<_> = netlist.pin_net.iter().filter(|(_, net)| shown(**net)).map(|(&(symbol, pin), &net)| (symbol, pin, net)).collect();
    pins.sort_unstable();
    let mut points: Vec<_> = netlist.connection_point_net.iter().filter(|(_, net)| shown(**net)).map(|(&(symbol, pin), &net)| (symbol, pin, net)).collect();
    points.sort_unstable();
    Ok(json!({
        "pins": pins.into_iter().map(|(symbol,pin,net)| json!({"symbol":symbol,"pin":pin,"net":net})).collect::<Vec<_>>(),
        "connection_points": points.into_iter().map(|(symbol,pin,net)| json!({"symbol":symbol,"pin":pin,"net":net})).collect::<Vec<_>>()
    }))
}

fn find_shorts(prj: &Project) -> Value {
    let joint = |j: &Joint| match j {
        Joint::Wire(page, id) => {
            let page = &prj.pages[*page];
            let ends = page.wires.iter().find(|w| w.id == *id).map(|w| [[w.a.x, w.a.y], [w.b.x, w.b.y]]);
            json!({ "kind": "wire", "page": page.name, "id": id, "ends": ends })
        }
        Joint::Symbol(page, id) => {
            let page = &prj.pages[*page];
            let s = page.symbols.iter().find(|s| s.id == *id);
            json!({ "kind": "symbol", "page": page.name, "id": id, "tag": s.map(|s| &s.tag), "label": s.map(|s| &s.label), "symbol": s.map(|s| &s.sym) })
        }
        Joint::Jumper(strip, i) => {
            let ends = prj.strips.get(strip).and_then(|s| s.links.get(*i)).map(|l| [l.a.symbol, l.b.symbol]);
            let label = |id: u64| prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).map(|s| s.label.clone());
            json!({ "kind": "jumper", "strip": strip, "terminals": ends.map(|e| e.map(label)) })
        }
    };
    let found: Vec<Value> = shorts::shorts(prj).iter().map(|s| json!({ "potentials": s.potentials, "together": s.together, "joints": s.joints.iter().map(joint).collect::<Vec<_>>() })).collect();
    json!({ "shorts": found })
}

pub fn kind(a: &Args) -> Result<TableKind, String> {
    TableKind::from_key(a.req("table")).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown table: {}", a.req("table"))))
}

fn column(prj: &Project, kind: TableKind, name: &str) -> Result<usize, String> {
    tables::column_index(prj, kind, name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown column: {}", name)))
}

fn table_set(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let kind = kind(a)?;
        let col = column(prj, kind, a.req("column"))?;
        let open = Netlist::build(prj, false);
        let changed = tables::set_cell(prj, &open, kind, a.req("key"), col, a.req("value"), &Default::default())?;
        Ok(json!({ "changed": changed }))
    })
}

fn table_replace(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let kind = kind(a)?;
        let col = column(prj, kind, a.req("column"))?;
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let all = tables::rows_in(prj, &nl, &open, kind, &Default::default());
        let rows: Vec<tables::Row> = tables::filter_rows(prj, kind, &all, a.str("filter").unwrap_or(""))?.into_iter().cloned().collect();
        // What a branch holds, or what is outside the section of this one, stays as it is.
        let sections = held::read_only(prj);
        let find = a.str("find").unwrap_or("");
        let keeps = |prj: &Project, row: &tables::Row, column: usize, value: &str| sections.entry(prj, &open, kind, row, column, value).map(str::to_string);
        let (done, refused) = tables::replace(prj, &open, kind, &rows, col, find, a.req("replace"), &Default::default(), &keeps);
        // Rows on released pages: one refusal for all of them, so that nothing changes and one revision takes every row.
        if !refused.is_empty() {
            return Err(refused.refuse());
        }
        let mut out = json!({ "changed": done.changed, "problems": done.problems });
        if let Some((n, why)) = done.kept {
            out["kept_by_working_sections"] = json!(n);
            out["kept_because"] = json!(why);
        }
        Ok(out)
    })
}

fn query(prj: &Project, a: &Args) -> Result<Query, String> {
    let mut kinds = Vec::new();
    for code in crate::builtin::common::words(a.str("kinds").unwrap_or_default()) {
        kinds.push(search::Kind::from_code(code).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown kind: {}", code)))?);
    }
    // `find` searches `text`, `replace_text` replaces `find`.
    let text = a.str("find").or(a.str("text")).unwrap_or_default();
    let (property, compare) = (a.str("property").unwrap_or_default().trim().to_string(), a.str("compare").unwrap_or_default().trim().to_string());
    if (!compare.is_empty() || !property.is_empty()) && kinds.is_empty() {
        kinds.push(search::Kind::Property);
    }
    if compare.is_empty() && text.is_empty() {
        return Err(tr_fmt!("Missing parameter: {}", if a.value("find").is_some() { "find" } else { "text" }));
    }
    let pages = super::devices::page_list(prj, a.str("pages"))?.into_iter().map(|i| prj.pages[i].id).collect();
    Ok(Query {
        text: text.to_string(),
        mode: a.str("mode").and_then(search::Mode::from_key).unwrap_or_default(),
        case_sensitive: a.flag("case_sensitive"),
        whole_word: a.flag("whole_word"),
        kinds,
        property,
        compare,
        pages,
        structure: a.str("structure").unwrap_or_default().trim().to_string(),
    })
}

fn find(prj: &Project, a: &Args) -> Result<Value, String> {
    let q = query(prj, a)?;
    let mut hits = search::find(prj, &q)?;
    let off = if a.flag("switched_off") { search::find_switched_off(prj, &q)? } else { Vec::new() };
    // The data of a device that is on switched-off content alone: the hit with the place says more.
    hits.retain(|h| h.page.is_some() || !off.iter().any(|o| o.kind == h.kind && o.text == h.text));
    let id = |item: u64| Some(item).filter(|i| *i != 0);
    let shown = hits.into_iter().map(|h| json!({ "kind": h.kind.code(), "page": h.page.map(|p| prj.pages[p].name.clone()), "id": id(h.item), "text": h.text }));
    Ok(Value::Array(shown.chain(off.into_iter().map(|h| json!({ "kind": h.kind.code(), "page": h.page, "id": id(h.item), "text": h.text, "option": h.option }))).collect()))
}

fn replace_text(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let q = query(prj, a)?;
        let n = search::replace(prj, &q, a.req("replace"))?;
        Ok(json!({ "changed": n }))
    })
}

#[cfg(test)]
mod tests;
