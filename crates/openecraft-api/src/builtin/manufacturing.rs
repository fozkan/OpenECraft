//! Panel manufacturing ([`openecraft_core::manufacturing`]): CNC machines and their
//! programs, drilling / milling / punching strategies, copper bars, the enclosure
//! configurator, the hand-off of jobs to the machines and the production feedback.

use openecraft_analysis::checks::unfixed;
use openecraft_core::manufacturing::machines::ToolExt;
use openecraft_core::manufacturing::bars::CopperBarExt;
use openecraft_core::panel::EnclosureExt;
use openecraft_core::production::SheetExt;
use crate::builtin::common::{int_in, num_in, NO_MAX};
use crate::params::{optional, param, Args, Kind, Param};
use super::{add_ctx_commands, CtxSpec};
use crate::{Ctx, Registry, Table};
use crate::{Export, Info, Plugin, Text};
use openecraft_core::manufacturing::{self as mf, bar_dxf, bars, configurator, feedback, handoff, machine_file, machines, nc_files, post, program_names, strategy, strategy::{HolesFrom, NextTool, Surface}, template, BarPlace, BarRules, CopperBar, Machine, Method, Strategy};
use openecraft_core::model::Project;
use openecraft_core::production::{self, nc_dxf, nc_dxf::{NcDxf, ThreadCircle}};
use openecraft_core::exporters::HARNESSES;
use openecraft_formats::exporters::{source_of, WIRES, WIRES_IN};
use openecraft_harness_formats::wire_record;
use openecraft_core::panel::{self, Face};
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::report_queries::Area;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

const ENCLOSURE: &str = tr_const!("Enclosure (location, e.g. +CAB1)");
const FACE: &str = tr_const!("Face: plate, door, left, right, rear, roof or bottom");
const SHEET: &str = tr_const!("Face: plate, door, left, right, rear, roof or bottom; door_left and door_right for the leaves of a double door; plane1, plane2, ... for the sheets of the mounting planes");
const ONE_ENCLOSURE: Param = optional("enclosure", Kind::Str, tr_const!("Enclosure (location, e.g. +CAB1; default: the only one of the project)"));
const NC_SHEET: Param = optional("face", Kind::Str, tr_const!("Face (default: plate), door, left, right, rear, roof or bottom; door_left and door_right for the leaves of a double door; plane1, plane2, ... for the sheets of the mounting planes"));
const FACES: Param = optional("faces", Kind::Str, tr_const!("Only these faces, separated by commas: plate, door, left, right, rear, roof or bottom; door_left, door_right, plane1, plane2, ... for single sheets (default: all)"));
const ITEMS: Param = optional("items", Kind::Str, tr_const!("Only the holes and cutouts of these items, separated by commas: device tags or item ids (default: all)"));
const MACHINE: &str = tr_const!("Machine id (default: the machine of the face)");
const DATE: &str = tr_const!("Date (YYYY-MM-DD)");

pub struct PanelManufacturing;

/// What the CNC programs and the cutting list are made from: the enclosures, machines, copper bars and jobs, and the
/// parts with their holes and bar profiles.
const PROGRAM_READS: &[Area] = &[Area::Layout, Area::Parts];

impl Plugin for PanelManufacturing {
    fn info(&self) -> Info {
        Info {
            id: "panel_manufacturing".into(),
            name: Text::Borrowed(tr_const!("Panel manufacturing")),
            version: env!("CARGO_PKG_VERSION").into(),
            description: Text::Borrowed(tr_const!("CNC programs for drilling, milling and punching machines, copper bar bending, enclosure configurator, hand-off to production and production feedback")),
        }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)?;
        reg.check("panel_manufacturing", tr_const!("Panel manufacturing"), |prj, _| Ok(issues(prj)))
            .check_reads(PROGRAM_READS, |rd| Ok(issues(&rd.view(PROGRAM_READS))))
            .check_trade("mechanical")
            .explain(tr_const!("The machines cannot make a part of the enclosure as planned: a cutout, hole or copper bar does not fit the machine, its tools or the material, a program changed since it was handed off, or the workshop reported a problem. Fix: change the cutout or bar, choose another machine or tool, or hand off the changed program again.")).without_fix(unfixed::of("panel_manufacturing"))
            .report("cnc_operations", tr_const!("CNC operations"), |prj, _| operations_report(prj))
            .reads(PROGRAM_READS, None, |rd| operations_report(&rd.view(PROGRAM_READS)))
            .report("copper_bar_cutting", tr_const!("Copper bar cutting list"), |prj, _| Ok(cutting_report(prj)))
            .reads(PROGRAM_READS, None, |rd| Ok(cutting_report(&rd.view(PROGRAM_READS))))
            .report("production_status", tr_const!("Production status"), |prj, _| Ok(status_report(prj)))
            .reads(&[Area::Layout], None, |rd| Ok(status_report(&rd.view(&[Area::Layout]))))
            .exporter("manufacturing_package", tr_const!("Manufacturing package (CNC programs, JSON)"), "json", |prj| {
                serde_json::to_string_pretty(&handoff::package_all(prj)?).map_err(|e| e.to_string())
            })
            .exporter_with("cnc_programs", tr_const!("CNC programs (ZIP)"), "zip", true, vec![optional("enclosure", Kind::Str, tr_const!("Enclosure (location, e.g. +CAB1; default: all)")), FACES, ITEMS], |prj, _, a| {
                let prj = &*nc_files::only(prj, given(a, "items"))?;
                Ok(Export::Binary(handoff::zip(prj, a.str("enclosure"), given(a, "faces"))?))
            })
            .exporter("copper_bar_program", tr_const!("Busbar machine program (CSV)"), "csv", |prj| {
                let m = machines::get(prj, &prj.layout.manufacturing.bar_machine)?;
                Ok(bars::program(prj, &m, None).0)
            })
            .exporter_with("copper_bar_dxf", tr_const!("Flat pattern of a copper bar (DXF)"), "dxf", false, vec![optional("bar", Kind::Str, tr_const!("Name or id of the copper bar (default: the only one of the project)"))], |prj, _, a| {
                let bar = a.str("bar").map(str::trim).filter(|s| !s.is_empty());
                Ok(Export::Text(bar_dxf::dxf(prj, bar_dxf::find(prj, bar)?)?))
            })
            .exporter_with("copper_bar_dxf_zip", tr_const!("Flat patterns of all copper bars (DXF, ZIP)"), "zip", true, vec![optional("enclosure", Kind::Str, tr_const!("Enclosure (location, e.g. +CAB1; default: all)"))], |prj, _, a| {
                Ok(Export::Binary(bar_dxf::zip(prj, a.str("enclosure"))?))
            })
            .exporter_with("cnc_machine", tr_const!("CNC machine with its tools (JSON)"), "json", false, vec![optional("machine", Kind::Str, tr_const!("Machine id (default: the machine of the sheets)"))], |prj, _, a| {
                let id = a.str("machine").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&prj.layout.manufacturing.sheet_machine);
                Ok(Export::Text(machine_file::write(&machines::get(prj, id)?)?))
            })
            .exporter_with("nc_dxf", tr_const!("NC data of a sheet (DXF)"), "dxf", false, vec![ONE_ENCLOSURE, NC_SHEET], |prj, _, a| {
                let (enc, sheet) = nc_sheet(prj, a)?;
                Ok(Export::Text(production::nc_dxf(prj, enc, sheet)))
            })
            .exporter_with("nc_dwg", tr_const!("NC data of a sheet (DWG)"), "dwg", true, vec![ONE_ENCLOSURE, NC_SHEET], |prj, _, a| {
                let (enc, sheet) = nc_sheet(prj, a)?;
                Ok(Export::Binary(openecraft_dwg::dwg::nc_dwg(prj, enc, sheet)?))
            })
            .exporter_with("nc_csv", tr_const!("Drilling list of a sheet (CSV)"), "csv", false, vec![ONE_ENCLOSURE, NC_SHEET], |prj, _, a| {
                let (enc, sheet) = nc_sheet(prj, a)?;
                Ok(Export::Text(production::nc_csv(prj, enc, sheet)))
            })
            .exporter_with("nc_zip", tr_const!("NC data of all sheets (ZIP)"), "zip", true, vec![
                optional("enclosure", Kind::Str, tr_const!("Enclosure (location, e.g. +CAB1; default: all)")),
                optional("files", Kind::Str, tr_const!("Files: dxf (default), dwg or csv")),
                FACES,
                ITEMS,
            ], |prj, _, a| {
                let prj = &*nc_files::only(prj, given(a, "items"))?;
                let ext = a.str("files").unwrap_or("dxf");
                let write = |enc, sheet| match ext {
                    "dxf" => Ok(production::nc_dxf(prj, enc, sheet).into_bytes()),
                    "dwg" => openecraft_dwg::dwg::nc_dwg(prj, enc, sheet),
                    "csv" => Ok(production::nc_csv(prj, enc, sheet).into_bytes()),
                    _ => Err(tr_fmt!("Unknown format: {}", ext)),
                };
                Ok(Export::Binary(nc_files::zip(prj, a.str("enclosure"), given(a, "faces"), ext, write)?))
            });
        Ok(())
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project in one `Ctx::edit`, so each is one named step of typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "cnc_machines",
        help: tr_const!("Lists the CNC machines (built-in and of the project) with their tools and the machine of every face"),
        params: &[],
        run: |c, _| Ok(machines_json(c.project())),
    },
    CtxSpec {
        name: "set_cnc_machine",
        help: tr_const!("Adds or changes a machine of the project (a built-in machine of the same id is replaced) or removes it"),
        params: &[
            param("id", Kind::Str, tr_const!("Machine id (snake_case)")),
            optional("name", Kind::Str, tr_const!("Name of the machine")),
            optional("kind", Kind::Str, tr_const!("Kind: machining, punching or busbar")),
            optional("dialect", Kind::Str, tr_const!("Program format: iso, heidenhain, punch, csv or template (as the template of the machine says)")),
            optional("template", Kind::Str, tr_const!("The program format template: settings, then sections of lines such as [header], [tool], [drill], [tap], [mill_start], [line], [arc_cw], [arc_ccw], [mill_end], [punch] and [footer] with placeholders in braces; empty: the ISO format to start from")).no_file(),
            optional("program_name", Kind::Str, tr_const!("How the programs are named, without extension, with the placeholders {project}, {revision}, {enclosure}, {sheet}, {enclosure_number} and {number}; {number:4} has four digits; empty: {enclosure}_{sheet}")).no_file(),
            optional("tools", Kind::Str, tr_const!("Tools, e.g. D4.2 T1; M5 T21; F10 T30; R22.5 T101; Q92x92 T120")),
            optional("exceptions", Kind::Str, tr_const!("Diameters made with a drill or round punch of another size, e.g. 4.1 T4; 22 T116; empty: none")),
            optional("area_x", Kind::Num, tr_const!("Working area in x, mm")),
            optional("area_y", Kind::Num, tr_const!("Working area in y, mm")),
            optional("max_thickness", Kind::Num, tr_const!("Thickest sheet or bar, mm")),
            optional("rapid", Kind::Num, tr_const!("Rapid traverse, mm/min")),
            optional("feed", Kind::Num, tr_const!("Milling feed, mm/min")),
            optional("hit_time", Kind::Num, tr_const!("Time per drilling, punching or bending operation, s")),
            optional("tool_change", Kind::Num, tr_const!("Time per tool change, s")),
            optional("time_factor", Kind::Num, tr_const!("Correction of the time estimate")),
            optional("remove", Kind::Bool, tr_const!("Removes the machine from the project")),
        ],
        run: set_machine,
    },
    CtxSpec {
        name: "import_cnc_machine",
        help: tr_const!("Takes a machine with its tools, exceptions and program format from the file of the export cnc_machine into the project; settings of the file this version does not know are named in unknown"),
        params: &[
            param("text", Kind::Str, tr_const!("The content of the file (JSON)")).no_file(),
            optional("id", Kind::Str, tr_const!("Another machine id (snake_case) than the one of the file, to have both")).no_file(),
            optional("replace", Kind::Bool, tr_const!("Replaces the machine of the same id, which is refused otherwise")),
        ],
        run: import_machine,
    },
    CtxSpec {
        name: "machining_strategy",
        help: tr_const!("Shows or changes the machining strategy and which machine makes which face"),
        params: &[
            optional("sheet_machine", Kind::Str, tr_const!("Machine of the sheet metal faces")),
            optional("bar_machine", Kind::Str, tr_const!("Machine of the copper bars")),
            optional("face", Kind::Str, FACE),
            optional("machine", Kind::Str, tr_const!("Machine of that face (empty: the sheet machine)")),
            optional("cutouts", Kind::Str, tr_const!("Openings: auto (punch of the size, else contour) or contour")),
            optional("tap", Kind::Bool, tr_const!("Cut threads on the machine")),
            optional("drill_max", Kind::Num, tr_const!("Larger round holes are milled, mm")),
            optional("tolerance", Kind::Num, tr_const!("Largest difference between hole and tool, mm")),
            optional("nibble_overlap", Kind::Num, tr_const!("Overlap of nibbling hits (0 … 0.9)")),
            optional("optimize", Kind::Bool, tr_const!("Shortest path between the hits of a tool")),
            optional("next_tool", Kind::Str, tr_const!("Holes without a tool of their size: none (milled, nibbled or left to the hand), smaller or bigger (the next drill or punch; not for threads)")),
            optional("next_limit", Kind::Num, tr_const!("Largest difference of the next tool from the hole, mm")),
            optional("tab_width", Kind::Num, tr_const!("Width of the holding tabs that keep the piece of a milled cutout in the sheet, mm; 0: none")),
            optional("one_tab_from", Kind::Num, tr_const!("Length from which an edge of a cutout gets one holding tab, mm")),
            optional("two_tabs_from", Kind::Num, tr_const!("Length from which an edge of a cutout gets two holding tabs, mm")),
            optional("three_tabs_from", Kind::Num, tr_const!("Length from which an edge of a cutout gets three holding tabs, mm")),
            optional("rework", Kind::Bool, tr_const!("A second program for each one that leaves holding tabs: it cuts only these tabs, once the pieces are broken out")),
            optional("rework_suffix", Kind::Str, tr_const!("What the name of that second program ends with (default: _rework)")),
            optional("by_hand", Kind::Str, tr_const!("Surfaces whose holes and cutouts are made by hand, unless an item says otherwise, separated by commas: mounting_plate, door, side_panel, rear_wall, roof, bottom, partition, swing_frame, barrier; empty: none")),
            optional("horizontal_from", Kind::Str, tr_const!("Side from which the holes of the horizontal mounting rails and cable ducts are counted: left, right or even (evenly spaced between both ends)")),
            optional("vertical_from", Kind::Str, tr_const!("Side from which the holes of the vertical mounting rails and cable ducts are counted: top, bottom or even (evenly spaced between both ends)")),
            optional("reset", Kind::Bool, tr_const!("Back to the default strategy first")),
        ],
        run: set_strategy,
    },
    CtxSpec {
        name: "nc_dxf_settings",
        help: tr_const!("Shows or changes how the NC data of the sheets is written as DXF and DWG: layers and their colours, limit diameter, circles of the threads and file name. Layer names may hold {face}, {diameter} and {thread}"),
        params: &[
            optional("outline_layer", Kind::Str, tr_const!("Layer of the outline of the sheet (placeholder {face})")),
            optional("outline_color", Kind::Int, tr_const!("Its colour (AutoCAD colour index, 1 to 255)")),
            optional("hole_layer", Kind::Str, tr_const!("Layer of the holes (placeholders {face}, {diameter})")),
            optional("hole_color", Kind::Int, tr_const!("Its colour (AutoCAD colour index, 1 to 255)")),
            optional("thread_layer", Kind::Str, tr_const!("Layer of the threads (placeholders {face}, {diameter}, {thread})")),
            optional("thread_color", Kind::Int, tr_const!("Its colour (AutoCAD colour index, 1 to 255)")),
            optional("stud_layer", Kind::Str, tr_const!("Layer of the weld studs (placeholders {face}, {diameter}, {thread})")),
            optional("stud_color", Kind::Int, tr_const!("Its colour (AutoCAD colour index, 1 to 255)")),
            optional("cutout_layer", Kind::Str, tr_const!("Layer of the cutouts (placeholder {face})")),
            optional("cutout_color", Kind::Int, tr_const!("Its colour (AutoCAD colour index, 1 to 255)")),
            optional("limit_diameter", Kind::Num, tr_const!("Round holes and cutouts up to this diameter are holes, larger ones cutouts, mm (0: each as it is defined)")),
            optional("thread_circle", Kind::Str, tr_const!("Circle of a tapped hole: both (tap drill as a hole, nominal diameter as a thread), core (only the tap drill) or nominal")),
            optional("file_name", Kind::Str, tr_const!("Name of the files without extension (placeholders {project}, {enclosure}, {face})")).no_file(),
            optional("reset", Kind::Bool, tr_const!("Back to the default settings first")),
        ],
        run: nc_dxf_settings,
    },
    CtxSpec {
        name: "machining_plan",
        help: tr_const!("Plans the machining of a face: operations (drilling, tapping, milling, punching, nibbling), tools, path, time and what the machine cannot make"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), param("face", Kind::Str, SHEET), optional("machine", Kind::Str, MACHINE)],
        run: |c, a| plan_json(c.project(), a, false),
    },
    CtxSpec {
        name: "cnc_program",
        help: tr_const!("Generates the CNC program of a face for its machine (ISO G-code, Heidenhain, punching code or CSV)"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("face", Kind::Str, SHEET),
            optional("machine", Kind::Str, MACHINE),
            optional("rework", Kind::Bool, tr_const!("The second program instead, which cuts only the holding tabs that the first one leaves")),
        ],
        run: |c, a| plan_json(c.project(), a, true),
    },
    CtxSpec {
        name: "add_copper_bar",
        help: tr_const!("Adds a bent and drilled copper bar (or replaces the one of the same name in the enclosure)"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("name", Kind::Str, tr_const!("Name of the bar, e.g. L1 -Q1")),
            param("segments", Kind::Str, tr_const!("Outer lengths of the straight segments, mm, e.g. 200, 150, 300")),
            optional("bends", Kind::Str, tr_const!("Bends between the segments: angle, e for edgewise, r<radius>, e.g. 90; -90 e; 45 r10")),
            optional("width", Kind::Num, tr_const!("Bar width, mm (default 20)")),
            optional("thickness", Kind::Num, tr_const!("Bar thickness, mm (default 5)")),
            optional("count", Kind::Int, tr_const!("Number of equal bars")),
            optional("holes", Kind::Str, tr_const!("Holes: segment:distance:diameter, a<mm> off the middle across the bar, s<mm> the length of a slot, e.g. 0:20:9; 2:30:13 a-25; 1:50:11 s30")),
            optional("end_holes", Kind::Num, tr_const!("Diameter of a hole at both ends (0: none)")),
        ],
        run: add_bar,
    },
    CtxSpec {
        name: "place_copper_bar",
        help: tr_const!("Places a copper bar in its enclosure: the start of the bar on a face or at a connection point of a device, the direction of its first segment and of its width"),
        params: &[
            param("id", Kind::Int, tr_const!("Bar id")),
            optional("face", Kind::Str, FACE),
            optional("x", Kind::Num, tr_const!("x of the start (the middle of the bar's end) on the face, mm")),
            optional("y", Kind::Num, tr_const!("y of the start on the face, mm")),
            optional("z", Kind::Num, tr_const!("Distance of the start from the face, mm (default: half the thickness, lying on the face)")),
            optional("to", Kind::Str, tr_const!("Start at a connection point of a device instead, on the device's face, joined to the device: tag:point, e.g. -Q1:2")),
            optional("along", Kind::Str, tr_const!("Direction of the first segment on the face: x, -x, y, -y, z (into the enclosure), -z or three numbers (default x)")),
            optional("across", Kind::Str, tr_const!("Direction across the width, towards the edge that positive holes and edgewise bends turn to (default: the one for which a bend up turns the bar into the enclosure, -y for a bar along x on the plate)")),
            optional("pitch", Kind::Str, tr_const!("Offset of each further bar of the count on the face: three numbers, mm (default: side by side across the bar, the busbar distance of the class rules apart, otherwise the bar's width; at most 16 bars are placed)")),
            optional("start_joint", Kind::Str, tr_const!("What the start of the bar is joined to: a device tag or another copper bar's name; its joint is not checked against it (default: the device of to)")),
            optional("end_joint", Kind::Str, tr_const!("What the end of the bar is joined to: a device tag or another copper bar's name")),
            optional("clear", Kind::Bool, tr_const!("Removes the place: the bar is only made")),
        ],
        run: |ctx, a| ctx.edit(|prj| place_bar(prj, a)),
    },
    CtxSpec {
        name: "remove_copper_bar",
        help: tr_const!("Removes a copper bar"),
        params: &[param("id", Kind::Int, tr_const!("Bar id"))],
        run: |ctx, a| {
            ctx.edit(|prj| {
                let id = a.int("id").unwrap_or(0) as u64;
                let bars = &mut prj.layout.manufacturing.bars;
                let i = bars.iter().position(|b| b.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No copper bar {}", id)))?;
                bars.remove(i);
                Ok(json!({ "removed": id }))
            })
        },
    },
    CtxSpec {
        name: "copper_bars",
        help: tr_const!("Lists the copper bars developed flat: length, bends in their order, holes, problems, and the cutting from stock lengths"),
        params: &[],
        run: |c, _| Ok(bars_json(c.project())),
    },
    CtxSpec {
        name: "copper_bar_rules",
        help: tr_const!("Shows or changes the rules of copper bars; lengths in mm"),
        params: &[
            optional("k_factor", Kind::Num, tr_const!("Position of the neutral fibre (0 … 1, 0: DIN 6935)")),
            optional("radius", Kind::Num, tr_const!("Inner radius as a multiple of the thickness")),
            optional("min_radius", Kind::Num, tr_const!("Smallest inner radius as a multiple of the thickness")),
            optional("min_flange", Kind::Num, tr_const!("Shortest straight length next to a bend")),
            optional("springback", Kind::Num, tr_const!("Springback in percent of the angle")),
            optional("stock_length", Kind::Num, tr_const!("Stock length of the bars")),
            optional("kerf", Kind::Num, tr_const!("Saw cut")),
            optional("end_distance", Kind::Num, tr_const!("End holes from the bar end as a multiple of the width")),
            optional("min_web", Kind::Num, tr_const!("Smallest web from a hole to the edges and between holes as a multiple of the thickness (at least 1 mm)")),
            optional("reset", Kind::Bool, tr_const!("Back to the default rules first")),
        ],
        run: bar_rules,
    },
    CtxSpec {
        name: "copper_bar_program",
        help: tr_const!("Generates the program of the busbar machine: cuts, punched holes and bends"),
        params: &[optional("enclosure", Kind::Str, ENCLOSURE), optional("machine", Kind::Str, tr_const!("Machine id (default: the busbar machine)"))],
        run: |c, a| bar_program(c.project(), a),
    },
    CtxSpec {
        name: "export_enclosure_configuration",
        help: tr_const!("Configuration of an enclosure for the configurator of the enclosure maker: system, size, components, accessories and machining"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| Ok(configurator::export(c.project(), enclosure(c.project(), a)?)),
    },
    CtxSpec {
        name: "import_enclosure_configuration",
        help: tr_const!("Takes over an enclosure configured in the configurator of the enclosure maker (JSON): system, size, components, accessories and cutouts"),
        params: &[param("text", Kind::Str, tr_const!("The configuration (JSON)")), optional("dry_run", Kind::Bool, tr_const!("Only shows what would change"))],
        run: import_configuration,
    },
    CtxSpec {
        name: "configure_enclosure",
        help: tr_const!("Finds the smallest standard size of an enclosure system that holds the layout and applies it"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), optional("system", Kind::Str, tr_const!("Enclosure system (default: the enclosure's)")), optional("dry_run", Kind::Bool, tr_const!("Only shows what would change"))],
        run: configure,
    },
    CtxSpec {
        name: "manufacturing_handoff",
        help: tr_const!("Hands the programs of an enclosure off to production as a job: manifest and programs of all its faces and copper bars"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), optional("date", Kind::Str, DATE), optional("dry_run", Kind::Bool, tr_const!("Only shows the package, no job is recorded"))],
        run: handoff_cmd,
    },
    CtxSpec {
        name: "wire_export_status",
        help: tr_const!("Shows which wires the wire machines got: how many are new or changed since, and the exported wires that were deleted or changed"),
        params: &[],
        run: |c, _| wire_status(c.project()),
    },
    CtxSpec {
        name: "mark_wires_exported",
        help: tr_const!("Records the wires of a processing list as given to the wire machine, so that the next list with scope=new holds only what is new or changed"),
        params: &[WIRES, HARNESSES, WIRES_IN, optional("date", Kind::Str, DATE)],
        run: |ctx, a| {
            ctx.edit(|prj| {
                let an = openecraft_analysis::checked_analysis(prj);
                let source = source_of(prj, a)?;
                let n = wire_record::mark(prj, &an, source, a.str("date").unwrap_or(""))?;
                Ok(json!({ "marked": n, "recorded": prj.layout.manufacturing.wire_exports.len() }))
            })
        },
    },
    CtxSpec {
        name: "forget_exported_wires",
        help: tr_const!("Takes the deleted and changed wires off the removal list, once the workshop has taken them out"),
        params: &[optional("all", Kind::Bool, tr_const!("Forgets the whole record instead: every wire is new again"))],
        run: |ctx, a| {
            ctx.edit(|prj| {
                let an = openecraft_analysis::checked_analysis(prj);
                let n = wire_record::forget(prj, &an, a.flag("all"))?;
                Ok(json!({ "forgotten": n, "recorded": prj.layout.manufacturing.wire_exports.len() }))
            })
        },
    },
    CtxSpec {
        name: "production_feedback",
        help: tr_const!("Takes over feedback of the production (CSV or JSON): job, program, operation, item, status, deviations, time, message"),
        params: &[param("text", Kind::Str, tr_const!("The feedback (CSV with header or JSON)"))],
        run: |ctx, a| {
            ctx.edit(|prj| {
                let n = feedback::import(prj, a.req("text"))?;
                Ok(json!({ "imported": n, "jobs": status_json(prj), "problems": feedback::problems(prj) }))
            })
        },
    },
    CtxSpec {
        name: "production_status",
        help: tr_const!("State of the jobs handed off to production: progress, failures, rework, programs changed since the hand-off"),
        params: &[],
        run: |c, _| {
            let prj = c.project();
            Ok(json!({ "jobs": status_json(prj), "problems": feedback::problems(prj), "changed": changed_json(prj) }))
        },
    },
    CtxSpec {
        name: "calibrate_machines",
        help: tr_const!("Calibrates the time estimate of the machines from the actual times of the production feedback"),
        params: &[optional("apply", Kind::Bool, tr_const!("Stores the calibrated factors"))],
        run: |ctx, a| {
            ctx.edit(|prj| {
                let v = feedback::calibrate(prj, a.flag("apply"));
                Ok(Value::Array(v.into_iter().map(|(id, old, new, n)| json!({ "machine": id, "factor": old, "calibrated": (new * 1000.0).round() / 1000.0, "programs": n })).collect()))
            })
        },
    },
];

fn enclosure(prj: &Project, a: &Args) -> Result<usize, String> {
    let name = a.req("enclosure");
    mf::enclosure_index(prj, name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure named {}", name)))
}

fn r1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

/// Problems for the project check: work the machines cannot do, copper bars, programs
/// changed after their hand-off, and the production feedback.
fn issues(prj: &Project) -> Vec<Issue> {
    let warn = |message: String| Issue::plain(Severity::Warning, message, None);
    let mut v: Vec<Issue> = Vec::new();
    let m = &prj.layout.manufacturing;
    for enc in 0..prj.layout.enclosures.len() {
        match handoff::programs(prj, enc) {
            Ok(list) => v.extend(list.into_iter().flat_map(|p| p.problems).map(|message| Issue::plain(Severity::Info, message, None))),
            Err(e) => v.push(warn(e)),
        }
    }
    let bar_problems: Vec<String> = if m.bars.is_empty() { bars::unsized_systems(prj, None) } else { bars::problems(prj) };
    v.extend(bar_problems.into_iter().map(warn));
    v.extend(handoff::changed(prj).into_iter().map(|(job, file)| warn(tr_fmt!("{} of job {} changed since the hand-off", file, job))));
    v.extend(feedback::problems(prj).into_iter().map(warn));
    v
}

fn machine_json(m: &Machine) -> Value {
    json!({
        "id": m.id,
        "name": m.name,
        "kind": m.kind.key(),
        "dialect": m.dialect.key(),
        "area": [m.area.0, m.area.1],
        "max_thickness": m.max_thickness,
        "tools": machines::tools_text(&m.tools),
        "exceptions": machines::exceptions_text(&m.exceptions),
        "template": m.template,
        "program_name": m.program_name,
        "rapid": m.rapid,
        "feed": m.feed,
        "hit_time": m.hit_time,
        "tool_change": m.tool_change,
        "time_factor": m.time_factor,
    })
}

fn machines_json(prj: &Project) -> Value {
    let m = &prj.layout.manufacturing;
    json!({
        "machines": machines::all(prj).iter().map(machine_json).collect::<Vec<_>>(),
        "sheet_machine": m.sheet_machine,
        "bar_machine": m.bar_machine,
        "faces": Face::ALL.iter().map(|f| (f.key().to_string(), Value::from(m.machine_of(*f)))).collect::<serde_json::Map<_, _>>(),
    })
}

fn set_machine(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = a.req("id").trim().to_string();
        if !crate::is_snake_case(&id) {
            return Err(tr_fmt!("Machine id {} is not snake_case", id));
        }
        if a.flag("remove") {
            let m = &prj.layout.manufacturing;
            // Without its changes a built-in machine is still there for the faces it makes.
            let built_in = machines::builtin().iter().any(|b| b.id == id);
            if !built_in && (m.sheet_machine == id || m.bar_machine == id || m.face_machines.values().any(|x| *x == id)) {
                return Err(tr_fmt!("Machine {} is in use", id));
            }
            let own = &mut prj.layout.manufacturing.machines;
            let i = own.iter().position(|m| m.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No machine {}", id)))?;
            own.remove(i);
            return Ok(machines_json(prj));
        }
        let mut m = machines::find(prj, &id).unwrap_or(Machine { id: id.clone(), name: id.clone(), ..Default::default() });
        if let Some(v) = a.str("name") {
            m.name = v.to_string();
        }
        if let Some(v) = a.str("kind") {
            m.kind = machines::MachineKind::from_key(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown machine kind {}", v)))?;
        }
        if let Some(v) = a.str("dialect") {
            m.dialect = machines::Dialect::from_key(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown program format {}", v)))?;
        }
        if let Some(v) = a.str("tools") {
            m.tools = machines::parse_tools(v)?;
        }
        if let Some(v) = a.str("exceptions") {
            m.exceptions = machines::parse_exceptions(v)?;
        }
        if let Some(v) = a.str("template") {
            m.template = v.to_string();
        }
        if let Some(v) = a.str("program_name") {
            m.program_name = v.trim().to_string();
        }
        if m.dialect == machines::Dialect::Template && m.template.trim().is_empty() {
            m.template = template::EXAMPLE.into();
        }
        machines::check_exceptions(&m)?;
        template::check(&m)?;
        program_names::check(&m)?;
        for (name, field) in [
            ("area_x", &mut m.area.0),
            ("area_y", &mut m.area.1),
            ("max_thickness", &mut m.max_thickness),
            ("rapid", &mut m.rapid),
            ("feed", &mut m.feed),
            ("hit_time", &mut m.hit_time),
            ("tool_change", &mut m.tool_change),
            ("time_factor", &mut m.time_factor),
        ] {
            if let Some(v) = num_in(a, name, 0.0, NO_MAX)? {
                *field = v;
            }
        }
        let own = &mut prj.layout.manufacturing.machines;
        match own.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = m.clone(),
            None => own.push(m.clone()),
        }
        Ok(machine_json(&m))
    })
}

fn import_machine(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let machine_file::Read { mut machine, unknown } = machine_file::read(a.req("text"))?;
    if let Some(id) = a.str("id").map(str::trim).filter(|s| !s.is_empty()) {
        machine.id = id.to_string();
    }
    if !crate::is_snake_case(&machine.id) {
        return Err(tr_fmt!("Machine id {} is not snake_case", machine.id));
    }
    let there = machines::find(ctx.project(), &machine.id);
    let replaced = there.as_ref().is_some_and(|m| *m != machine);
    if replaced && !a.flag("replace") {
        return Err(tr_fmt!("There is another machine {} already: replace it, or give the new one another id", machine.id));
    }
    if there.is_none() || replaced {
        ctx.edit(|prj| {
            let own = &mut prj.layout.manufacturing.machines;
            match own.iter_mut().find(|m| m.id == machine.id) {
                Some(m) => *m = machine.clone(),
                None => own.push(machine.clone()),
            }
            Ok(())
        })?;
    }
    let mut v = machine_json(&machine);
    v["replaced"] = replaced.into();
    v["unknown"] = unknown.into();
    Ok(v)
}

fn strategy_json(prj: &Project) -> Value {
    let m = &prj.layout.manufacturing;
    let s = &m.strategy;
    json!({
        "sheet_machine": m.sheet_machine,
        "bar_machine": m.bar_machine,
        "face_machines": m.face_machines,
        "cutouts": s.cutouts.key(),
        "tap": s.tap,
        "drill_max": s.drill_max,
        "tolerance": s.tolerance,
        "nibble_overlap": s.nibble_overlap,
        "optimize": s.optimize,
        "next_tool": s.next_tool.key(),
        "next_limit": s.next_limit,
        "tab_width": s.tab_width,
        "one_tab_from": s.tabs_from[0],
        "two_tabs_from": s.tabs_from[1],
        "three_tabs_from": s.tabs_from[2],
        "rework": s.rework,
        "rework_suffix": s.rework_suffix,
        "by_hand": s.by_hand.iter().map(|x| x.key()).collect::<Vec<_>>(),
        "horizontal_from": s.holes_from_x.key(false),
        "vertical_from": s.holes_from_y.key(true),
    })
}

fn set_strategy(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        for key in ["sheet_machine", "bar_machine"] {
            if let Some(id) = a.str(key) {
                machines::get(prj, id)?;
            }
        }
        let face = a.str("face").map(|k| Face::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face {}", k)))).transpose()?;
        if let Some(id) = a.str("machine").filter(|s| !s.is_empty()) {
            machines::get(prj, id)?;
        }
        let m = &mut prj.layout.manufacturing;
        if a.flag("reset") {
            m.strategy = Strategy::default();
        }
        if let Some(id) = a.str("sheet_machine") {
            m.sheet_machine = id.into();
        }
        if let Some(id) = a.str("bar_machine") {
            m.bar_machine = id.into();
        }
        if let Some(f) = face {
            match a.str("machine").filter(|s| !s.is_empty()) {
                Some(id) => {
                    m.face_machines.insert(f.key().into(), id.into());
                }
                None => {
                    m.face_machines.remove(f.key());
                }
            }
        }
        let s = &mut m.strategy;
        if let Some(v) = a.str("cutouts") {
            s.cutouts = Method::from_key(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown method {}", v)))?;
        }
        if a.value("tap").is_some() {
            s.tap = a.flag("tap");
        }
        if a.value("optimize").is_some() {
            s.optimize = a.flag("optimize");
        }
        if let Some(v) = a.str("next_tool") {
            s.next_tool = NextTool::from_key(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown rule {}: none, smaller or bigger", v)))?;
        }
        if let Some(v) = num_in(a, "next_limit", 0.0, 5.0)? {
            s.next_limit = v;
        }
        // Thinner than 0.5 mm a tab holds nothing.
        let thinnest = if a.num("tab_width") == Some(0.0) { 0.0 } else { 0.5 };
        if let Some(v) = num_in(a, "tab_width", thinnest, 20.0)? {
            s.tab_width = v;
        }
        for (key, from) in ["one_tab_from", "two_tabs_from", "three_tabs_from"].into_iter().zip(&mut s.tabs_from) {
            if let Some(v) = num_in(a, key, 0.0, NO_MAX)? {
                *from = v;
            }
        }
        if !s.tabs_from.is_sorted() {
            return Err(tr("The lengths for one, two and three holding tabs must not fall").to_string());
        }
        if a.value("rework").is_some() {
            s.rework = a.flag("rework");
        }
        if let Some(v) = a.str("rework_suffix").map(str::trim) {
            program_names::check_suffix(v)?;
            s.rework_suffix = v.into();
        }
        if let Some(v) = num_in(a, "drill_max", 0.0, NO_MAX)? {
            s.drill_max = v;
        }
        if let Some(v) = num_in(a, "tolerance", 0.0, 5.0)? {
            s.tolerance = v;
        }
        if let Some(v) = num_in(a, "nibble_overlap", 0.0, 0.9)? {
            s.nibble_overlap = v;
        }
        if let Some(v) = a.str("by_hand") {
            let keys = v.split(',').map(str::trim).filter(|k| !k.is_empty());
            s.by_hand = keys.map(|k| Surface::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown surface {}", k)))).collect::<Result<_, _>>()?;
        }
        for (key, vertical, from) in [("horizontal_from", false, &mut s.holes_from_x), ("vertical_from", true, &mut s.holes_from_y)] {
            if let Some(v) = a.str(key) {
                *from = HolesFrom::from_key(v, vertical).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown side {}", v)))?;
            }
        }
        Ok(strategy_json(prj))
    })
}

/// A text argument that is not empty.
fn given<'a>(a: &'a Args, name: &str) -> Option<&'a str> {
    a.str(name).map(str::trim).filter(|s| !s.is_empty())
}

/// The enclosure and the sheet of an export of the NC data.
fn nc_sheet(prj: &Project, a: &Args) -> Result<(usize, panel::Sheet), String> {
    let enc = nc_files::enclosure(prj, a.str("enclosure"))?;
    let key = a.str("face").unwrap_or("plate");
    let sheet = production::sheet_from_key(&prj.layout.enclosures[enc], key).ok_or_else(|| tr_fmt!("Unknown face {}", key))?;
    Ok((enc, sheet))
}

fn nc_dxf_settings(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let mut s = if a.flag("reset") { NcDxf::default() } else { prj.layout.manufacturing.nc_dxf.clone() };
        for ((key, _, _), layer) in nc_dxf::LAYERS.iter().zip(nc_dxf::layers_mut(&mut s)) {
            if let Some(name) = a.str(&format!("{key}_layer")) {
                layer.name = name.trim().into();
            }
            if let Some(color) = int_in(a, &format!("{key}_color"), 1, 255)? {
                layer.color = color as u8;
            }
        }
        if let Some(v) = num_in(a, "limit_diameter", 0.0, NO_MAX)? {
            s.limit_diameter = v;
        }
        if let Some(v) = a.str("thread_circle") {
            s.thread_circle = ThreadCircle::from_key(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown circle {}: both, core or nominal", v)))?;
        }
        if let Some(v) = a.str("file_name") {
            s.file_name = v.trim().into();
        }
        nc_dxf::check(&s)?;
        let mut v = json!({ "limit_diameter": s.limit_diameter, "thread_circle": s.thread_circle.key(), "file_name": s.file_name });
        for ((key, _, _), layer) in nc_dxf::LAYERS.iter().zip(nc_dxf::layers_of(&s)) {
            v[format!("{key}_layer")] = layer.name.clone().into();
            v[format!("{key}_color")] = layer.color.into();
        }
        prj.layout.manufacturing.nc_dxf = s;
        Ok(v)
    })
}

fn plan_json(prj: &Project, a: &Args, with_program: bool) -> Result<Value, String> {
    let enc = enclosure(prj, a)?;
    let key = a.req("face");
    let sheet = production::sheet_from_key(&prj.layout.enclosures[enc], key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face {}", key)))?;
    let id = a.str("machine").unwrap_or(prj.layout.manufacturing.machine_of(sheet.face)).to_string();
    let m = machines::get(prj, &id)?;
    if with_program {
        template::check(&m)?;
        program_names::check(&m)?;
    }
    let mut plan = strategy::plan(prj, enc, sheet, &m, &prj.layout.manufacturing.strategy);
    if with_program && a.flag("rework") {
        let rework = plan.rework(prj, &m)?.ok_or_else(|| tr("The program of this sheet leaves no holding tabs").to_string())?;
        // What is wrong with the sheet on this machine holds for both programs.
        let problems = [plan.problems.as_slice(), rework.problems.as_slice()].concat();
        plan = strategy::Plan { problems, ..rework };
    }
    let mut counts = serde_json::Map::new();
    for o in &plan.ops {
        let n = counts.get(o.kind.key()).and_then(Value::as_u64).unwrap_or(0) + 1;
        counts.insert(o.kind.key().into(), n.into());
    }
    let mut tools: Vec<String> = Vec::new();
    for o in &plan.ops {
        if let Some(t) = o.tool.and_then(|n| m.tool_by_number(n)) {
            let name = format!("T{} {}", t.number, t.name());
            if !tools.contains(&name) {
                tools.push(name);
            }
        }
    }
    let mut v = json!({
        "enclosure": plan.enclosure,
        "face": sheet.key(&prj.layout.enclosures[enc]),
        "machine": m.id,
        "sheet": [plan.width, plan.height, plan.thickness],
        "operations": plan.ops.len(),
        "by_kind": counts,
        "tools": tools,
        "tool_changes": plan.tool_changes,
        "travel_mm": r1(plan.travel),
        "milled_mm": r1(plan.milled),
        "time_s": plan.time.round(),
        "time": strategy::duration(plan.time),
        "problems": plan.problems,
        "other_size": plan.other_size,
        "tabs": plan.tabs(),
        "assumed": plan.assumed,
        "left_out": plan.left_out,
    });
    if plan.is_rework() {
        v["rework"] = true.into();
        v["warning"] = tr(strategy::REWORK_WARNING).into();
    }
    if with_program {
        v["file"] = post::file_name(&plan, &m).into();
        v["content"] = post::program(&plan, &m).into();
    } else {
        v["steps"] = plan
            .ops
            .iter()
            .map(|o| json!({ "seq": o.seq, "item": o.item, "operation": o.kind.key(), "tool": o.tool, "x": r1(o.pos.x), "y": r1(plan.height - o.pos.y) }))
            .collect::<Vec<_>>()
            .into();
    }
    Ok(v)
}

fn add_bar(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| add_bar_in(prj, a))
}

fn add_bar_in(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let enc = enclosure(prj, a)?;
    let mut b = CopperBar {
        enclosure: prj.layout.enclosures[enc].name.clone(),
        name: a.req("name").trim().to_string(),
        width: num_in(a, "width", 1.0, NO_MAX)?.unwrap_or(20.0),
        thickness: num_in(a, "thickness", 0.5, NO_MAX)?.unwrap_or(5.0),
        count: int_in(a, "count", 1, u32::MAX.into())?.unwrap_or(1) as u32,
        segments: bars::parse_segments(a.req("segments"))?,
        bends: bars::parse_bends(a.str("bends").unwrap_or(""))?,
        holes: bars::parse_holes(a.str("holes").unwrap_or(""))?,
        end_holes: num_in(a, "end_holes", 0.0, NO_MAX)?.unwrap_or(0.0),
        ..Default::default()
    };
    if b.segments.is_empty() {
        return Err(tr("A copper bar needs at least one segment").to_string());
    }
    if b.bends.len() + 1 != b.segments.len() {
        return Err(tr_fmt!("{} segments need {} bends", b.segments.len(), b.segments.len() - 1));
    }
    let existing = prj.layout.manufacturing.bars.iter().position(|x| x.enclosure == b.enclosure && x.name == b.name);
    b.id = match existing {
        Some(i) => prj.layout.manufacturing.bars[i].id,
        None => prj.new_id(),
    };
    // A bar made anew stays where it was placed.
    b.place = existing.and_then(|i| prj.layout.manufacturing.bars[i].place.clone());
    let out = bar_json(prj, &b);
    match existing {
        Some(i) => prj.layout.manufacturing.bars[i] = b,
        None => prj.layout.manufacturing.bars.push(b),
    }
    Ok(out)
}

/// A direction (or offset) on the command line: `x`, `-y`, `z`, … or three numbers.
fn direction(s: &str, zero: bool) -> Result<[f32; 3], String> {
    let t = s.trim().to_ascii_lowercase();
    let (sign, axis) = match t.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, t.strip_prefix('+').unwrap_or(&t)),
    };
    if let Some(k) = ["x", "y", "z"].iter().position(|n| *n == axis) {
        let mut v = [0.0; 3];
        v[k] = sign;
        return Ok(v);
    }
    let v: Vec<f32> = t.split(',').map(|c| c.trim().parse::<f32>()).collect::<Result<_, _>>().map_err(|_| tr_fmt!("Not a direction: {}", s))?;
    match v.as_slice() {
        [x, y, z] if [x, y, z].iter().all(|c| c.is_finite()) && (zero || x * x + y * y + z * z > 1e-6) => Ok([*x, *y, *z]),
        _ => Err(tr_fmt!("Not a direction: {}", s)),
    }
}

fn place_bar(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("id").unwrap_or(0) as u64;
    let bi = prj.layout.manufacturing.bars.iter().position(|b| b.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No copper bar {}", id)))?;
    if a.flag("clear") {
        prj.layout.manufacturing.bars[bi].place = None;
        return Ok(bar_json(prj, &prj.layout.manufacturing.bars[bi]));
    }
    let bar = &prj.layout.manufacturing.bars[bi];
    let e = &prj.layout.enclosures[mf::enclosure_index(prj, &bar.enclosure).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure named {}", bar.enclosure)))?];
    let along = direction(a.str("along").unwrap_or("x"), false)?;
    let pitch = a.str("pitch").map(|s| direction(s, true)).transpose()?;
    if bar.count > 1 && pitch.is_some_and(|p| p.iter().all(|c| c.abs() < 1e-3)) {
        return Err(tr("The bars of a count need a pitch").to_string());
    }
    let mut start_joint = String::new();
    let (face, at) = match a.str("to") {
        // Snapped to a connection point of a device: on the device's face, joined to it.
        Some(to) => {
            let (tag, pin) = to.rsplit_once(':').ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {}", to)))?;
            start_joint = tag.trim().to_string();
            e.items
                .iter()
                .filter(|i| i.kind == panel::ItemKind::Device && i.tag == tag.trim())
                .find_map(|it| panel::device_points(prj, it).into_iter().find(|q| q.pin == pin.trim()).map(|q| (it.face, q.pos)))
                .ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {}", to)))?
        }
        None => {
            let face = match a.str("face") {
                Some(f) => e.face_from_key(f).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face: {}", f)))?,
                None => Face::Plate,
            };
            let (Some(x), Some(y)) = (num_in(a, "x", f32::MIN, NO_MAX)?, num_in(a, "y", f32::MIN, NO_MAX)?) else { return Err(tr("Give x and y or a connection point (to)").to_string()) };
            let z = num_in(a, "z", 0.0, NO_MAX)?.unwrap_or(bar.thickness / 2.0);
            (face, [x, y, z])
        }
    };
    let across = match a.str("across") {
        Some(s) => direction(s, false)?,
        None => panel::copper::default_across(e, face, along),
    };
    let unit = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if (along[0] * across[0] + along[1] * across[1] + along[2] * across[2]).abs() > 0.01 * unit(along) * unit(across) {
        return Err(tr("Along and across must be at right angles").to_string());
    }
    let pitch = pitch.unwrap_or_else(|| panel::copper::default_pitch(&prj.layout.checks, bar, across));
    let joint = |k: &str, or: String| a.str(k).map_or(or, |s| s.trim().to_string());
    let (start_joint, end_joint) = (joint("start_joint", start_joint), joint("end_joint", String::new()));
    let bar = &mut prj.layout.manufacturing.bars[bi];
    bar.place = Some(BarPlace { face, at, along, across, pitch, start_joint: start_joint.into(), end_joint: end_joint.into() });
    Ok(bar_json(prj, &prj.layout.manufacturing.bars[bi]))
}

fn bar_json(prj: &Project, b: &CopperBar) -> Value {
    let f = b.flat(&prj.layout.manufacturing.bar_rules);
    let place = b.place.as_ref().map(|pl| {
        let face = mf::enclosure_index(prj, &b.enclosure).map_or_else(|| pl.face.key().to_string(), |i| prj.layout.enclosures[i].face_key(pl.face));
        json!({ "face": face, "at": pl.at, "along": pl.along, "across": pl.across, "pitch": pl.pitch, "start_joint": pl.start_joint, "end_joint": pl.end_joint })
    });
    json!({
        "id": b.id,
        "enclosure": b.enclosure,
        "name": b.name,
        "profile": format!("{}x{}", mf::num(b.width), mf::num(b.thickness)),
        "count": b.count,
        "length": r1(f.length),
        "bends": f.sequence.iter().map(|&i| {
            let x = &f.bends[i];
            json!({ "bend": x.index + 1, "at": r1(x.at), "angle": x.angle, "set_angle": r1(x.set_angle), "radius": r1(x.radius), "edgewise": x.edgewise })
        }).collect::<Vec<_>>(),
        "holes": f.holes.iter().map(|h| json!({ "at": r1(h.at), "across": r1(h.across), "diameter": h.diameter, "slot": r1(h.slot) })).collect::<Vec<_>>(),
        "problems": f.problems,
        "place": place,
    })
}

fn bars_json(prj: &Project) -> Value {
    let m = &prj.layout.manufacturing;
    let pieces = bars::pieces(prj);
    let (stock, too_long) = bars::cutting(&pieces, &m.bar_rules);
    json!({
        "bars": m.bars.iter().map(|b| bar_json(prj, b)).collect::<Vec<_>>(),
        "stock_bars": stock.iter().map(|s| json!({
            "profile": format!("{}x{}", mf::num(s.width), mf::num(s.thickness)),
            "pieces": s.pieces.iter().map(|p| json!({ "bar": p.label, "length": r1(p.length) })).collect::<Vec<_>>(),
            "rest": r1(s.rest),
        })).collect::<Vec<_>>(),
        "too_long": too_long.iter().map(|p| p.label.clone()).collect::<Vec<_>>(),
        "unknown_profile": pieces.iter().filter(|p| !p.sized()).map(|p| p.label.clone()).collect::<Vec<_>>(),
    })
}

fn bar_rules(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| bar_rules_in(prj, a))
}

fn bar_rules_in(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let r = &mut prj.layout.manufacturing.bar_rules;
    if a.flag("reset") {
        *r = BarRules::default();
    }
    for (name, field) in [
        ("k_factor", &mut r.k_factor),
        ("radius", &mut r.radius),
        ("min_radius", &mut r.min_radius),
        ("min_flange", &mut r.min_flange),
        ("springback", &mut r.springback),
        ("stock_length", &mut r.stock_length),
        ("kerf", &mut r.kerf),
        ("end_distance", &mut r.end_distance),
        ("min_web", &mut r.min_web),
    ] {
        if let Some(v) = num_in(a, name, 0.0, NO_MAX)? {
            *field = v;
        }
    }
    r.k_factor = r.k_factor.min(1.0);
    Ok(json!({
        "k_factor": r.k_factor, "radius": r.radius, "min_radius": r.min_radius, "min_flange": r.min_flange,
        "springback": r.springback, "stock_length": r.stock_length, "kerf": r.kerf, "end_distance": r.end_distance, "min_web": r.min_web,
    }))
}

fn bar_program(prj: &Project, a: &Args) -> Result<Value, String> {
    let id = a.str("machine").unwrap_or(&prj.layout.manufacturing.bar_machine).to_string();
    let m = machines::get(prj, &id)?;
    let enc = a.str("enclosure").filter(|s| !s.is_empty());
    program_names::check(&m)?;
    let (stem, renamed) = match enc {
        Some(name) => {
            let i = mf::enclosure_index(prj, name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure named {}", name)))?;
            program_names::name(prj, i, None, &m)
        }
        None => (format!("{}_bars", mf::file_stem(&prj.info.name)), None),
    };
    let (content, mut problems) = bars::program(prj, &m, enc);
    problems.extend(renamed);
    let file = format!("{stem}.{}", m.dialect.extension());
    Ok(json!({ "machine": m.id, "file": file, "problems": problems, "content": content }))
}

fn import_configuration(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let dry = a.flag("dry_run");
        let mut work = prj.clone();
        let r = configurator::import(&mut work, a.req("text"))?;
        if !dry {
            *prj = work;
        }
        Ok(json!({ "enclosure": r.enclosure, "created": r.created, "accessories": r.accessories, "cutouts": r.cutouts, "skipped": r.skipped, "dry_run": dry }))
    })
}

fn configure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let enc = enclosure(prj, a)?;
        let e = &prj.layout.enclosures[enc];
        let system = a.str("system").filter(|s| !s.is_empty()).unwrap_or(&e.build.system).to_string();
        if system.is_empty() {
            return Err(tr_fmt!("{} has no enclosure system; give one", e.name));
        }
        if panel::SYSTEMS.iter().all(|s| s.id() != system) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown enclosure system: {}", system)));
        }
        let need = configurator::needed(e);
        let size = configurator::suggest(e, &system).ok_or_else(|| tr_fmt!("No standard size of {} holds the layout of {}", system, e.name))?;
        let before = [e.width, e.height, e.depth];
        if !a.flag("dry_run") {
            let e = &mut prj.layout.enclosures[enc];
            panel::apply_system(e, &system, Some(size));
            panel::apply_anchors(e);
        }
        let e = &prj.layout.enclosures[enc];
        Ok(json!({ "enclosure": e.name, "system": system, "needed": [r1(need.0), r1(need.1), r1(need.2)], "before": before, "size": [size.0, size.1, size.2], "part": e.part, "dry_run": a.flag("dry_run") }))
    })
}

fn handoff_cmd(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let enc = enclosure(prj, a)?;
        if a.flag("dry_run") {
            let list = handoff::programs(prj, enc)?;
            return Ok(handoff::package(prj, None, &list));
        }
        let (job, list) = handoff::release(prj, enc, a.str("date").unwrap_or(""))?;
        Ok(handoff::package(prj, Some(&job), &list))
    })
}

fn wire_status(prj: &Project) -> Result<Value, String> {
    let an = openecraft_analysis::checked_analysis(prj);
    let s = wire_record::status(prj, &an)?;
    let removals: Vec<Value> = s.removals.iter().map(|(w, why)| json!({ "reason": why.key(), "wire": w.number, "cable": w.was_cable, "core": w.was_core, "from": w.was_from, "to": w.was_to, "cut_length_mm": w.cut_length, "exported": w.date, "id": w.id })).collect();
    Ok(json!({ "new": s.new, "changed": s.changed, "exported": s.exported, "without_length": s.without_length, "removals": removals }))
}

fn status_json(prj: &Project) -> Vec<Value> {
    feedback::status(prj)
        .into_iter()
        .map(|s| json!({ "job": s.job, "enclosure": s.enclosure, "state": s.title(), "programs": s.programs, "done": s.done, "failed": s.failed, "rework": s.rework, "progress": r1(s.progress()) }))
        .collect()
}

fn changed_json(prj: &Project) -> Vec<Value> {
    handoff::changed(prj).into_iter().map(|(job, file)| json!({ "job": job, "program": file })).collect()
}

fn operations_report(prj: &Project) -> Result<Table, String> {
    let mut t = Table::new([tr_const!("Enclosure"), tr_const!("Face"), tr_const!("Machine"), tr_const!("Operations"), tr_const!("Tools"), tr_const!("Time"), tr_const!("Problems")]);
    for enc in 0..prj.layout.enclosures.len() {
        for p in handoff::programs(prj, enc)? {
            let face = p.face.map(|face| panel::Sheet { face, leaf: p.leaf }.title(&prj.layout.enclosures[enc])).unwrap_or_else(|| tr("Copper bars").into());
            let face = if p.rework { tr_fmt!("{} (holding tabs)", face) } else { face };
            let template = p.face.is_some() && machines::find(prj, &p.machine).is_some_and(|m| m.dialect == machines::Dialect::Template);
            // The lines of a template do not tell what changes the tool.
            let tools = if template { p.tool_changes } else { p.content.lines().filter(|l| l.starts_with('T') || l.contains("TOOL CALL")).count() };
            t.push(vec![prj.layout.enclosures[enc].name.clone(), face, p.machine, p.operations.to_string(), tools.to_string(), strategy::duration(p.time), p.problems.join("; ")], None);
        }
    }
    Ok(t)
}

fn cutting_report(prj: &Project) -> Table {
    let m = &prj.layout.manufacturing;
    let mut t = Table::new([tr_const!("Profile"), tr_const!("Stock bar"), tr_const!("Pieces"), tr_const!("Used (mm)"), tr_const!("Rest (mm)")]);
    let pieces = bars::pieces(prj);
    let (stock, too_long) = bars::cutting(&pieces, &m.bar_rules);
    for (i, s) in stock.iter().enumerate() {
        let used: f32 = s.pieces.iter().map(|p| p.length).sum();
        let list = s.pieces.iter().map(|p| format!("{} ({})", p.label, mf::num(r1(p.length)))).collect::<Vec<_>>().join(", ");
        t.push(vec![format!("{}x{}", mf::num(s.width), mf::num(s.thickness)), (i + 1).to_string(), list, mf::num(r1(used)), mf::num(r1(s.rest))], None);
    }
    for p in too_long {
        t.push(vec![format!("{}x{}", mf::num(p.width), mf::num(p.thickness)), tr("too long").to_string(), p.label, mf::num(r1(p.length)), String::new()], None);
    }
    for p in pieces.iter().filter(|p| !p.sized()) {
        t.push(vec![tr("Unknown").to_string(), String::new(), format!("{} ({})", p.label, mf::num(r1(p.length))), String::new(), String::new()], None);
    }
    t
}

fn status_report(prj: &Project) -> Table {
    let mut t = Table::new([tr_const!("Job"), tr_const!("Enclosure"), tr_const!("State"), tr_const!("Programs"), tr_const!("Done"), tr_const!("Failed"), tr_const!("Rework"), tr_const!("Progress (%)")]);
    for s in feedback::status(prj) {
        t.push(vec![s.job.clone(), s.enclosure.clone(), s.title().to_string(), s.programs.to_string(), s.done.to_string(), s.failed.to_string(), s.rework.to_string(), mf::num(r1(s.progress()))], None);
    }
    t
}

#[cfg(test)]
mod tests;
