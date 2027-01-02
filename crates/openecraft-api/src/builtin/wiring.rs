//! Wiring assistant commands: the routed wires of the panel layout as a checklist with
//! the wiring state, marking wires as wired or as a problem.

use crate::builtin::common::{check_placeholders, int_in, words};
use crate::params::{optional, optional_values, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, designation_schemes, info, CtxSpec};
use openecraft_core::analysis::Analysis;
use openecraft_core::limits::COUNTER;
use openecraft_core::model::designation_schemes::{ConductorType, Trade};
use openecraft_core::model::potentials::PotentialKind;
use openecraft_core::model::{ConnectionEnd, NumberPer, NumberScheme, Project};
use openecraft_core::production::{self, EndTreatment, FerruleCode, Termination, Twin};
use openecraft_core::wiring::{self, Order, Side, State};
use openecraft_core::marking;
use openecraft_core::wirenum;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::HashSet;

pub struct Wiring;

impl Plugin for Wiring {
    fn info(&self) -> Info {
        info("wiring", tr_const!("Wiring"), tr_const!("Wire numbering and wiring marks"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)?;
        add_ctx_commands(reg, designation_schemes::CTX_COMMANDS)
    }
}

const RUN_PAGES: Param = optional("pages", Kind::Str, tr_const!("Only connections with a wire on these pages, comma-separated (default: all)"));
const RUN_WIRES: Param = optional("wires", Kind::Str, tr_const!("Only the connections of the wires with these IDs, comma-separated; added to those of the pages"));

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "wiring_list",
        help: tr_const!("Lists the routed wires of the panel layout as a wiring checklist with end treatment, state and progress"),
        params: &[
            optional("enclosure", Kind::Str, tr_const!("Enclosure name (all if missing)")),
            optional_values("order", tr_const!("device (default), position, cross_section or number"), &Order::KEYS),
            optional("status", Kind::Str, tr_const!("Only wires with this state: open, one_end, locked, wired, changed or problem")),
        ],
        run: |c, a| wiring_list(c.project(), a),
    },
    CtxSpec {
        name: "harness_nailboard",
        help: tr_const!("Nailboard layout of a harness: the branches from the common node to the connectors with length, direction, bundle diameter and pins, and the drawing scale"),
        params: &[param("harness", Kind::Str, tr_const!("Harness tag, e.g. -WH1"))],
        run: |c, a| harness_nailboard(c.project(), a),
    },
    CtxSpec {
        name: "marking_schemes",
        help: tr_const!("Lists the labeling schemes for marking programs (built-in and of the project) and the selected one"),
        params: &[],
        run: |c, a| marking_schemes(c.project(), a),
    },
    CtxSpec {
        name: "mounting_list",
        help: tr_const!("Lists the items of the panel layout in mounting order with place, size, part and mounting state"),
        params: &[optional("enclosure", Kind::Str, tr_const!("Enclosure name (all if missing)"))],
        run: |c, a| mounting_list(c.project(), a),
    },
    CtxSpec {
        name: "find_by_code",
        help: tr_const!("Finds what a code on a label or list of the workshop stands for: routed wires by their number, connection point, device or ID of the lists for wire machines, and panel items by device tag or part number"),
        params: &[param("code", Kind::Str, tr_const!("The scanned or typed code"))],
        run: |c, a| Ok(find_by_code(c.project(), a.req("code"))),
    },
    CtxSpec {
        name: "terminations",
        help: tr_const!("Lists the terminations chosen for wire ends and the kinds there are"),
        params: &[],
        run: |c, a| terminations(c.project(), a),
    },
    CtxSpec {
        name: "renumber_wires",
        help: tr_const!("Numbers the wires by the numbering scheme of the project"),
        params: &[
            optional("overwrite_fixed", Kind::Bool, tr_const!("Also renumber wires with a fixed number")),
            optional("filter", Kind::Str, tr_const!("Name of a scheme of list_designation_schemes: only the wires its filter keeps are numbered, the others keep their numbers")),
        ],
        run: renumber_wires,
    },
    CtxSpec {
        name: "next_wire_number",
        help: tr_const!("Gives the next wire number that no connection has, without setting it: after a number its last digits counted on, else the first free counted number of the numbering"),
        params: &[optional("after", Kind::Str, tr_const!("Wire number to count on from, e.g. W102"))],
        run: |c, a| {
            let open = openecraft_core::netlist::Netlist::build(c.project(), false);
            Ok(json!({ "number": openecraft_core::wirenum::next_free(c.project(), &open, a.str("after").unwrap_or_default()) }))
        },
    },
    CtxSpec {
        name: "carry_over_wire_number",
        help: tr_const!("Gives the connections that still have a wire number the new one, set by hand, after the number of one of them was changed; connections on released pages keep theirs, as do those the filter of the wire numbering leaves out"),
        params: &[
            param("from", Kind::Str, tr_const!("The old wire number")),
            param("to", Kind::Str, tr_const!("The new wire number")),
            RUN_PAGES,
            RUN_WIRES,
            optional("dry_run", Kind::Bool, tr_const!("Only list the old and new numbers, change nothing")),
        ],
        run: carry_over_wire_number,
    },
    CtxSpec {
        name: "set_wire_numbering",
        help: tr_const!("Sets the numbering scheme of the wires (only the given settings) and shows it"),
        params: &[
            optional_values("scheme", tr_const!("sequential, page_column, potential or format"), &NumberScheme::KEYS),
            optional_values("per", tr_const!("connection (one number for all wires of a connection) or wire (every wire between two connection points its own number)"), &NumberPer::KEYS),
            optional("format", Kind::Str, tr_const!("Format of the scheme format: {n} (counter), {page}, {column}, {row}, {potential}, {kind}, {color}, {cross_section}")),
            optional("prefix", Kind::Str, tr_const!("Put in front of the numbers, e.g. W")),
            optional("start", Kind::Int, tr_const!("First counter value (default 1)")).range(0, COUNTER as i64),
            optional("step", Kind::Int, tr_const!("Counting step (default 1)")).range(1, COUNTER as i64),
            optional("digits", Kind::Int, tr_const!("Minimum digits of the counter (leading zeros)")).range(0, 9),
            optional("skip_kinds", Kind::Str, tr_const!("Potential kinds whose connections get no number, separated by commas (l, n, pe, dc_plus, dc_minus, signal)")),
            optional("trades", Kind::Str, tr_const!("Only the connections of these trades get a number, separated by commas (electrical, fluid, process; empty: all)")),
            optional("functions", Kind::List, tr_const!("Only connections at a function with one of these function definitions get a number: the keys of list_function_definitions (empty: all)")),
            optional("conductors", Kind::Str, tr_const!("Only connections carried by these get a number, separated by commas: wire (single wires), cable (cable cores), bundle (wires of harnesses); hoses and pipes stay (empty: all)")),
            optional("hidden", Kind::Bool, tr_const!("Do not show the numbers on the pages")),
            optional("groups", Kind::List, tr_const!("Groups in their order, in place of those there (empty list: none): the first that takes a connection numbers it, the settings number the rest. Each an object: name, by (general, plc, device, property), device (its tag), group (the grouping property), extent (connection, wire, potential), scheme (Sequential, PageColumn, Potential, Format), format, prefix, start, step, digits, sub (subcounter: an object with scope (potential, page, project) and separator), skip_kinds, trades, functions and conductors (the filter, as in a scheme)")),
        ],
        run: set_wire_numbering,
    },
    CtxSpec {
        name: "mark_wire",
        help: tr_const!("Marks a routed wire as wired, connected at one end, locked or a problem, or as open again; the wire is given by its two ends"),
        params: &[
            param("from", Kind::Str, tr_const!("One end, e.g. -K1:A1")),
            param("to", Kind::Str, tr_const!("Other end, e.g. -X1:3")),
            param("state", Kind::Str, tr_const!("wired, from or to (this end is connected), locked (not to be wired for now), unlocked, problem or open")),
            optional("note", Kind::Str, tr_const!("Note, e.g. what the problem is")),
        ],
        run: mark_wire,
    },
    CtxSpec {
        name: "set_marking_scheme",
        help: tr_const!("Adds or changes a labeling scheme of the project, removes it, or selects the scheme used for the marking export"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scheme")),
            optional("columns", Kind::Str, tr_const!("Columns, comma separated: Material, Category, Text, Count, Enclosure, Group, No, PartNumber, TypeNumber, OrderNumber, Manufacturer, Description")),
            optional("separator", Kind::Str, tr_const!("Separator: semicolon, comma or tab")),
            optional("header", Kind::Bool, tr_const!("First row with the column names")),
            optional("one_row_per_label", Kind::Bool, tr_const!("One row per printed label instead of a count")),
            optional("categories", Kind::Str, tr_const!("Markers, comma separated: device, terminal, wire, cable (empty: all)")),
            optional("select", Kind::Bool, tr_const!("Use this scheme for the marking export")),
            optional("remove", Kind::Bool, tr_const!("Remove the scheme from the project")),
        ],
        run: set_marking_scheme,
    },
    CtxSpec {
        name: "move_marking_column",
        help: tr_const!("Moves a column of a labeling scheme before another column; the order is the one of the exported marking"),
        params: &[
            optional("name", Kind::Str, tr_const!("Name of the scheme (empty: the selected one)")),
            param("column", Kind::Str, tr_const!("Column to move: Material, Category, Text, Count, Enclosure, Group, No, PartNumber, TypeNumber, OrderNumber, Manufacturer, Description")),
            optional("before", Kind::Str, tr_const!("Column to put it before; without it: at the end")),
        ],
        run: move_marking_column,
    },
    CtxSpec {
        name: "mark_mounted",
        help: tr_const!("Marks a panel item as mounted or as a problem, or as open again"),
        params: &[
            param("item", Kind::Int, tr_const!("Id of the panel item (from mounting_list)")),
            param("state", Kind::Str, tr_const!("mounted, problem or open")),
            optional("note", Kind::Str, tr_const!("Note, e.g. what the problem is")),
        ],
        run: mark_mounted,
    },
    CtxSpec {
        name: "remove_old_mounting_marks",
        help: tr_const!("Removes the mounting marks of panel items that no longer exist"),
        params: &[],
        run: remove_old_mounting_marks,
    },
    CtxSpec {
        name: "set_termination",
        help: tr_const!("Chooses how wire ends are terminated: bare, with a ferrule or a crimped terminal; at a connection point, at all connection points of a device or for one wire only"),
        params: &[
            param("at", Kind::Str, tr_const!("Connection point, e.g. -K1:13, or a device, e.g. -K1 (all its connection points)")),
            param("kind", Kind::Str, tr_const!("bare, ferrule, twin_ferrule, ring, fork, pin, blade, receptacle, or auto (as the layout sets ferrules)")),
            optional("to", Kind::Str, tr_const!("Other end of the wire, e.g. -X1:3: only this wire")),
        ],
        run: set_termination,
    },
    CtxSpec {
        name: "set_ferrule_length",
        help: tr_const!("Chooses the length of the ferrule at a wire end, or shortens it; by default the longest one is taken that fits the opening of the connection point (8 mm deep where the part does not tell it)"),
        params: &[
            param("at", Kind::Str, tr_const!("Connection point, e.g. -K1:13")),
            param("to", Kind::Str, tr_const!("Other end of the wire, e.g. -X1:3")),
            optional("length", Kind::Num, tr_const!("Length of the metal sleeve as sold in mm (0 or left out: the one that fits)")),
            optional("shorten_to", Kind::Num, tr_const!("Shortened to this length in mm (0 or left out: not shortened)")),
        ],
        run: set_ferrule_length,
    },
    CtxSpec {
        name: "exchange_connection_ends",
        help: tr_const!("Exchanges source and target of a connection in one step; the terminations and the other data of each end stay with its connection point"),
        params: &[
            param("from", Kind::Str, tr_const!("One end of the connection, e.g. -K1:13")),
            param("to", Kind::Str, tr_const!("Other end, e.g. -X1:3")),
        ],
        run: exchange_connection_ends,
    },
    CtxSpec {
        name: "set_connection_point_end",
        help: tr_const!("Presets a connection point of a placed function as the source or the target of its connections; it wins over the project option"),
        params: &[
            param("id", Kind::Int, tr_const!("Symbol id")),
            param("pin", Kind::Int, tr_const!("Zero-based connection point index")),
            param("end", Kind::Str, tr_const!("source, target or none")),
        ],
        run: set_connection_point_end,
    },
    CtxSpec {
        name: "set_ferrules",
        help: tr_const!("Sets how wire ends without a chosen termination are terminated: with ferrules or bare, and with twin ferrules where two wires share a connection point"),
        params: &[
            optional("ferrules", Kind::Bool, tr_const!("Wire ends get ferrules")),
            optional("twin_ferrules", Kind::Bool, tr_const!("Two wires at a connection point share a twin ferrule")),
            optional_values("color_code", tr_const!("Colour code of the ferrules: din (DIN 46228-4, UL 486F), french (NF C 63-023) or special (special colour series)"), &FerruleCode::KEYS),
        ],
        run: set_ferrules,
    },
    CtxSpec {
        name: "remove_old_wiring_marks",
        help: tr_const!("Removes the wiring marks of wires that no longer exist"),
        params: &[],
        run: remove_old_marks,
    },
];

fn renumber_wires(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let filter = match a.str("filter").map(str::trim).filter(|f| !f.is_empty()) {
            Some(name) => Some(designation_schemes::run_filter(prj, name)?),
            None => None,
        };
        let an = Analysis::build(prj);
        let overwrite = a.flag("overwrite_fixed");
        let n = match &filter {
            Some(f) => wirenum::renumber_by(prj, &an.open, &an.netlist, overwrite, f),
            None => wirenum::renumber(prj, &an.open, &an.netlist, overwrite),
        };
        Ok(json!({ "renumbered": n }))
    })
}

fn run_wires(prj: &Project, a: &Args) -> Result<Option<HashSet<u64>>, String> {
    let given = |name| a.str(name).is_some_and(|v| !v.trim().is_empty());
    if !given("pages") && !given("wires") {
        return Ok(None);
    }
    let mut wires = wirenum::wires_on_pages(prj, &super::devices::page_list(prj, a.str("pages"))?);
    for word in words(a.str("wires").unwrap_or_default()) {
        let id = word.parse::<u64>().ok().filter(|id| prj.pages.iter().any(|pg| pg.wires.iter().any(|w| w.id == *id)));
        wires.insert(id.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire {}", word)))?);
    }
    Ok(Some(wires))
}

fn number_changes(prj: &Project, changes: &[wirenum::Change]) -> Value {
    changes
        .iter()
        .filter_map(|c| {
            let &(page, wire) = c.wires.iter().min()?;
            Some(json!({ "page": prj.page_full_name(&prj.pages[page]), "wire": wire, "old": c.old, "new": c.new }))
        })
        .collect()
}

fn carry_over_wire_number(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (from, to) = (a.req("from").trim(), a.req("to").trim());
    if from.is_empty() || to.is_empty() {
        return Err(tr("The old and the new wire number are needed").to_string());
    }
    if from == to {
        return Err(tr("The old and the new wire number are the same").to_string());
    }
    let prj = ctx.project();
    let wires = run_wires(prj, a)?;
    let an = Analysis::build(prj);
    let (changes, released) = wirenum::carried(prj, &an.open, &an.netlist, from, to, wires.as_ref());
    let answer = json!({ "dry_run": a.flag("dry_run"), "changes": number_changes(prj, &changes), "released": released });
    if !a.flag("dry_run") && !changes.is_empty() {
        ctx.edit(|prj| {
            let numbers: Vec<(&[(usize, u64)], &str)> = changes.iter().map(|c| (c.wires.as_slice(), c.new.as_str())).collect();
            openecraft_core::model::connection::set_numbers(prj, &numbers, true);
            Ok(())
        })?;
    }
    Ok(answer)
}

fn scheme_code(s: NumberScheme) -> &'static str {
    match s {
        NumberScheme::Sequential => "sequential",
        NumberScheme::PageColumn => "page_column",
        NumberScheme::Potential => "potential",
        NumberScheme::Format => "format",
    }
}

fn per_code(p: NumberPer) -> &'static str {
    match p {
        NumberPer::Connection => "connection",
        NumberPer::Wire => "wire",
    }
}

fn kind_code(k: PotentialKind) -> &'static str {
    match k {
        PotentialKind::L => "l",
        PotentialKind::N => "n",
        PotentialKind::Pe => "pe",
        PotentialKind::DcPlus => "dc_plus",
        PotentialKind::DcMinus => "dc_minus",
        PotentialKind::Signal => "signal",
        PotentialKind::Other => "other",
    }
}

/// The values `text` of the parameter `name` names by their codes, separated by commas.
fn coded_list<T: Copy>(name: &str, text: &str, all: &[T], code: fn(T) -> &'static str) -> Result<Vec<T>, String> {
    let words = crate::builtin::common::words(text).into_iter().map(str::to_ascii_lowercase);
    words.map(|w| all.iter().copied().find(|v| code(*v) == w).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown value {} for {}", w, name)))).collect()
}

/// The placeholders of a format of the wire numbering.
const PLACEHOLDERS: &[&str] = &["n", "page", "column", "row", "potential", "kind", "color", "cross_section"];

fn set_wire_numbering(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let groups = a.value("groups").filter(|v| !v.is_null()).map(|v| designation_schemes::groups_of(prj, v)).transpose()?;
        let s = &mut prj.wire_numbering;
        if let Some(v) = a.str("scheme") {
            let v = v.trim().to_ascii_lowercase();
            s.scheme = NumberScheme::ALL.into_iter().find(|x| scheme_code(*x) == v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown numbering scheme: {}", v)))?;
        }
        if let Some(v) = a.str("per") {
            let v = v.trim().to_ascii_lowercase();
            s.per = NumberPer::ALL.into_iter().find(|x| per_code(*x) == v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown value for per: {} (connection or wire)", v)))?;
        }
        if let Some(v) = a.str("format") {
            check_placeholders(v, PLACEHOLDERS)?;
            s.format = v.trim().to_string();
        }
        if let Some(v) = a.str("prefix") {
            s.prefix = v.trim().to_string();
        }
        if let Some(v) = int_in(a, "start", 0, u32::MAX.into())? {
            s.start = v as u32;
        }
        if let Some(v) = int_in(a, "step", 1, u32::MAX.into())? {
            s.step = v as u32;
        }
        if let Some(v) = int_in(a, "digits", 0, 9)? {
            s.digits = v as u8;
        }
        if let Some(v) = a.str("skip_kinds") {
            let mut kinds = Vec::new();
            for code in crate::builtin::common::words(v).into_iter().map(str::to_ascii_lowercase) {
                kinds.push(PotentialKind::ALL.into_iter().find(|k| kind_code(*k) == code).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown potential kind: {}", code)))?);
            }
            s.filter.skip_kinds = kinds;
        }
        if let Some(v) = a.str("trades") {
            s.filter.trades = coded_list("trades", v, &Trade::ALL, Trade::key)?;
        }
        if let Some(v) = a.str("conductors") {
            s.filter.conductors = coded_list("conductors", v, &ConductorType::ALL, ConductorType::key)?;
        }
        if let Some(v) = a.value("functions").filter(|v| !v.is_null()) {
            s.filter.functions = serde_json::from_value(v.clone()).map_err(|_| tr_fmt!("{} needs a list of names", "functions"))?;
        }
        if a.value("hidden").is_some_and(|v| !v.is_null()) {
            s.hidden = a.flag("hidden");
        }
        if let Some(groups) = groups {
            for g in &groups {
                check_placeholders(&g.format, PLACEHOLDERS)?;
            }
            s.groups = groups;
            s.check()?;
        }
        let s = &prj.wire_numbering;
        Ok(json!({
            "scheme": scheme_code(s.scheme), "per": per_code(s.per), "format": s.format, "prefix": s.prefix, "start": s.start, "step": s.step, "digits": s.digits,
            "skip_kinds": s.filter.skip_kinds.iter().map(|k| kind_code(*k)).collect::<Vec<_>>(),
            "trades": s.filter.trades, "functions": s.filter.functions, "conductors": s.filter.conductors, "hidden": s.hidden,
            "groups": designation_schemes::groups_json(prj, &s.groups), "groups_without_device": s.without_device(prj)
        }))
    })
}

fn harness_nailboard(prj: &Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("harness");
    let an = openecraft_analysis::checked_analysis(prj);
    let nb = openecraft_core::nailboard::layout(prj, &an, tag).ok_or_else(|| tr_fmt!("Harness {} has no wires", tag))?;
    let branches: Vec<Value> = nb
        .branches
        .iter()
        .map(|b| {
            let pins: Vec<Value> = b.pins.iter().map(|p| json!({ "pin": p[0], "wire": p[1], "color": p[2], "cross_section": p[3], "to": p[4] })).collect();
            json!({ "connector": b.device, "length": b.length.round(), "assumed": b.assumed, "angle": b.angle.round(), "diameter": (b.diameter * 10.0).round() / 10.0, "pins": pins })
        })
        .collect();
    let ((width, height), scale) = openecraft_core::nailboard::sheet(&nb);
    let mut out = json!({ "harness": nb.tag, "wires": nb.wires, "diameter": (nb.diameter * 10.0).round() / 10.0, "scale": format!("1:{scale}"), "sheet": [width, height], "branches": branches });
    if let Some(b) = &nb.bundle {
        for (row, at) in out["branches"].as_array_mut().into_iter().flatten().zip(&b.at) {
            row["node"] = json!(at.map(|i| b.nodes[i].as_str()).unwrap_or_default());
        }
        let share = |v: f32| (v * 1000.0).round() / 1000.0;
        let segments: Vec<Value> = b
            .segments
            .iter()
            .map(|s| {
                let protections: Vec<Value> = s.protections.iter().map(|(name, from, to)| json!({ "name": name, "from": share(*from), "to": share(*to) })).collect();
                let fixings: Vec<Value> = s.fixings.iter().map(|(name, at)| json!({ "name": name, "at": share(*at) })).collect();
                json!({ "segment": s.name, "start": b.nodes[s.start], "end": b.nodes[s.end], "length": s.length.round(), "diameter": (s.diameter * 10.0).round() / 10.0, "angle": s.angle.round(), "closes_loop": s.loops, "protections": protections, "fixings": fixings })
            })
            .collect();
        out["segments"] = json!(segments);
    }
    Ok(out)
}

fn scheme_json(prj: &Project, s: &marking::Scheme) -> Value {
    let separator = match s.separator.as_str() {
        "\t" => "tab",
        "," => "comma",
        _ => "semicolon",
    };
    json!({
        "name": s.name, "builtin": marking::is_builtin(&s.name), "standard": prj.resolve("labeling_scheme", &s.name).map(|r| r.standard), "columns": s.columns.iter().map(|c| c.code()).collect::<Vec<_>>(), "separator": separator,
        "header": s.header, "one_row_per_label": s.one_row_per_label, "categories": s.categories.iter().map(|c| c.code()).collect::<Vec<_>>()
    })
}

fn marking_schemes(prj: &Project, _: &Args) -> Result<Value, String> {
    let selected = marking::scheme(prj, None).map(|s| s.name).unwrap_or_default();
    Ok(json!({ "selected": selected, "schemes": marking::schemes(prj).iter().map(|s| scheme_json(prj, s)).collect::<Vec<_>>() }))
}

fn set_marking_scheme(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = scheme_name(prj, a.req("name"));
        if name.is_empty() {
            return Err(tr_fmt!("Parameter {} has the wrong type", "name"));
        }
        if a.flag("remove") {
            prj.refuse_shadowed("labeling_scheme", &name)?;
            let before = prj.marking.schemes.len();
            prj.marking.schemes.retain(|s| s.name != name);
            if prj.marking.schemes.len() == before {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No labeling scheme named {}", name)));
            }
            prj.drop_general_pin("labeling_scheme", &name);
            if prj.marking.scheme == name && marking::scheme(prj, Some(&name)).is_none() {
                prj.marking.scheme.clear();
            }
            return marking_schemes(prj, a);
        }
        let known = marking::scheme(prj, Some(&name));
        let changes = known.is_none() || ["columns", "separator", "header", "one_row_per_label", "categories"].iter().any(|k| a.value(k).is_some());
        if changes {
            prj.refuse_shadowed("labeling_scheme", &name)?;
        }
        let mut s = known.unwrap_or_else(|| marking::Scheme { name: name.clone(), ..Default::default() });
        if let Some(cols) = a.str("columns") {
            s.columns = crate::builtin::common::words(cols).into_iter().map(|c| marking::Column::parse(c).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown column: {}", c)))).collect::<Result<_, _>>()?;
            if s.columns.is_empty() {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown column: {}", cols)));
            }
            // A column once: the editor and `move_marking_column` name a column by its code.
            if let Some(c) = s.columns.iter().enumerate().find(|(i, c)| s.columns[..*i].contains(c)).map(|(_, c)| c) {
                return Err(tr_fmt!("Column {} is listed twice", c.code()));
            }
        }
        if let Some(sep) = a.str("separator") {
            s.separator = match sep.trim() {
                "semicolon" | ";" => ";",
                "comma" | "," => ",",
                "tab" => "\t",
                other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown separator: {}", other))),
            }
            .into();
        }
        if a.value("header").is_some() {
            s.header = a.flag("header");
        }
        if a.value("one_row_per_label").is_some() {
            s.one_row_per_label = a.flag("one_row_per_label");
        }
        if let Some(cats) = a.str("categories") {
            s.categories = crate::builtin::common::words(cats).into_iter().map(|c| marking::Category::parse(c).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown marker category: {}", c)))).collect::<Result<_, _>>()?;
        }
        // One only chosen stays as it is.
        if changes {
            match prj.marking.schemes.iter_mut().find(|x| x.name == name) {
                Some(x) => *x = s,
                None => prj.marking.schemes.push(s),
            }
        }
        if a.flag("select") {
            prj.marking.scheme = name;
        }
        marking_schemes(prj, a)
    })
}

/// The labeling scheme `raw` names: a scheme of the project or its standards of that name as stored (one with blanks
/// around it, typed or from an old file), else the trimmed name.
fn scheme_name(prj: &Project, raw: &str) -> String {
    if prj.resolve("labeling_scheme", raw).is_some() { raw.to_string() } else { raw.trim().to_string() }
}

fn move_marking_column(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = match a.str("name").map(|n| scheme_name(prj, n)).filter(|n| !n.is_empty()) {
            Some(n) => n,
            None => marking::scheme(prj, None).map(|s| s.name).unwrap_or_default(),
        };
        prj.refuse_shadowed("labeling_scheme", &name)?;
        let column = |c: &str| marking::Column::parse(c).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown column: {}", c)));
        // An empty `before`: at the end, as an omitted one.
        let (col, before) = (column(a.req("column"))?, a.str("before").map(str::trim).filter(|b| !b.is_empty()).map(column).transpose()?);
        let Some(s) = prj.marking.schemes.iter_mut().find(|x| x.name == name) else {
            return Err(if marking::is_builtin(&name) { tr("Built-in scheme: copy it to change it.").to_string() } else { crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No labeling scheme named {}", name)) });
        };
        marking::move_column(s, col, before)?;
        marking_schemes(prj, a)
    })
}

fn mounting_list(prj: &Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::mounting;
    let enclosure = match a.str("enclosure") {
        Some(name) => Some(prj.layout.enclosures.iter().position(|e| e.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure named {}", name)))?),
        None => None,
    };
    let steps: Vec<Value> = mounting::steps(prj, enclosure)
        .into_iter()
        .map(|s| {
            let e = &prj.layout.enclosures[s.enclosure];
            let it = &e.items[s.item];
            json!({
                "enclosure": e.name, "item": it.id, "title": mounting::item_title(it), "phase": s.phase.title(), "part": it.part,
                "face": format!("{:?}", it.face).to_lowercase(), "x": it.x, "y": it.y, "width": it.w, "height": it.h, "state": mounted_code(s.status), "note": s.note
            })
        })
        .collect();
    let p = mounting::progress(prj, enclosure);
    Ok(json!({ "items": steps, "total": p.total, "mounted": p.done - p.changed, "changed": p.changed, "problems": p.problems }))
}

fn mark_mounted(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        use openecraft_core::mounting::{self, Mark};
        let id = a.int("item").unwrap_or_default() as u64;
        let it = prj.layout.enclosures.iter().flat_map(|e| e.items.iter()).find(|i| i.id == id).cloned().ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No panel item with id {}", id)))?;
        let mark = match a.req("state").trim() {
            "mounted" => Some(Mark::Done),
            "problem" => Some(Mark::Problem),
            "open" => None,
            other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown state: {}", other))),
        };
        mounting::set_mark(prj, &it, mark, a.str("note").unwrap_or_default());
        Ok(json!({ "item": id, "state": mounting::status(prj, &it).title() }))
    })
}

fn remove_old_mounting_marks(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    ctx.edit(|prj| Ok(json!({ "removed": openecraft_core::mounting::remove_stale(prj) })))
}

/// The wires and the panel items of a code, each with its state.
fn find_by_code(prj: &Project, code: &str) -> Value {
    use openecraft_core::mounting;
    use openecraft_harness_formats::workshop_code;
    let an = Analysis::build(prj);
    let wires = workshop_code::wires(prj, &an, code).into_iter().map(|i| {
        let w = &an.wiring[i];
        json!({ "enclosure": w.enclosure_names(&prj.layout), "from": w.from, "to": w.to, "number": w.number, "status": wiring::status(prj, w).code() })
    });
    let items = workshop_code::items(prj, code).into_iter().filter_map(|(e, id)| {
        let e = &prj.layout.enclosures[e];
        let it = e.item(id)?;
        Some(json!({ "enclosure": e.name, "item": id, "title": mounting::item_title(it), "part": it.part, "state": mounted_code(mounting::status(prj, it)) }))
    });
    json!({ "wires": wires.collect::<Vec<_>>(), "items": items.collect::<Vec<_>>() })
}

fn mounted_code(s: openecraft_core::mounting::Status) -> &'static str {
    use openecraft_core::mounting::Status;
    match s {
        Status::Open => "open",
        Status::Done => "mounted",
        Status::Changed => "changed",
        Status::Problem => "problem",
    }
}

fn wiring_list(prj: &Project, a: &Args) -> Result<Value, String> {
    let an = Analysis::build(prj);
    let enclosure = match a.str("enclosure") {
        Some(name) => Some(prj.layout.enclosures.iter().position(|e| e.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure named {}", name)))?),
        None => None,
    };
    let order = match a.str("order") {
        Some(o) => Order::from_code(o).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown order: {}", o)))?,
        None => Order::Device,
    };
    let filter = a.str("status").map(|s| s.trim().to_ascii_lowercase());
    let steps: Vec<Value> = wiring::steps(prj, &an.ends, &an.wiring, enclosure, order)
        .into_iter()
        .filter(|st| filter.as_deref().is_none_or(|f| st.status.code() == f))
        .map(|st| {
            let w = &an.wiring[st.wire];
            let behind = wiring::status_behind_lock(prj, w);
            let mut ends = [end_json(&w.from, st.ends[0], st.twins[0].as_ref()), end_json(&w.to, st.ends[1], st.twins[1].as_ref())];
            for (end, at) in ends.iter_mut().zip([&w.from, &w.to]) {
                let [min, max] = an.ends.clamp(at).torque.map(super::panel::known);
                (end["min_torque_nm"], end["max_torque_nm"]) = (json!(min), json!(max));
            }
            json!({
                "enclosure": w.enclosure_names(&prj.layout),
                "from": w.from,
                "to": w.to,
                "number": w.number,
                "potential": w.potential,
                "color": w.color,
                "cross_section": w.cross_section,
                "length_mm": w.length.round(),
                "strip_mm": st.ends[0].map(|e| e.strip),
                "ferrule": st.ends[0].and_then(|e| e.ferrule).map(|f| f.part),
                "ends": ends,
                "status": st.status.code(),
                "before_lock": (behind != st.status).then(|| behind.code()),
                "connected": behind.one_end().map(|side| side.of(w)),
                "note": st.note,
            })
        })
        .collect();
    let p = wiring::progress(prj, &an.wiring, enclosure);
    Ok(json!({
        "wires": steps,
        "progress": {
            "total": p.total,
            "wired": p.done - p.changed,
            "changed": p.changed + p.one_end_changed,
            "problems": p.problems,
            "one_end": p.one_end,
            "locked": p.locked,
            "percent": (p.fraction() * 1000.0).round() / 10.0,
            "length_wired_m": (p.length_done / 10.0).round() / 100.0,
            "length_total_m": (p.length_total / 10.0).round() / 100.0,
        },
        "old_marks": wiring::stale(prj, &an.wiring).len(),
    }))
}

fn mark_wire(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let mut state = match a.req("state").trim().to_ascii_lowercase().as_str() {
            "wired" | "done" => State::Wired,
            "problem" => State::Problem,
            "open" => State::Open,
            "from" => State::End(Side::From),
            "to" => State::End(Side::To),
            "locked" => State::Locked,
            "unlocked" => State::Unlocked,
            x => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown state: {}", x))),
        };
        let an = Analysis::build(prj);
        let (from, to) = (a.req("from").trim(), a.req("to").trim());
        let w = an
            .wiring
            .iter()
            .find(|w| ends_match(w, from, to))
            .ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No routed wire {} – {}", from, to)))?;
        // The ends as given, not as the wire is routed.
        if let State::End(side) = &mut state {
            let point = if *side == Side::From { from } else { to };
            *side = if w.from.trim() == point { Side::From } else { Side::To };
        }
        // What was said at the first end or before the lock stays unless there is a new note.
        let kept = wiring::mark_of(prj, w).filter(|_| matches!(state, State::End(_) | State::Unlocked)).map(|m| m.note.clone());
        let note = a.str("note").map(str::to_string).or(kept).unwrap_or_default();
        wiring::set_state(prj, w, state, &note)?;
        let p = wiring::progress(prj, &an.wiring, None);
        Ok(json!({ "from": w.from, "to": w.to, "status": wiring::status(prj, w).code(), "wired": p.done - p.changed, "total": p.total }))
    })
}

/// Whether the routed wire `w` runs between the ends `from` and `to`, in either direction; blanks around
/// the ends are not compared.
fn ends_match(w: &openecraft_core::panel::RoutedWire, from: &str, to: &str) -> bool {
    let (f, t, from, to) = (w.from.trim(), w.to.trim(), from.trim(), to.trim());
    (f == from && t == to) || (f == to && t == from)
}

/// A wire end with its termination, stripping length and part, and the other wire
/// sharing its twin ferrule (the part is given at the first of them).
fn end_json(at: &str, e: Option<EndTreatment>, twin: Option<&Twin>) -> Value {
    json!({
        "at": at,
        "termination": e.map(|e| e.kind.key()),
        "strip_mm": e.map(|e| e.strip),
        "ferrule_mm": e.and_then(|e| e.ferrule).map(|f| f.whole),
        "shortened_to_mm": e.and_then(|e| e.ferrule).filter(|f| f.cut()).map(|f| f.length),
        "part": e.filter(|e| !e.shared).map(|e| e.part()).filter(|p| !p.is_empty()),
        "description": e.map(|e| e.describe()),
        "missing": e.is_some_and(|e| e.missing()),
        "twin_with": twin.map(|t| t.with.clone()),
    })
}

fn exchange_connection_ends(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let [source, target] = openecraft_core::netlist::ends::exchange(prj, a.req("from"), a.req("to"))?;
        Ok(json!({ "source": source, "target": target }))
    })
}

fn set_connection_point_end(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = a.int("id").unwrap_or_default() as u64;
        let pin = int_in(a, "pin", 0, u32::MAX.into())?.unwrap_or(0) as usize;
        let end = match a.req("end").trim() {
            "none" | "" => None,
            k => Some(ConnectionEnd::from_key(k).ok_or_else(|| tr_fmt!("Unknown connection end: {}", k))?),
        };
        let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == id)).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
        if prj.pages[page].locked {
            return Err(openecraft_core::model::released::Refusal::of(prj, [prj.pages[page].id]).refuse());
        }
        let s = prj.pages[page].symbols.iter_mut().find(|s| s.id == id).expect("symbol of the page");
        if pin >= s.pins.len() {
            return Err(tr_fmt!("Connection point index {} is out of range", pin));
        }
        match end {
            Some(end) => s.pin_ends.insert(pin, end),
            None => s.pin_ends.remove(&pin),
        };
        openecraft_core::netlist::ends::align_routes(prj);
        Ok(json!({ "id": id, "pin": pin, "end": end.map_or("none", ConnectionEnd::key) }))
    })
}

fn set_termination(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let at = a.req("at").trim().to_string();
        let to = a.str("to").unwrap_or_default().trim().to_string();
        if at.is_empty() {
            return Err(tr_fmt!("Missing parameter: {}", "at"));
        }
        let kind = match a.req("kind").trim() {
            "auto" | "" => None,
            k => Some(Termination::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown termination: {}", k)))?),
        };
        let an = Analysis::build(prj);
        let wire_ends = &an.ends;
        production::choose_termination(prj, wire_ends, &at, &to, kind);
        // The wire ends it applies to now.
        let on = |end: &str, other: &str| (end == at || end.strip_prefix(at.as_str()).is_some_and(|rest| rest.starts_with(':'))) && (to.is_empty() || other == to);
        let ends: Vec<Value> = an
            .wiring
            .iter()
            .flat_map(|w| [(&w.from, &w.to), (&w.to, &w.from)].map(|(end, other)| (end.clone(), other.clone(), w.cross_section.clone())))
            .filter(|(end, other, _)| on(end, other))
            .map(|(end, other, cs)| end_json(&end, wire_ends.end(prj, &end, &other, &cs), wire_ends.twin(prj, &end, &other).as_ref()))
            .collect();
        Ok(json!({ "at": at, "to": to, "termination": kind.map(|k| k.key()).unwrap_or("auto"), "ends": ends }))
    })
}

fn set_ferrule_length(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (at, to) = (a.req("at").trim().to_string(), a.req("to").trim().to_string());
        let ends = Analysis::build(prj).ends;
        let Some(cs) = ends.wires_at(&at).iter().find(|(other, _)| *other == to).map(|(_, cs)| cs.clone()) else {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire from {} to {}", at, to)));
        };
        let [length, cut] = ["length", "shorten_to"].map(|k| a.num(k).unwrap_or(0.0));
        production::set_sleeve(prj, &ends, &at, &to, &cs, length, cut)?;
        let e = ends.end(prj, &at, &to, &cs);
        let depth = ends.depth(&at);
        let mut v = end_json(&at, e, ends.twin(prj, &at, &to).as_ref());
        v["opening_mm"] = json!((depth > 0.0).then_some(depth));
        v["looks_out_mm"] = json!(e.map(|e| e.looks_out(depth)));
        Ok(v)
    })
}

fn terminations(prj: &Project, _: &Args) -> Result<Value, String> {
    let chosen: Vec<Value> = prj.layout.terminations.iter().map(|t| json!({ "at": t.at, "to": t.to, "termination": t.kind.key(), "ferrule_mm": (t.sleeve > 0.0).then_some(t.sleeve), "shortened_to_mm": (t.cut > 0.0).then_some(t.cut) })).collect();
    let kinds: Vec<Value> = Termination::ALL.iter().map(|k| json!({ "key": k.key(), "name": k.title() })).collect();
    let codes: Vec<Value> = FerruleCode::ALL.iter().map(|c| json!({ "key": c.key(), "name": c.title() })).collect();
    Ok(json!({ "ferrules": prj.layout.ferrules, "twin_ferrules": prj.layout.twin_ferrules, "color_code": prj.layout.ferrule_code.key(), "chosen": chosen, "kinds": kinds, "color_codes": codes }))
}

fn set_ferrules(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        if let Some(on) = a.value("ferrules").and_then(Value::as_bool) {
            prj.layout.ferrules = on;
        }
        if let Some(on) = a.value("twin_ferrules").and_then(Value::as_bool) {
            prj.layout.twin_ferrules = on;
        }
        if let Some(v) = a.str("color_code") {
            prj.layout.ferrule_code = FerruleCode::from_key(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown colour code: {} (din, french, special)", v.trim())))?;
        }
        Ok(json!({ "ferrules": prj.layout.ferrules, "twin_ferrules": prj.layout.twin_ferrules, "color_code": prj.layout.ferrule_code.key() }))
    })
}

fn remove_old_marks(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let an = Analysis::build(prj);
        let removed = wiring::remove_stale(prj, &an.wiring);
        Ok(json!({ "removed": removed }))
    })
}

#[cfg(test)]
mod tests;
