//! Report block and scheme commands: report pages generated per strip, plug, cable or
//! device, named report forms (filter, sort order, grouping) and the output of report
//! pages into other projects.

use crate::params::{optional, param, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry, ReportList};
use super::common::{report_named, section_id};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::analysis::Analysis;
use openecraft_core::forms::{self, ReportDef, ReportForm, ReportScheme};
use openecraft_core::model::standards::scheme_key;
use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::report_blocks::{self, BlockLevel, BlockNumbering, ReportBlock};
use openecraft_core::structure::Aspect;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};

/// The reports of the enabled plugins of a host, kept current by `Plugins`.
pub type Reports = Arc<RwLock<ReportList>>;

/// The reports of the host now; the lock is not held while a plugin is asked for its reports.
fn current(reports: &Reports) -> ReportList {
    reports.read().map(|r| r.clone()).unwrap_or_default()
}

pub struct ReportBlocks {
    reports: Reports,
}

impl ReportBlocks {
    pub fn new(reports: Reports) -> ReportBlocks {
        ReportBlocks { reports }
    }
}

impl Plugin for ReportBlocks {
    fn info(&self) -> Info {
        info("report_blocks", tr_const!("Report blocks"), tr_const!("Report blocks and report schemes"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)?;
        // These know the reports of every plugin, also those a plugin offers for the project.
        let r = self.reports.clone();
        reg.command_ctx(
            "list_report_blocks",
            tr_const!("Lists the report blocks with their report, scheme, groups and generated pages, whether they are frozen and whether they are out of date"),
            vec![],
            move |c, _| Ok(list_report_blocks(c.project(), &current(&r))),
        );
        let r = self.reports.clone();
        reg.command_ctx(
            "list_report_tree",
            tr_const!("Lists the report blocks as a tree by structure level (function, then location) with their pages and whether they are out of date; pages with fixed content (output from another project or of a frozen block) are marked frozen"),
            vec![LEVEL_FUNCTION, LEVEL_LOCATION],
            move |c, a| Ok(list_report_tree(c.project(), a, &current(&r))),
        );
        let r = self.reports.clone();
        reg.command_ctx(
            "set_report_block",
            tr_const!("Creates or changes a report block (report pages generated together, e.g. one terminal diagram per strip)"),
            vec![
                param("name", Kind::Str, tr_const!("Name of the block")),
                optional("kind", Kind::Str, tr_const!("Report, e.g. terminal_diagram, terminal_lineup, cable_connections (required for a new block)")),
                optional("scheme", Kind::Str, tr_const!("Report scheme; empty: the form of the report")),
                optional("per_group", Kind::Bool, tr_const!("New pages for every value of the group column (default true)")),
                optional("empty_page", Kind::Bool, tr_const!("With pages for every group: one page without rows while no group has any (default false)")),
                optional("groups", Kind::Str, tr_const!("Groups to generate, wildcards allowed (-X*, -W1); empty: all")),
                optional("group_rows", Kind::Int, tr_const!("Several groups on one page (per_group false): a group starts on a page only where at least this many of its rows, or all of them, fit; 0: the rows run on whatever their group")),
                optional("function", Kind::Str, tr_const!("Function (=) of the generated pages")),
                optional("location", Kind::Str, tr_const!("Location (+) of the generated pages")),
                optional("section", Kind::Str, tr_const!("Section of the generated pages (list_sections); empty: the section of the block's first page")),
                optional("description", Kind::Str, tr_const!("Description of the generated pages; {report}, {group}, {from}, {to}, {page}, {pages} and column names in braces are replaced; empty: the title of the report with the group")),
                optional("own_structure", Kind::Bool, tr_const!("The pages of a group take the function and location of its device tag instead of those of the block")),
                optional("numbering", Kind::Object, tr_const!("Numbers the pages with every generation: offset (from the page before the block, 1: the next number), round (the next multiple of this number), every_group (offset and rounding for every group), subpages (further pages of a group as 20.1, 20.2); on false: the pages keep their names")),
                optional("condition", Kind::Str, tr_const!("Format of the project that says whether the block applies, e.g. project.name = \"Line 1\"; a block that does not apply has no pages; empty: it applies")),
                optional("frozen", Kind::Bool, tr_const!("The block is not generated again and its pages keep the content they show now; false: they follow the report again")),
            ],
            move |c, a| set_report_block(c, a, &current(&r)),
        );
        let r = self.reports.clone();
        reg.command_ctx(
            "generate_report_blocks",
            tr_const!("Generates the pages of the report blocks again: pages that still fit stay as they are, others are added or removed; frozen blocks are left alone"),
            vec![
                optional("name", Kind::Str, tr_const!("Only this block")),
                optional("kind", Kind::Str, tr_const!("Only the blocks of this report, e.g. terminal_diagram")),
                optional("out_of_date", Kind::Bool, tr_const!("Only the blocks that are out of date, without those that have a locked or protected page (named in the answer); as the last step of a batch it brings the reports up to date with it")),
            ],
            move |c, a| generate_report_blocks(c, a, &current(&r)),
        );
        let r = self.reports.clone();
        reg.command_ctx(
            "set_report_scheme",
            tr_const!("Creates or replaces a report scheme"),
            vec![
                param("name", Kind::Str, tr_const!("Name of the scheme")),
                param("kind", Kind::Str, tr_const!("Report the scheme belongs to")),
                param("form", Kind::Object, tr_const!("Form: title, columns, rows, filters [{column, op, value, negated, inactive}], sort [{column, descending}], group, blank_repeats, widths, text_size, graphic (terminal and cable diagrams as drawings), totals [columns], hide_sums, shade_rows, new_page [columns], headings [columns], subtotals, carry, align {column: Left, Center or Right}")),
            ],
            move |c, a| set_report_scheme(c, a, &current(&r)),
        );
        let r = self.reports.clone();
        reg.command_ctx(
            "set_report_form",
            tr_const!("Sets the standard form of a report, which its pages and blocks without a scheme use"),
            vec![
                param("kind", Kind::Str, tr_const!("Report the form belongs to")),
                optional("form", Kind::Object, tr_const!("The whole form as set_report_scheme takes it, with layout for a drawn one; without it the report gets its built-in form again")),
            ],
            move |c, a| set_report_form(c, a, &current(&r)),
        );
        Ok(())
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "set_report_page",
        help: tr_const!("Sets how a report page shows its rows: the groups (boards, strips …), hidden columns, the aspects of the device tags, the tree, the graphical form and its colours"),
        params: &[
            super::common::PAGE,
            optional("groups", Kind::Str, tr_const!("Only these groups of the first column (e.g. +UV1 or -X*, several separated by commas); empty: all")),
            optional("hidden_columns", Kind::Str, tr_const!("Columns not shown, comma separated (their headers); empty: all shown")),
            optional("tag_parts", Kind::Str, tr_const!("Aspects of the device tags shown, comma separated (assignment, function, installation, location, other, product or ==, =, ++, +, #, -); all: the full tags")),
            optional("tree", Kind::Bool, tr_const!("The report's tree (e.g. the devices below the residual current device they are fed from) instead of a plain table")),
            optional("graphic", Kind::Str, tr_const!("graphic, table or auto (as the report form says)")),
            optional("colors", Kind::Bool, tr_const!("The graphic draws the conductors in the colours of IEC 60445; without, black as printed")),
            optional("direct", Kind::Bool, tr_const!("Terminal diagram: only the devices wired directly to each terminal, with cable and core (the default); false: every device of its potential")),
            optional("jumper_numbers", Kind::Bool, tr_const!("Graphical terminal diagram: the numbers of the jumpers (shown by default)")),
            optional("per_group", Kind::Bool, tr_const!("Page of a report block: every group (board, strip …) on pages of its own, or all together")),
            optional("follow", Kind::Bool, tr_const!("Page of a report block: pages added and removed with the rows after every change")),
        ],
        run: |c, a| c.edit(|prj| set_report_page(prj, a)),
    },
    CtxSpec {
        name: "continue_report_page",
        help: tr_const!("Continues a report page on following pages added and removed with its rows (it becomes a report block that follows the project)"),
        params: &[
            super::common::PAGE,
            optional("per_group", Kind::Bool, tr_const!("Every group (board, strip …) on pages of its own")),
        ],
        run: |c, a| c.edit(|prj| continue_report_page(prj, a)),
    },
    CtxSpec {
        name: "list_report_schemes",
        help: tr_const!("Lists the report schemes (named report forms) with their settings"),
        params: &[],
        run: |c, a| list_report_schemes(c.project(), a),
    },
    CtxSpec {
        name: "remove_report_block",
        help: tr_const!("Removes a report block; the pages it generated stay"),
        params: &[param("name", Kind::Str, tr_const!("Name of the block"))],
        run: remove_report_block,
    },
    CtxSpec {
        name: "detach_report_pages",
        help: tr_const!("Detaches the pages of a frozen report block: they become pages of their own that keep their content, and the block has none until it is unfrozen and generated"),
        params: &[param("name", Kind::Str, tr_const!("Name of the block"))],
        run: detach_report_pages,
    },
    CtxSpec {
        name: "update_report_level",
        help: tr_const!("Generates the pages of the report blocks at and below a structure level again; the other blocks and fixed pages stay as they are"),
        params: &[LEVEL_FUNCTION, LEVEL_LOCATION],
        run: |c, a| {
            let level = block_level(a);
            c.edit(|prj| update_report_level(prj, &level))
        },
    },
    CtxSpec {
        name: "delete_report_level",
        help: tr_const!("Deletes the report blocks at and below a structure level with the pages they generated; fixed pages output from another project stay"),
        params: &[LEVEL_FUNCTION, LEVEL_LOCATION],
        run: |c, a| {
            let level = block_level(a);
            c.edit(|prj| delete_report_level(prj, &level))
        },
    },
    CtxSpec {
        name: "move_report_column",
        help: tr_const!("Moves a shown column of a report form before another shown column; hidden columns stay hidden"),
        params: &[
            param("kind", Kind::Str, tr_const!("Built-in report, e.g. device_list")),
            optional("scheme", Kind::Str, tr_const!("Name of the report scheme (empty: the standard form of the report)")),
            param("column", Kind::Str, tr_const!("Column to move (its header)")),
            optional("before", Kind::Str, tr_const!("Column to put it before; without it: at the end")),
        ],
        run: move_report_column,
    },
    CtxSpec {
        name: "run_report_definition",
        help: tr_const!("Runs a report definition without storing it: the objects of one kind that a filter keeps, sorted, with a column per format"),
        params: &[param("definition", Kind::Str, tr_const!("The definition as JSON: root (page, device, function, cable, part, net, plc_channel, hose, tubing, pct_loop, marker, connection, terminal, plug_pin, connection_point, cable_core, route, bundle, field_cable, bonding, terminal_strip, strip_element, safety, rule_check, inspection_circuit, inspection_source, inspection_item, load, power_supply_load or assembly), filter, each, sorts (format, descending) and columns (header, format, width, optional, aggregate, tags, device_links), groups, total"))],
        run: |c, a| run_report_definition(c.project(), a),
    },
    CtxSpec {
        name: "define_report",
        help: tr_const!("Stores a report definition in the project, a report of its name beside the built-in ones; a definition of the same name is replaced"),
        params: &[param("definition", Kind::Str, tr_const!("The definition as JSON with its name (snake_case) and title: root (page, device, function, cable, part, net, plc_channel, hose, tubing, pct_loop, marker, connection, terminal, plug_pin, connection_point, cable_core, route, bundle, field_cable, bonding, terminal_strip, strip_element, safety, rule_check, inspection_circuit, inspection_source, inspection_item, load, power_supply_load or assembly), filter, each, sorts (format, descending) and columns (header, format, width, optional, aggregate, tags, device_links), groups, total, code (a step of list_report_steps)"))],
        run: define_report,
    },
    CtxSpec {
        name: "list_report_definitions",
        help: tr_const!("Lists the report definitions stored in the project"),
        params: &[],
        run: |c, _| list_report_definitions(c.project()),
    },
    CtxSpec {
        name: "delete_report",
        help: tr_const!("Deletes a report definition of the project"),
        params: &[param("name", Kind::Str, tr_const!("Name of the report definition"))],
        run: delete_report,
    },
];

/// The definitions with the standard each comes from.
fn list_report_definitions(prj: &Project) -> Result<Value, String> {
    let one = |d: &ReportDef| {
        let mut v = serde_json::to_value(d).map_err(|e| e.to_string())?;
        v["standard"] = json!(prj.resolve("report_definition", &d.name).map(|r| r.standard));
        Ok(v)
    };
    forms::report_definitions(prj).into_iter().map(one).collect::<Result<Vec<_>, String>>().map(Value::Array)
}

/// Stores a definition after running it once, so that one which does not parse or names an
/// unknown property is refused before it is kept.
fn define_report(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let def: ReportDef = serde_json::from_str(a.req("definition")).map_err(|e| tr_fmt!("Invalid report definition: {}", e))?;
    check_definition(ctx.project(), &def)?;
    ctx.edit(|prj| {
        let name = def.name.clone();
        store_definition(prj, &name, def.clone())?;
        Ok(json!({ "name": def.name, "definitions": prj.forms.report_defs.len() }))
    })
}

/// Whether `def` may be stored and runs on the project as it is.
fn check_definition(prj: &Project, def: &ReportDef) -> Result<(), String> {
    check_item(prj, def)?;
    openecraft_analysis::report_def::run_alone(prj, def).map(|_| ())
}

/// Whether `def` may be stored: a snake_case name that no built-in report has, formats that parse. Makes no rows: the
/// report designer asks on the thread of the window.
pub fn check_item(prj: &Project, def: &ReportDef) -> Result<(), String> {
    if !crate::is_snake_case(&def.name) {
        return Err(tr_fmt!("The name of a report definition must be snake_case: {}", def.name));
    }
    if openecraft_core::model::ReportId::new(&def.name).builtin().is_some() || is_fixed(&def.name) {
        return Err(tr_fmt!("{} is the name of a built-in report", def.name));
    }
    // Whether a plugin has the step is not known here: the report says so while none has it.
    if !def.code.is_empty() && !crate::is_snake_case(&def.code) {
        return Err(tr_fmt!("Unknown report step: {}", def.code));
    }
    openecraft_analysis::report_def::check(prj, def)
}

/// Stores a checked definition in the place of the one named `replacing` (`define_report`, the report designer):
/// that one renamed and changed, else a definition of the same name, else a new one at the end. Another
/// definition of the new name is refused, and so are renaming one that report blocks or pages use and one a standard
/// shadows ([`Project::refuse_shadowed`]).
pub fn store_definition(prj: &mut Project, replacing: &str, def: ReportDef) -> Result<(), String> {
    prj.refuse_shadowed("report_definition", &def.name)?;
    if def.name != replacing && prj.forms.report_defs.iter().any(|d| d.name == replacing) {
        prj.refuse_shadowed("report_definition", replacing)?;
        unused(prj, replacing)?;
    }
    let defs = &mut prj.forms.report_defs;
    if def.name != replacing && defs.iter().any(|d| d.name == def.name) {
        return Err(tr_fmt!("A report definition named {} exists already", def.name));
    }
    let name = def.name.clone();
    match defs.iter().position(|d| d.name == replacing).or_else(|| defs.iter().position(|d| d.name == def.name)) {
        Some(i) => defs[i] = def,
        None => defs.push(def),
    }
    if name != replacing {
        prj.move_pin("report_definition", replacing, &name);
    }
    Ok(())
}

/// Whether a report of the built-in plugins has this name: it would hide a definition of the project.
fn is_fixed(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let mut reg = Registry::default();
        for p in super::plugins() {
            let _ = p.register(&mut reg);
        }
        reg.reports.into_iter().map(|r| r.name).collect()
    });
    names.iter().any(|n| n == name)
}

/// The report blocks of a report and the pages of it that no block made (not those with a fixed table).
fn users_of_report(prj: &Project, name: &str) -> Vec<String> {
    let blocks = prj.report_blocks.iter().filter(|b| b.kind.as_str() == name).map(|b| b.name.clone());
    let pages = prj.pages.iter().filter(|p| matches!(p.kind, PageKind::Report(id) if id.as_str() == name));
    let own = |p: &&Page| p.report.as_ref().is_none_or(|r| r.frozen.is_none() && !prj.report_blocks.iter().any(|b| r.names(b)));
    blocks.chain(pages.filter(own).map(|p| p.name.clone())).collect()
}

/// Refuses to take away the name of a report that report blocks or pages use.
fn unused(prj: &Project, name: &str) -> Result<(), String> {
    let users = users_of_report(prj, name);
    if users.is_empty() {
        Ok(())
    } else {
        Err(tr_fmt!("{} is used by: {}", name, users.join(", ")))
    }
}

/// Deletes the project's definition `name` (`delete_report`, the report designer); one that report blocks or pages use
/// is refused unless a standard has one of the name, which they take then, and so is one a standard shadows.
pub fn delete_definition(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed("report_definition", name)?;
    if !prj.in_other_standard("report_definition", name) {
        unused(prj, name)?;
    }
    let i = prj.forms.report_defs.iter().position(|d| d.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No report definition named {}", name)))?;
    prj.forms.report_defs.remove(i);
    prj.drop_general_pin("report_definition", name);
    Ok(())
}

fn delete_report(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name");
        delete_definition(prj, name)?;
        Ok(json!({ "removed": name }))
    })
}

fn run_report_definition(prj: &Project, a: &Args) -> Result<Value, String> {
    let def: ReportDef = serde_json::from_str(a.req("definition")).map_err(|e| tr_fmt!("Invalid report definition: {}", e))?;
    let t = openecraft_analysis::report_def::run_alone(prj, &def)?;
    Ok(json!({ "headers": t.headers, "rows": t.rows }))
}

pub fn block_json(prj: &openecraft_core::model::Project, b: &ReportBlock) -> Value {
    let pages: Vec<String> = report_blocks::report_pages(prj, Some(&b.name)).into_iter().map(|i| prj.pages[i].name.clone()).collect();
    json!({
        "name": b.name,
        "kind": b.kind.as_str(),
        "scheme": b.scheme,
        "per_group": b.per_group,
        "empty_page": b.empty_page,
        "groups": b.groups,
        "group_rows": b.group_rows,
        "function": b.function,
        "location": b.location,
        "section": openecraft_core::sections::get(prj, b.section).map(|s| openecraft_core::sections::full_number(prj, s.id)).unwrap_or_default(),
        "auto": b.auto,
        "frozen": b.frozen,
        "description": b.description,
        "own_structure": b.own_structure,
        "numbering": b.numbering,
        "condition": b.condition,
        "applies": report_blocks::applies(prj, b).ok(),
        "pages": pages,
    })
}

/// Whether each report block is out of date, with the reports of the host (null: its report is not there).
fn out_of_date(prj: &Project, list: &ReportList) -> Vec<Option<bool>> {
    report_blocks::out_of_date_blocks(prj, || analysis_with(prj, list.of(prj)))
}

/// The analysis of the project with the reports `reports`.
fn analysis_with(prj: &Project, reports: Vec<openecraft_core::ext::Report>) -> Analysis {
    let mut an = Analysis::build(prj);
    an.set_reports(reports);
    an
}

fn list_report_blocks(prj: &Project, list: &ReportList) -> Value {
    let blocks = prj.report_blocks.iter().zip(out_of_date(prj, list)).map(|(b, stale)| {
        let mut v = block_json(prj, b);
        v["out_of_date"] = json!(stale);
        v
    });
    Value::Array(blocks.collect())
}

fn set_report_block(ctx: &mut Ctx, a: &Args, list: &ReportList) -> Result<Value, String> {
    let reports = list.of(ctx.project());
    let kind = a.str("kind").map(|k| report_named(&reports, k).map(|r| openecraft_core::model::ReportId::new(&r.name))).transpose()?;
    ctx.edit(|prj| {
        let name = a.req("name").trim().to_string();
        let section = a.str("section").map(|v| section_id(prj, v)).transpose()?;
        let index = match prj.report_blocks.iter().position(|b| b.name == name) {
            Some(i) => i,
            None => {
                let kind = kind.ok_or_else(|| tr_fmt!("New report block {} needs a kind", name))?;
                let id = prj.new_id();
                prj.report_blocks.push(ReportBlock { id, name: name.clone(), kind, ..Default::default() });
                prj.report_blocks.len() - 1
            }
        };
        let b = &mut prj.report_blocks[index];
        if let Some(k) = kind.filter(|k| *k != b.kind) {
            b.kind = k;
            b.scheme.clear();
        }
        if let Some(v) = a.str("scheme") {
            b.scheme = v.to_string();
        }
        if a.value("per_group").is_some() {
            b.per_group = a.flag("per_group");
        }
        if a.value("empty_page").is_some() {
            b.empty_page = a.flag("empty_page");
        }
        for (field, value) in [("groups", &mut b.groups), ("function", &mut b.function), ("location", &mut b.location)] {
            if let Some(v) = a.str(field) {
                *value = v.trim_start_matches(['=', '+']).to_string();
            }
        }
        if let Some(rows) = a.value("group_rows").and_then(Value::as_i64) {
            b.group_rows = usize::try_from(rows).map_err(|_| tr_fmt!("{} is no number of rows", rows))?;
        }
        if let Some(id) = section {
            b.section = id;
        }
        if let Some(v) = a.str("description") {
            b.description = v.trim().to_string();
        }
        if a.value("own_structure").is_some() {
            b.own_structure = a.flag("own_structure");
        }
        if let Some(v) = a.value("numbering") {
            b.numbering = numbering(v)?;
        }
        if let Some(v) = a.str("condition") {
            let errors = if v.trim().is_empty() { Vec::new() } else { openecraft_core::block_format::check(prj, openecraft_core::properties::ObjectClass::Project, v.trim()).errors };
            if !errors.is_empty() {
                return Err(errors.join(" "));
            }
            prj.report_blocks[index].condition = v.trim().to_string();
        }
        let b = prj.report_blocks[index].clone();
        if !b.scheme.is_empty() && !forms::scheme_names(prj, b.kind).contains(&b.scheme) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown report scheme: {}", b.scheme)));
        }
        if a.value("frozen").is_some() && a.flag("frozen") != b.frozen {
            let an = analysis_with(prj, reports);
            report_blocks::set_frozen(prj, &an, index, a.flag("frozen"))?;
        }
        Ok(block_json(prj, &prj.report_blocks[index]))
    })
}

/// The numbering a caller gives: an object with some of its values, `on` false for none.
fn numbering(v: &Value) -> Result<Option<BlockNumbering>, String> {
    match v {
        Value::Null => Ok(None),
        Value::Object(o) if o.get("on").is_some_and(|on| on == false) => Ok(None),
        Value::Object(o) if o.keys().all(|k| ["on", "offset", "round", "every_group", "subpages"].contains(&k.as_str())) => serde_json::from_value(v.clone()).map(Some).map_err(|e| tr_fmt!("Invalid page numbering: {}", e)),
        _ => Err(tr_fmt!("Invalid page numbering: {}", v)),
    }
}

fn generate_report_blocks(ctx: &mut Ctx, a: &Args, list: &ReportList) -> Result<Value, String> {
    let reports = list.of(ctx.project());
    let kind = a.str("kind").map(|k| report_named(&reports, k).map(|r| openecraft_core::model::ReportId::new(&r.name))).transpose()?;
    let of_kind = kind.map(|k| report_blocks::blocks_of(ctx.project(), k));
    if a.flag("out_of_date") {
        let (mut names, mut locked) = report_blocks::stale_blocks(ctx.project(), || analysis_with(ctx.project(), reports.clone()));
        if let Some(name) = a.str("name") {
            if !ctx.project().report_blocks.iter().any(|b| b.name == name) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No report block named {}", name)));
            }
            [&mut names, &mut locked].into_iter().for_each(|list| list.retain(|n| n == name));
        }
        if let Some(of_kind) = &of_kind {
            [&mut names, &mut locked].into_iter().for_each(|list| list.retain(|n| of_kind.contains(n)));
        }
        if names.is_empty() {
            return Ok(json!({ "pages": 0, "blocks": names, "locked": locked }));
        }
        return ctx.edit(|prj| {
            let done = report_blocks::generate_blocks(prj, &analysis_with(prj, reports), &names)?;
            Ok(json!({ "pages": done.blocks.iter().map(|(_, n)| n).sum::<usize>(), "blocks": names, "locked": locked }))
        });
    }
    if let (Some(names), None) = (&of_kind, a.str("name")) {
        return ctx.edit(|prj| {
            let done = report_blocks::generate_blocks(prj, &analysis_with(prj, reports), names)?;
            Ok(json!({ "pages": done.blocks.iter().map(|(_, n)| n).sum::<usize>(), "blocks": done.blocks.into_iter().map(|(name, _)| name).collect::<Vec<_>>() }))
        });
    }
    ctx.edit(|prj| {
        let pages = match a.str("name") {
            Some(name) => {
                let i = prj.report_blocks.iter().position(|b| b.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No report block named {}", name)))?;
                report_blocks::generate(prj, &analysis_with(prj, reports), i)?
            }
            None => report_blocks::generate_all_with(prj, reports)?,
        };
        Ok(json!({ "pages": pages }))
    })
}

fn set_report_scheme(ctx: &mut Ctx, a: &Args, list: &ReportList) -> Result<Value, String> {
    let reports = list.of(ctx.project());
    let kind = openecraft_core::model::ReportId::new(&report_named(&reports, a.req("kind"))?.name);
    let name = a.req("name").trim().to_string();
    let form: ReportForm = serde_json::from_value(a.value("form").cloned().unwrap_or_default()).map_err(|e| tr_fmt!("Invalid form: {}", e))?;
    let scheme = ReportScheme { name: name.clone(), kind, form: form.clone() };
    let mut out = ctx.edit(|prj| {
        prj.refuse_shadowed("report_scheme", &scheme_key(kind, &name))?;
        match prj.forms.schemes.iter_mut().find(|s| s.kind == kind && s.name == name) {
            Some(s) => *s = scheme,
            None => prj.forms.schemes.push(scheme),
        }
        Ok(json!({ "name": name, "kind": kind.as_str() }))
    })?;
    warn_unknown_columns(ctx.project(), reports, kind, &form, &mut out);
    Ok(out)
}

fn set_report_form(ctx: &mut Ctx, a: &Args, list: &ReportList) -> Result<Value, String> {
    let reports = list.of(ctx.project());
    let kind = openecraft_core::model::ReportId::new(&report_named(&reports, a.req("kind"))?.name);
    let given = a.value("form").cloned().filter(|f| !f.is_null()).unwrap_or_else(|| json!({}));
    let form: ReportForm = serde_json::from_value(given).map_err(|e| tr_fmt!("Invalid form: {}", e))?;
    let standard = form == ReportForm::default();
    let mut out = ctx.edit(|prj| {
        prj.refuse_shadowed("report_form", kind.as_str())?;
        if standard {
            prj.forms.reports.remove(&kind);
        } else {
            prj.forms.reports.insert(kind, form.clone());
        }
        Ok(json!({ "kind": kind.as_str(), "standard": standard }))
    })?;
    warn_unknown_columns(ctx.project(), reports, kind, &form, &mut out);
    Ok(out)
}

/// Names in the answer the columns of the form that are none of the report (with the part data the form adds to a
/// bill of materials).
fn warn_unknown_columns(prj: &Project, reports: Vec<crate::Report>, kind: openecraft_core::model::ReportId, form: &ReportForm, out: &mut Value) {
    let mut an = Analysis::build(prj);
    an.set_reports(reports);
    let unknown: Vec<&str> = an.report(prj, kind).map(|t| forms::unknown_columns(form, &t)).unwrap_or_default();
    if !unknown.is_empty() {
        out["warnings"] = json!([tr_fmt!("The scheme names columns the report does not have: {}", unknown.join(", "))]);
        out["unknown_columns"] = json!(unknown);
    }
}

fn remove_report_block(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name");
        let i = prj.report_blocks.iter().position(|b| b.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No report block named {}", name)))?;
        report_blocks::remove_block(prj, i);
        Ok(json!({ "removed": name }))
    })
}

fn detach_report_pages(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name");
        let i = prj.report_blocks.iter().position(|b| b.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No report block named {}", name)))?;
        Ok(json!({ "detached": report_blocks::detach_pages(prj, i)? }))
    })
}

const LEVEL_FUNCTION: crate::params::Param = optional("function", Kind::Str, tr_const!("Function (=) of the level, e.g. A1; its levels below (A1.P2) belong to it; empty: any"));
const LEVEL_LOCATION: crate::params::Param = optional("location", Kind::Str, tr_const!("Location (+) of the level, e.g. CAB1; empty: any"));

/// The level the arguments name (an omitted aspect: any).
fn block_level(a: &Args) -> BlockLevel {
    BlockLevel::new(a.str("function").unwrap_or_default(), a.str("location").unwrap_or_default())
}

fn node_json(prj: &Project, node: &report_blocks::BlockNode, stale: &[Option<bool>]) -> Value {
    let l = &node.level;
    let description = [(Aspect::Location, &l.location), (Aspect::Function, &l.function)].into_iter().find(|(_, id)| !id.is_empty()).and_then(|(a, id)| prj.structures.entry(a, id)).map(|e| e.description.clone()).unwrap_or_default();
    let page = |i: usize| {
        let p = &prj.pages[i];
        json!({ "name": p.name, "frozen": p.report.as_ref().is_some_and(|r| r.frozen.is_some()), "locked": p.locked })
    };
    let blocks: Vec<Value> = node
        .blocks
        .iter()
        .map(|&i| {
            let b = &prj.report_blocks[i];
            let pages: Vec<Value> = report_blocks::report_pages(prj, Some(&b.name)).into_iter().map(page).collect();
            json!({ "name": b.name, "kind": b.kind.as_str(), "scheme": b.scheme, "auto": b.auto, "frozen": b.frozen, "out_of_date": stale[i], "pages": pages })
        })
        .collect();
    json!({
        "designation": l.designation(),
        "function": l.function,
        "location": l.location,
        "description": description,
        "blocks": blocks,
        "frozen_pages": node.fixed.iter().map(|&i| page(i)).collect::<Vec<_>>(),
        "children": node.children.iter().map(|c| node_json(prj, c, stale)).collect::<Vec<_>>(),
    })
}

fn list_report_tree(prj: &Project, a: &Args, list: &ReportList) -> Value {
    node_json(prj, &report_blocks::block_tree(prj, &block_level(a)), &out_of_date(prj, list))
}

fn update_report_level(prj: &mut Project, level: &BlockLevel) -> Result<Value, String> {
    let an = openecraft_analysis::builtin_analysis(prj);
    let done = report_blocks::generate_at(prj, &an, level)?;
    let blocks: Vec<Value> = done.blocks.iter().map(|(name, pages)| json!({ "name": name, "pages": pages })).collect();
    Ok(json!({ "level": level.designation(), "blocks": blocks, "skipped": done.skipped, "frozen": done.frozen }))
}

fn delete_report_level(prj: &mut Project, level: &BlockLevel) -> Result<Value, String> {
    let (blocks, pages) = report_blocks::delete_at(prj, level)?;
    Ok(json!({ "level": level.designation(), "blocks": blocks, "pages": pages }))
}

fn move_report_column(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::model::{ReportId, ReportKind};
    let name = a.req("kind").trim().to_ascii_lowercase().replace('-', "_");
    // The headers of a report of a plugin are not known here: built-in reports only.
    let kind = ReportKind::from_name(&name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown report: {}", name)))?;
    let id = ReportId::from(kind);
    let table = openecraft_analysis::builtin_analysis(ctx.project()).report(ctx.project(), id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown report: {}", name)))?;
    let scheme = a.str("scheme").map(str::trim).unwrap_or_default().to_string();
    let before = a.str("before").map(str::trim).filter(|b| !b.is_empty());
    ctx.edit(|prj| {
        let form = if scheme.is_empty() {
            prj.refuse_shadowed("report_form", id.as_str())?;
            prj.forms.reports.entry(id).or_default()
        } else {
            prj.refuse_shadowed("report_scheme", &scheme_key(id, &scheme))?;
            &mut prj.forms.schemes.iter_mut().find(|s| s.kind == id && s.name == scheme).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown report scheme: {}", scheme)))?.form
        };
        forms::move_report_column(form, &table, a.req("column").trim(), before)?;
        let columns = form.columns.clone();
        if scheme.is_empty() && prj.forms.reports.get(&id) == Some(&forms::ReportForm::default()) {
            prj.forms.reports.remove(&id);
        }
        Ok(json!({ "kind": id.as_str(), "scheme": scheme, "columns": columns }))
    })
}

fn list_report_schemes(prj: &Project, _: &Args) -> Result<Value, String> {
    let standard = |s: &ReportScheme| prj.resolve("report_scheme", &scheme_key(s.kind, &s.name)).map(|r| r.standard);
    Ok(Value::Array(forms::schemes(prj).into_iter().map(|s| json!({ "name": s.name, "kind": s.kind.as_str(), "standard": standard(s), "form": s.form })).collect()))
}

fn report_page(prj: &Project, a: &Args) -> Result<(usize, openecraft_core::model::ReportId), String> {
    let i = super::common::page_index(prj, a.req("page"))?;
    match prj.pages[i].kind {
        openecraft_core::model::PageKind::Report(k) => Ok((i, k)),
        _ => Err(tr_fmt!("Page {} is no report page", prj.pages[i].name)),
    }
}

fn view_json(prj: &Project, i: usize) -> Value {
    let part = prj.pages[i].report.clone().unwrap_or_default();
    let v = &part.view;
    let block = report_blocks::block_of(prj, i).map(|b| &prj.report_blocks[b]);
    let parts: Option<Vec<&str>> = v.tag_parts.map(|t| openecraft_core::structure::Aspect::ALL.into_iter().filter(|a| t.get(*a)).map(|a| a.key()).collect());
    json!({
        "page": prj.pages[i].name,
        "groups": part.groups,
        "group": part.group,
        "block": part.block,
        "hidden_columns": v.hidden,
        "tag_parts": parts,
        "tree": v.tree,
        "graphic": v.graphic,
        "colors": v.colors,
        "direct": !v.potential,
        "jumper_numbers": !v.hide_jumper_numbers,
        "per_group": block.map(|b| b.per_group),
        "follow": block.map(|b| b.auto),
    })
}

fn set_report_page(prj: &mut Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::model::TagParts;
    use openecraft_core::structure::Aspect;
    let (i, kind) = report_page(prj, a)?;
    let page_id = prj.pages[i].id;
    let mut part = prj.pages[i].report.clone().unwrap_or_default();
    report_blocks::refuse_fixed(&prj.pages[i])?;
    // Every value checked before the page changes.
    if let Some(g) = a.str("groups") {
        part.groups = g.trim().to_string();
    }
    if let Some(h) = a.str("hidden_columns") {
        // The columns of a report of a plugin are not known here: their names are kept.
        let an = openecraft_analysis::builtin_analysis(prj);
        let table = an.report(prj, kind);
        let mut hidden = Vec::new();
        for name in h.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            hidden.push(match &table {
                Some(t) => t.header_keys()[t.column(name).ok_or_else(|| tr_fmt!("The report has no column {}", name))?].to_string(),
                None => name.to_string(),
            });
        }
        part.view.hidden = hidden;
    }
    if let Some(t) = a.str("tag_parts") {
        let t = t.trim();
        part.view.tag_parts = if t.is_empty() || t.eq_ignore_ascii_case("all") {
            None
        } else {
            let mut parts = TagParts::NONE;
            for k in t.split(',').map(str::trim).filter(|k| !k.is_empty()) {
                *parts.get_mut(Aspect::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown aspect: {}", k)))?) = true;
            }
            // A setting without effect is refused; the columns of a report of a plugin are not known here, and those
            // of a definition can be left out for now (optional, a code step that did not run).
            let defined = prj.library_report_definition(kind.as_str()).is_some_and(|d| d.columns.iter().any(|c| c.tags));
            let table = openecraft_analysis::builtin_analysis(prj).report(prj, kind);
            if !defined && table.is_some_and(|t| !t.failed && t.all_tag_columns().next().is_none()) {
                return Err(tr_fmt!("The report {} has no column with device tags", kind.title()));
            }
            Some(parts)
        };
    }
    if let Some(v) = a.value("tree").and_then(Value::as_bool) {
        part.view.tree = v;
    }
    if let Some(v) = a.value("colors").and_then(Value::as_bool) {
        part.view.colors = v;
    }
    if let Some(v) = a.value("direct").and_then(Value::as_bool) {
        part.view.potential = !v;
    }
    if let Some(v) = a.value("jumper_numbers").and_then(Value::as_bool) {
        part.view.hide_jumper_numbers = !v;
    }
    if let Some(g) = a.str("graphic") {
        part.view.graphic = match g.trim().to_ascii_lowercase().as_str() {
            "graphic" | "true" => {
                if !report_blocks::has_graphic(kind) {
                    return Err(tr_fmt!("The report {} has no graphical form", kind.title()));
                }
                Some(true)
            }
            "table" | "false" => Some(false),
            "auto" | "" => None,
            other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown form: {} (graphic, table or auto)", other))),
        };
    }
    // A page of a report block: every group on pages of its own, following the project.
    let block = report_blocks::block_of(prj, i);
    let per_group = a.value("per_group").and_then(Value::as_bool);
    let follow = a.value("follow").and_then(Value::as_bool);
    if block.is_none() && (per_group.is_some() || follow.is_some()) {
        return Err(tr_fmt!("Page {} is no page of a report block (continue_report_page)", prj.pages[i].name));
    }
    // The groups of a block page are the block's: all its pages show them.
    let groups = a.str("groups").map(|g| g.trim().to_string());
    prj.pages[i].report = Some(part);
    if let Some(bi) = block.filter(|_| per_group.is_some() || follow.is_some() || groups.is_some()) {
        let b = &mut prj.report_blocks[bi];
        b.per_group = per_group.unwrap_or(b.per_group);
        b.auto = follow.unwrap_or(b.auto);
        if let Some(g) = groups {
            b.groups = g;
        }
        let an = openecraft_analysis::builtin_analysis(prj);
        report_blocks::generate(prj, &an, bi)?;
    }
    let i = prj.pages.iter().position(|p| p.id == page_id).unwrap_or(i.min(prj.pages.len().saturating_sub(1)));
    Ok(view_json(prj, i))
}

fn continue_report_page(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (i, _) = report_page(prj, a)?;
    let per_group = a.value("per_group").and_then(Value::as_bool).unwrap_or(false);
    let an = openecraft_analysis::builtin_analysis(prj);
    let name = report_blocks::continue_page(prj, &an, i, per_group)?;
    let b = prj.report_blocks.iter().find(|b| b.name == name).cloned().ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No report block {}", name)))?;
    Ok(block_json(prj, &b))
}
#[cfg(test)]
mod tests;
