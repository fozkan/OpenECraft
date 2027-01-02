//! Terminal strip commands: list strips, show a strip with its terminals, levels,
//! jumpers and accessories, change terminals (level, jumper), jumper kinds, spare
//! terminals and the order.

use crate::builtin::common::{edit_unreleased, int_in};
use crate::params::{optional, optional_values, param, param_values, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::analysis::Analysis;
use openecraft_core::drawn_jumpers;
use openecraft_core::member_numbers::{self, Change, Conductor, Letters, Levels, Numbering, Sequence, MAX_NUMBER};
use openecraft_core::model::member_numbering;
use openecraft_core::member_order::{self, Move, SortBy};
use openecraft_core::model::{JumperKind, Project, StripReport};
use openecraft_core::panel;
use openecraft_core::parts::PartsDb;
use openecraft_core::strips::{self, area_parts, ElementKind};
use openecraft_core::terminal_gen::{self, Pattern};
use openecraft_core::terminal_optimize::{self, Class, Optimized, Options};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_core::terminal_join;
use serde_json::{json, Value};

pub struct Terminals;

impl Plugin for Terminals {
    fn info(&self) -> Info {
        info("terminals", tr_const!("Terminal strips"), tr_const!("Terminal order, levels, jumpers, spare terminals and accessories"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

const STRIP: crate::params::Param = param("strip", Kind::Str, tr_const!("Tag of the terminal strip, e.g. -X1"));

// The parameters of a numbering that `number_terminals` and `number_plug_pins` share.
pub(super) const NUMBER_START: Param = optional("start", Kind::Int, tr_const!("First number (default 1)")).range(0, MAX_NUMBER as i64);
pub(super) const NUMBER_STEP: Param = optional("step", Kind::Int, tr_const!("Distance between two numbers (default 1)")).range(1, MAX_NUMBER as i64);
pub(super) const NUMBER_PREFIX: Param = optional("prefix", Kind::Str, tr_const!("Text before the number"));
pub(super) const NUMBER_SUFFIX: Param = optional("suffix", Kind::Str, tr_const!("Text after the number"));
const NUMBER_SEQUENCE: Param = optional_values("sequence", tr_const!("Sequence of the numbers: order (that of the strip; default), page (page by page, left to right), level (the lowest level of all blocks first) or cable (by the external cables and their cores)"), &Sequence::KEYS);
const NUMBER_LEVELS: Param = optional_values("levels", tr_const!("Levels of a block: designation (levels that share a designation keep sharing one; default), block (one number for the block, so 7, 8a, 9b with letters=keep become 1, 1a, 1b) or each (a number for every level)"), &Levels::KEYS);
pub(super) const NUMBER_LETTERS: Param = optional_values("letters", tr_const!("Designations with letters: skip (they stay; default), keep (only their first number is replaced; those one after the other with the same number keep one number) or replace (the number takes their place)"), &Letters::KEYS);
pub(super) const NUMBER_N: Param = optional_values("n", tr_const!("Terminals or pins of a neutral conductor: number (default), count (they stay, and a number is left out for each) or skip (they stay and take no number)"), &Conductor::KEYS);
pub(super) const NUMBER_PE: Param = optional_values("pe", tr_const!("Terminals or pins of a protective conductor: number (default), count or skip, as for n"), &Conductor::KEYS);
pub(super) const NUMBER_OPEN: Param = optional("open_only", Kind::Bool, tr_const!("Number only designations with a ?, the place of a number not given yet"));
pub(super) const NUMBER_GAPS: Param = optional("fill_gaps", Kind::Bool, tr_const!("Take free numbers from the start on (default); false: go on after the highest number of what is not numbered"));
pub(super) const NUMBER_SORT: Param = optional("sort", Kind::Bool, tr_const!("Sort by the new designations; without it everything keeps its place"));

pub(super) const NUMBER_BY_PART: Param = optional("by_part", Kind::Bool, tr_const!("The designations the function templates of the parts name, for the terminals or pins that fill them; one without a name stays. Goes before the numbers"));
pub(super) const NUMBER_SCHEME: Param = optional("scheme", Kind::Str, tr_const!("Numbering scheme of the library whose rule applies (list_member_numberings); the other parameters given change it"));

/// The rule the parameters of a numbering give: that of the scheme named, else the numbering 1 … n, with what is
/// given in its place.
pub(super) fn numbering(prj: &Project, a: &Args) -> Result<Numbering, String> {
    let rule = match a.str("scheme").map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => prj.library_member_numbering(name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The project has no numbering scheme {}", name)))?.rule.clone(),
        None => Numbering::default(),
    };
    changed_rule(rule, a)
}

/// `rule` with the parameters given in its place.
fn changed_rule(mut rule: Numbering, a: &Args) -> Result<Numbering, String> {
    if let Some(n) = int_in(a, "start", 0, i64::from(MAX_NUMBER))? {
        rule.start = n as u32;
    }
    if let Some(n) = int_in(a, "step", 1, i64::from(MAX_NUMBER))? {
        rule.step = n as u32;
    }
    for (key, field) in [("prefix", &mut rule.prefix), ("suffix", &mut rule.suffix)] {
        if let Some(v) = a.str(key) {
            *field = v.trim().into();
        }
    }
    if let Some(v) = Sequence::ALL.into_iter().find(|v| a.str("sequence") == Some(v.key())) {
        rule.sequence = v;
    }
    if let Some(v) = Letters::ALL.into_iter().find(|v| a.str("letters") == Some(v.key())) {
        rule.letters = v;
    }
    if let Some(v) = Levels::ALL.into_iter().find(|v| a.str("levels") == Some(v.key())) {
        rule.levels = v;
    }
    for (key, field) in [("n", &mut rule.n), ("pe", &mut rule.pe)] {
        if let Some(v) = Conductor::ALL.into_iter().find(|v| a.str(key) == Some(v.key())) {
            *field = v;
        }
    }
    for (key, field) in [("open_only", &mut rule.open_only), ("fill_gaps", &mut rule.fill_gaps), ("sort", &mut rule.sort), ("by_part", &mut rule.by_part)] {
        if let Some(v) = a.value(key).and_then(Value::as_bool) {
            *field = v;
        }
    }
    Ok(rule)
}

fn member_numberings(prj: &Project) -> Value {
    let list = member_numbers::schemes(prj).into_iter().map(|s| {
        let mut out = json!(s.rule);
        out["name"] = json!(s.name);
        out["standard"] = json!(prj.resolve(member_numbering::KIND, &s.name).map(|r| r.standard));
        out
    });
    json!({ "schemes": list.collect::<Vec<_>>() })
}

fn set_member_numbering(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    if a.flag("remove") {
        member_numbering::remove(prj, name)?;
    } else {
        let rule = prj.library_member_numbering(name).map(|s| s.rule.clone()).unwrap_or_default();
        member_numbering::set(prj, member_numbering::MemberNumbering { name: name.into(), rule: changed_rule(rule, a)? })?;
    }
    Ok(member_numberings(prj))
}

/// What a numbering changed, for the answer of its command.
pub(super) fn numbered(changes: &[Change]) -> Value {
    changes.iter().map(|c| json!({ "ids": c.symbols.iter().map(|s| s.2).collect::<Vec<_>>(), "from": c.old, "to": c.new })).collect()
}

pub(super) const MOVE_BEFORE: Param = optional("before", Kind::Int, tr_const!("Id of the one to put them before, together; without it and without steps: at the end")).range(1, i64::MAX);
pub(super) const MOVE_STEPS: Param = optional("steps", Kind::Int, tr_const!("Instead of before: each moves this many places on, negative towards the start, so that gaps between them stay")).range(-10_000, 10_000);

/// Where the parameters `before` and `steps` of a move send the marked ones.
pub(super) fn target(a: &Args) -> Result<Move, String> {
    match (a.int("before"), int_in(a, "steps", -10_000, 10_000)?) {
        (Some(_), Some(_)) => Err(tr("Give either before or steps").into()),
        (None, Some(steps)) => Ok(Move::Steps(steps as i32)),
        (before, None) => Ok(Move::Before(before.map(|id| id as u64))),
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_strips",
        help: tr_const!("Lists the terminal strips with their number of terminals and length on the rail"),
        params: &[],
        run: |c, a| list_strips(c.project(), a),
    },
    CtxSpec {
        name: "add_strip",
        help: tr_const!("Adds a terminal strip without terminals; spare terminals are added to it with add_spare_terminal"),
        params: &[STRIP],
        run: |c, a| c.edit(|p| add_strip(p, a)),
    },
    CtxSpec {
        name: "add_spare_terminal",
        help: tr_const!("Adds a spare terminal at the end of a strip and returns its designation; the Strips / plugs navigator places it into a page"),
        params: &[STRIP],
        run: |c, a| c.edit(|p| add_spare_terminal(p, a)),
    },
    CtxSpec {
        name: "generate_terminals",
        help: tr_const!("Generates terminals from a numbering pattern without placing them, on a new strip where there is none of this tag; each is placed later with place_unplaced_function or from the Strips / plugs navigator and stays the same terminal"),
        params: &[
            STRIP,
            param("designations", Kind::Str, tr_const!("Designations of the first terminal, separated by commas, bottom level first (1, 1a, 1b, 1PE): their first number counts up with every further terminal; one with PE is a protective earth terminal. A range at the end says how many instead of count (1,1a,1b,1PE,2-4PE or 1-6)")),
            optional("count", Kind::Int, tr_const!("How many terminals with these designations (1 without it)")).range(1, strips::MAX_SPARES as i64),
            optional("single", Kind::Bool, tr_const!("Every designation is a terminal of its own instead of a level of one terminal")),
            optional("dry_run", Kind::Bool, tr_const!("Only lists the designations, nothing is changed")),
        ],
        run: generate_terminals,
    },
    CtxSpec {
        name: "get_strip",
        help: tr_const!("Shows a terminal strip: terminals in strip order with level, jumper and targets, the blocks on the rail and the jumpers"),
        params: &[STRIP],
        run: |c, a| get_strip(c.project(), a),
    },
    CtxSpec {
        name: "set_terminal",
        help: tr_const!("Sets the level (multi-level terminals) or jumper number of a terminal"),
        params: &[
            STRIP,
            param("terminal", Kind::Str, tr_const!("Terminal designation, or the key of a terminal on a level set on its symbol (3@2)")),
            optional("id", Kind::Int, tr_const!("Id of one terminal symbol (see get_strip): its level is set on that symbol alone, so terminals with the same designation on several levels can differ; a jumper belongs to the key of the terminal (designation@level)")),
            optional("level", Kind::Int, tr_const!("Level of a multi-level terminal (1 = bottom); upper levels sit on the block of the terminal before; with id, or for a designation with levels on its symbols, it is the level of the symbol, on the block of its own designation")).range(1, 9),
            optional("jumper", Kind::Int, tr_const!("Jumper number as get_strip shows it: the terminal joins that jumper, another number begins one; 0 takes it off its jumper")).range(0, u32::MAX as i64),
        ],
        run: set_terminal,
    },
    CtxSpec {
        name: "set_terminal_part",
        help: tr_const!("Gives terminals of a strip a part of their own, or the whole strip one part for all terminals; without a part they take the part of the strip again. The other terminals keep theirs"),
        params: &[
            STRIP,
            optional("terminals", Kind::Str, tr_const!("Terminal designations separated by commas, or the keys of terminals on a level set on their symbols (3@2)")),
            optional("ids", Kind::Ids, tr_const!("Ids of the terminal symbols (see get_strip), in place of or beside their designations")),
            optional("whole_strip", Kind::Bool, tr_const!("For all terminals of the strip, in place of terminals or ids")),
            optional("part", Kind::Str, tr_const!("Part number of the project or the built-in catalog; without it: the part of the strip again")),
        ],
        run: set_terminal_part,
    },
    CtxSpec {
        name: "set_jumper_kind",
        help: tr_const!("Sets how the terminals of a jumper are bridged"),
        params: &[STRIP, param("jumper", Kind::Int, tr_const!("Jumper number")).range(0, u32::MAX as i64), param_values("kind", tr_const!("plug_in, saddle, wire or busbar"), &JumperKind::KEYS)],
        run: set_jumper_kind,
    },
    CtxSpec {
        name: "jumpers_from_drawing",
        help: tr_const!("Makes jumpers of the lines drawn between neighbouring terminals of a strip; what does not fit (not side by side, other levels, other parts, an end plate between) stays a wire and is listed with the reason"),
        params: &[STRIP, optional_values("kind", tr_const!("saddle (default), plug_in or busbar"), &["saddle", "plug_in", "busbar"])],
        run: jumpers_from_drawing,
    },
    CtxSpec {
        name: "set_strip",
        help: tr_const!("Sets the spare terminals of a strip and whether its accessories are added automatically"),
        params: &[
            STRIP,
            optional("spares", Kind::Int, tr_const!("Spare terminals at the end of the strip")).range(0, strips::MAX_SPARES as i64),
            optional("automatic_accessories", Kind::Bool, tr_const!("End brackets and end plates from the tech data of the terminal parts")),
            optional("order", Kind::Str, tr_const!("Terminal designations in strip order, separated by commas")),
            optional("pe_rail", Kind::Bool, tr_const!("The PE terminals contact the mounting rail: connected with each other and with those of the other such strips of the board")),
            optional("same_number", Kind::Bool, tr_const!("Feed-through terminals: the wires on both sides of a terminal get the same wire number when the connections are numbered")),
            optional_values("external_side", tr_const!("Side of the terminals that is external in the terminal diagram and the terminal connections: top (as without a setting) or bottom"), &["top", "bottom"]),
            optional("left_out_of", Kind::Str, tr_const!("Reports that do not show the strip, separated by commas (empty: all show it): terminal_diagram, terminal_connections, terminal_strip_overview, terminal_lineup")),
            optional("main_terminals", Kind::Bool, tr_const!("The main terminals divide the strip into areas with parts of their own (default); false: the strip is one device with its own parts")),
        ],
        run: set_strip,
    },
    CtxSpec {
        name: "move_terminal",
        help: tr_const!("Moves a terminal before another terminal of its strip; in a strip with levels on its symbols the whole block moves; nothing is renumbered"),
        params: &[
            STRIP,
            param("terminal", Kind::Str, tr_const!("Terminal designation, or the key of a terminal on a level set on its symbol (3@2)")),
            optional("before", Kind::Str, tr_const!("Terminal designation to put it before; without it: at the end")),
        ],
        run: move_terminal,
    },
    CtxSpec {
        name: "move_terminals",
        help: tr_const!("Moves several terminals of a strip in one step: together before another one, or each some places on; blocks move as a whole and nothing is renumbered"),
        params: &[STRIP, param("ids", Kind::Ids, tr_const!("Ids of the terminals to move (see get_strip)")), MOVE_BEFORE, MOVE_STEPS],
        run: move_terminals,
    },
    CtxSpec {
        name: "sort_strip",
        help: tr_const!("Sorts the terminals of a strip once by a criterion; the levels of a block stay together"),
        params: &[STRIP, param_values("by", tr_const!("designation (forgets the order made by hand), page (page by page, left to right), cable (by the external cables and their cores), jumper (the terminals of a jumper side by side) or numeric (by the first number)"), &SortBy::KEYS)],
        run: sort_strip,
    },
    CtxSpec {
        name: "join_terminals",
        help: tr_const!("Joins terminals of a strip into multi-level terminals, in strip order: all into one or in groups of as many levels as given (ten terminals in fours give two blocks and two single ones); designations and jumpers stay"),
        params: &[
            STRIP,
            param("ids", Kind::Ids, tr_const!("Ids of the terminals to join (see get_strip); a block joins with all its levels")),
            optional("levels", Kind::Int, tr_const!("Levels of each block; without it all terminals form one")).range(2, 9),
            optional("falling", Kind::Bool, tr_const!("The first terminal of a block is on its top level instead of the bottom")),
        ],
        run: join_terminals,
    },
    CtxSpec {
        name: "split_terminals",
        help: tr_const!("Splits multi-level terminals of a strip into single terminals side by side"),
        params: &[STRIP, param("ids", Kind::Ids, tr_const!("Ids of terminals of the blocks to split (see get_strip)"))],
        run: split_terminals,
    },
    CtxSpec {
        name: "optimize_terminals",
        help: tr_const!("Optimises the terminals of a strip that are drawn in pieces: drawings connected with one another are collected into complete terminals, until as many connection points are connected as the part has, and these get the designations of the part. No potential is parted: a terminal taken apart gets a jumper. What cannot take part stays as it is and is listed under left_out with the reason"),
        params: &[
            STRIP,
            optional("ids", Kind::Ids, tr_const!("Ids of the terminals or pieces to optimise (see get_strip), also of terminals drawn once; without them all of the strip that are drawn in pieces")),
            optional("part", Kind::Str, tr_const!("Terminal part for the terminals that are no N, PE or shield terminals; without it they keep theirs")),
            optional("part_n", Kind::Str, tr_const!("Terminal part for the N terminals")),
            optional("part_pe", Kind::Str, tr_const!("Terminal part for the PE terminals")),
            optional("part_shield", Kind::Str, tr_const!("Terminal part for the shield terminals")),
            optional("points", Kind::Int, tr_const!("Number of connection points of a terminal whose part names none")).range(1, MAX_POINTS),
            optional("keep_designations", Kind::Bool, tr_const!("Only terminals of one designation are put together and none is taken apart (default); false: all that are connected are collected anew and numbered, by scheme if it is given")),
            optional("keep_point_designations", Kind::Bool, tr_const!("Connection points keep their designations and only connected ones without one get one (default); false: all are given anew, those of points nothing is connected to are cleared")),
            optional("sort_connected", Kind::Bool, tr_const!("Puts the terminals that are connected with one another side by side on the strip (default: the order stays); not on a strip whose areas have parts")),
            optional("sort_pe", Kind::Bool, tr_const!("With sort_connected also the PE terminals (default: they stay where they are)")),
            NUMBER_SCHEME,
            optional("dry_run", Kind::Bool, tr_const!("Only lists what would change, nothing is changed")),
        ],
        run: optimize_terminals,
    },
    CtxSpec {
        name: "renumber_strip",
        help: tr_const!("Numbers the terminals of a strip 1 … n in strip order; non-numeric designations such as PE stay"),
        params: &[STRIP],
        run: renumber_strip,
    },
    CtxSpec {
        name: "set_main_terminals",
        help: tr_const!("Makes terminals of a strip main terminals, or ordinary ones again. A main terminal begins an area that reaches to the next main terminal: a device on the rail that can have a part of its own (set_area_part); an ordinary terminal gives up the part of its area. In a block only the first terminal can be one"),
        params: &[STRIP, param("ids", Kind::Ids, tr_const!("Ids of the terminals (see get_strip)")), optional("main", Kind::Bool, tr_const!("Main terminals (default); false: ordinary ones"))],
        run: set_main_terminals,
    },
    CtxSpec {
        name: "set_area_part",
        help: tr_const!("Gives the area that begins at a terminal a terminal part, which counts once and whose function templates the terminals of the area fill in strip order, never one of the next area; the terminal becomes a main terminal. get_strip lists the areas with the templates still open and the terminals without one"),
        params: &[
            STRIP,
            param("id", Kind::Int, tr_const!("Id of the main terminal (see get_strip)")).range(1, i64::MAX),
            param("part", Kind::Str, tr_const!("Part number of a terminal part; empty: the area has the parts of the strip")),
            optional("designations", Kind::Bool, tr_const!("Give the terminals of the area the connection point designations of the function templates they fill; replaced lists what they had (default false)")),
        ],
        run: set_area_part,
    },
    CtxSpec {
        name: "list_area_parts",
        help: tr_const!("Lists the terminal parts of the project and the built-in catalog that fit the area from a terminal to the next main terminal: a function template for each terminal with enough connection points, PE for a PE terminal; open is what stays free. For set_area_part"),
        params: &[STRIP, param("id", Kind::Int, tr_const!("Id of the main terminal (see get_strip)")).range(1, i64::MAX), optional("all", Kind::Bool, tr_const!("Also the terminal parts that do not fit, with the reason"))],
        run: |c, a| list_area_parts(c.project(), a),
    },
    CtxSpec {
        name: "set_terminals_open",
        help: tr_const!("Opens or closes disconnect, switching and fuse terminals of a strip: the sides of an open one are separate nets in the drawing, the lists and the terminal reports; protection, cable sizing, loads and short circuit are calculated with it closed"),
        params: &[STRIP, param("ids", Kind::Ids, tr_const!("Ids of the terminals (see get_strip)")), param("open", Kind::Bool, tr_const!("Open; false: closed again"))],
        run: set_terminals_open,
    },
    CtxSpec {
        name: "swap_terminal_sides",
        help: tr_const!("Swaps the external and internal side of terminals against the setting of their strip (external_side of set_strip); a second time takes it back. The terminal diagram, the terminal connection diagram and the order by external cables follow"),
        params: &[STRIP, param("ids", Kind::Ids, tr_const!("Ids of the terminals (see get_strip)"))],
        run: swap_terminal_sides,
    },
    CtxSpec {
        name: "number_terminals",
        help: tr_const!("Numbers the terminals of a strip by rule: start, step, prefix and suffix, the sequence, and what becomes of letters, the levels of a block and N and PE terminals; jumpers, blocks and the order stay"),
        params: &[
            STRIP,
            optional("ids", Kind::Ids, tr_const!("Ids of the terminals to number (see get_strip); without them all")),
            NUMBER_SCHEME,
            NUMBER_START,
            NUMBER_STEP,
            NUMBER_PREFIX,
            NUMBER_SUFFIX,
            NUMBER_SEQUENCE,
            NUMBER_LETTERS,
            NUMBER_LEVELS,
            NUMBER_N,
            NUMBER_PE,
            NUMBER_OPEN,
            NUMBER_GAPS,
            NUMBER_SORT,
            NUMBER_BY_PART,
        ],
        run: number_terminals,
    },
    CtxSpec {
        name: "list_member_numberings",
        help: tr_const!("Lists the numbering schemes of terminals and pins of the project and its standards: the rule of each and the standard it comes from (general: the project's own)"),
        params: &[],
        run: |c, _| Ok(member_numberings(c.project())),
    },
    CtxSpec {
        name: "set_member_numbering",
        help: tr_const!("Adds or changes a numbering scheme of terminals and pins, a library item: the rule number_terminals and number_plug_pins take with scheme. What is not given stays as in the scheme, in a new one as in a numbering 1 to n; nothing is renumbered. With remove it removes the scheme"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scheme")),
            NUMBER_START,
            NUMBER_STEP,
            NUMBER_PREFIX,
            NUMBER_SUFFIX,
            NUMBER_SEQUENCE,
            NUMBER_LETTERS,
            NUMBER_LEVELS,
            NUMBER_N,
            NUMBER_PE,
            NUMBER_OPEN,
            NUMBER_GAPS,
            NUMBER_SORT,
            NUMBER_BY_PART,
            optional("remove", Kind::Bool, tr_const!("Remove the scheme instead")),
        ],
        run: |c, a| c.beside_pages().edit(|p| set_member_numbering(p, a)),
    },
    CtxSpec {
        name: "renumber_jumpers",
        help: tr_const!("Changes nothing: jumper numbers follow the strip order by themselves (kept for older scripts)"),
        params: &[STRIP],
        run: |c, a| c.edit(|p| renumber_jumpers(p, a)),
    },
];

fn add_strip(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let tag = openecraft_core::ops::add_strip(prj, a.req("strip"))?;
    Ok(json!({ "strip": tag }))
}

fn add_spare_terminal(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let strip = strip_tag(prj, a);
    let label = panel::refitting(prj, &strip, |prj| strips::add_spare(prj, &strip))?;
    Ok(json!({ "strip": strip, "terminal": label, "spares": prj.strips[&strip].spares }))
}

fn generate_terminals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let count = int_in(a, "count", 1, i64::from(strips::MAX_SPARES))?.unwrap_or(1) as u32;
    let pattern = Pattern::read(a.req("designations"), count, a.flag("single"))?;
    let strip = strip_tag(ctx.project(), a);
    if a.flag("dry_run") {
        let prj = ctx.project();
        if existing(prj, &strip).is_err() {
            if let Some(problem) = openecraft_core::ops::new_strip_problem(prj, &strip) {
                return Err(problem);
            }
        }
        return Ok(json!({ "strip": strip, "generated": terminal_gen::plan(prj, &strip, &pattern)? }));
    }
    ctx.edit(|prj| {
        let made = panel::refitting(prj, &strip, |prj| terminal_gen::generate(prj, &strip, &pattern))?;
        let mut out = get_strip(prj, a)?;
        out["generated"] = json!(made);
        Ok(out)
    })
}

fn kind_code(k: JumperKind) -> &'static str {
    k.code()
}

/// The strip the parameter `strip` names: a stored tag as it is (one with blanks around it, as an old file or an
/// import may keep it), else the trimmed one.
fn strip_tag(prj: &Project, a: &Args) -> String {
    let raw = a.req("strip");
    if strips::strip_tags(prj).iter().any(|t| t == raw) { raw.to_string() } else { raw.trim().to_string() }
}

fn existing(prj: &Project, strip: &str) -> Result<(), String> {
    if strips::strip_tags(prj).iter().any(|t| t == strip) {
        Ok(())
    } else {
        Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No terminal strip {}", strip)))
    }
}

fn list_strips(prj: &Project, _: &Args) -> Result<Value, String> {
    let list: Vec<Value> = strips::strip_tags(prj)
        .into_iter()
        .map(|tag| {
            let layout = strips::strip_layout(prj, &tag);
            let terminals = strips::terminals(prj, &tag).len();
            json!({ "strip": tag, "terminals": terminals, "blocks": layout.iter().filter(|e| matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_))).count(), "length_mm": layout.iter().map(|e| e.width).sum::<f32>() })
        })
        .collect();
    Ok(Value::Array(list))
}

fn get_strip(prj: &Project, a: &Args) -> Result<Value, String> {
    let strip = &strip_tag(prj, a);
    existing(prj, strip)?;
    let an = Analysis::build(prj);
    // The terminals on no page yet by their keys: the id to place each with.
    let unplaced = strips::unplaced_terminals(prj, strip);
    let unplaced_id = |r: &strips::Row| unplaced.iter().find(|t| r.terminal.is_none() && t.key == r.label).map(|t| t.id);
    // Where else a distributed terminal is drawn (F08.9).
    let drawn = prj.pieces();
    let pieces = |r: &strips::Row| -> Vec<Value> {
        let places = r.terminal.as_ref().and_then(|t| drawn.get(&t.id)).into_iter().flatten();
        places.map(|&(page, sym)| json!({ "id": prj.pages[page].symbols[sym].id, "page": prj.pages[page].name })).collect()
    };
    let terminals: Vec<Value> = strips::rows(prj, strip, an.drawn(prj), &an.open)
        .into_iter()
        .map(|r| {
            json!({
                "terminal": r.label, "id": r.terminal.as_ref().map(|t| t.id), "key": r.terminal.as_ref().map(|t| t.key.clone()), "level": r.level, "jumper": r.jumper, "spare": r.terminal.is_none(), "unplaced_id": unplaced_id(&r), "type": r.terminal.as_ref().map(|t| strips::terminal_type(prj, &prj.pages[t.page].symbols[t.sym])), "open": r.terminal.as_ref().is_some_and(|t| prj.pages[t.page].symbols[t.sym].opened), "sides_swapped": r.terminal.as_ref().is_some_and(|t| prj.pages[t.page].symbols[t.sym].sides_swapped), "external": r.external,
                "internal": r.internal, "potential": r.potential, "location": r.location, "function_text": r.function_text, "pieces": pieces(&r)
            })
        })
        .collect();
    let layout = strips::strip_layout(prj, strip);
    // The blocks on the rail by the keys of their terminals, bottom level first.
    let blocks: Vec<Vec<&str>> = layout.iter().filter(|e| matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_))).map(|e| e.designations()).collect();
    // The terminals stand on the rail in the order of the blocks.
    let mut own = strips::own_parts::blocks(prj, strip).into_iter().map(|b| b.own);
    let rail: Vec<Value> = layout
        .iter()
        .map(|e| {
            let kind = match &e.kind {
                ElementKind::Terminal(_) => "terminal",
                ElementKind::Spare(_) => "spare",
                ElementKind::EndBracket => "end_bracket",
                ElementKind::EndPlate => "end_plate",
            };
            let block = matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_)).then(|| e.kind.title());
            json!({ "kind": kind, "block": block, "terminals": e.designations(), "part": e.part, "own_part": matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_)) && own.next().unwrap_or_default(), "width_mm": e.width })
        })
        .collect();
    let jumpers: Vec<Value> = strips::strip_jumpers(prj, strip)
        .into_iter()
        .map(|j| {
            json!({
                "number": j.number, "kind": kind_code(j.kind), "level": j.level, "part": j.part, "length": j.length_text(), "span": j.span,
                "broken": j.broken, "problem": j.problem_text(strip)
            })
        })
        .collect();
    // The links of the jumpers by the keys of the terminals they join; a lone one names its terminal twice.
    let list = strips::terminals(prj, strip);
    let key = |id: u64| list.iter().find(|t| t.id == id).map(|t| t.key.as_str());
    let links: Vec<Value> = prj.strips.get(strip).map(|d| d.links.iter().map(|l| json!({ "a": key(l.a.symbol), "b": key(l.b.symbol), "kind": kind_code(l.kind) })).collect()).unwrap_or_default();
    let left_out: Vec<&str> = prj.strips.get(strip).into_iter().flat_map(|d| &d.left_out).map(|r| r.report().name()).collect();
    let areas: Vec<Value> = strips::areas::areas(prj, strip)
        .iter()
        .map(|x| {
            let keys = |list: &[strips::Terminal]| list.iter().map(|t| t.key.clone()).collect::<Vec<_>>();
            json!({ "main": x.main, "part": x.part, "terminals": keys(&x.terminals), "templates": x.templates, "open": x.open(), "without_template": keys(x.beyond()) })
        })
        .collect();
    let main_terminals = !prj.strips.get(strip).is_some_and(|d| d.no_main_terminals);
    let problems = strips::level_problems(prj, strip);
    let pe_rail = prj.strips.get(strip).is_some_and(|d| d.pe_rail);
    let same_number = prj.strips.get(strip).is_some_and(|d| d.same_number);
    let external_below = prj.strips.get(strip).is_some_and(|d| d.external_below);
    Ok(json!({ "strip": strip, "terminals": terminals, "rail": rail, "blocks": blocks, "jumpers": jumpers, "jumper_links": links, "main_terminals": main_terminals, "areas": areas, "level_problems": problems, "pe_rail": pe_rail, "same_number": same_number, "left_out_of": left_out, "external_side": if external_below { "bottom" } else { "top" } }))
}

fn set_terminal(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let strip = strip_tag(prj, a);
        let terminal = a.req("terminal").trim().to_string();
        let id = a.int("id").map(|v| v as u64);
        let list = strips::terminals(prj, &strip);
        // Given the symbol, by its designation or key; else by the key of a terminal.
        let found = list.iter().find(|t| match id {
            Some(id) => t.id == id && (t.label == terminal || t.key == terminal),
            None => t.key == terminal,
        });
        let Some(found) = found.cloned() else {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No terminal {} on strip {}", terminal, strip)));
        };
        let (level, jumper) = (int_in(a, "level", 1, 9)?, int_in(a, "jumper", 0, u32::MAX.into())?);
        // The level of the symbol given by its id, else of all symbols of the key; an upper
        // level puts them on a block (`strips::set_symbol_level`). Jumpers belong to the key of
        // the terminal.
        panel::refitting(prj, &strip, |prj| {
            if let Some(l) = level {
                if id.is_some() {
                    strips::set_symbol_level(prj, &strip, found.page, found.sym, l as u8)?;
                } else {
                    strips::set_key_level(prj, &strip, &found.key, l as u8)?;
                }
            }
            // The jumper goes to the key after the change of level.
            let key = prj.terminal_key(&prj.pages[found.page].symbols[found.sym]);
            if let Some(j) = jumper {
                strips::set_jumper(prj, &strip, &key, j as u32);
            }
            Ok::<(), String>(())
        })?;
        get_strip(prj, a)
    })
}

fn set_terminal_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let list = strips::terminals(prj, &strip);
        let mut ids = a.ids("ids");
        for name in a.str("terminals").unwrap_or_default().split(',').map(str::trim).filter(|n| !n.is_empty()) {
            let before = ids.len();
            ids.extend(list.iter().filter(|t| t.key == name).map(|t| t.id));
            if ids.len() == before {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No terminal {} on strip {}", name, strip)));
            }
        }
        let whole = a.flag("whole_strip");
        if whole != ids.is_empty() {
            return Err(tr("Name the terminals (terminals or ids) or set whole_strip, not both").into());
        }
        let db = super::devices::accessory_db();
        let part = a.str("part").map(str::trim).filter(|p| !p.is_empty());
        if let Some(number) = part.filter(|n| openecraft_core::parts::find_part(prj, Some(&db), n).is_none()) {
            return Err(super::devices::unknown_part(Some(prj), number, None));
        }
        let others = panel::set_terminal_part(prj, &db, &strip, (!whole).then_some(&ids[..]), part)?;
        let mut out = get_strip(prj, a)?;
        // Terminals without a part of their own that took the new one as that of the strip.
        out["also_changed"] = json!(others);
        Ok(out)
    })
}

fn set_jumper_kind(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let number = int_in(a, "jumper", 0, u32::MAX.into())?.unwrap_or_default() as u32;
        let kind = match a.req("kind").trim().to_ascii_lowercase().as_str() {
            "plug_in" | "plugin" => JumperKind::PlugIn,
            "saddle" => JumperKind::Saddle,
            "wire" => JumperKind::Wire,
            "busbar" => JumperKind::Busbar,
            other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown jumper kind: {}", other))),
        };
        strips::set_jumper_kind(prj, &strip, number, kind).map_err(|e| crate::coded(crate::ErrorKind::NotFound, e))?;
        get_strip(prj, a)
    })
}

fn jumpers_from_drawing(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let kind = JumperKind::ALL.into_iter().find(|k| Some(k.code()) == a.str("kind")).unwrap_or(JumperKind::Saddle);
    ctx.edit(|prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let conns = Analysis::build(prj).connections;
        let lines: Vec<Value> = drawn_jumpers::make(prj, &conns, &strip, kind)
            .iter()
            .map(|d| json!({ "terminals": [d.terminals[0].key, d.terminals[1].key], "jumper": d.why.is_none(), "reason": d.why.as_ref().map(|w| w.text()) }))
            .collect();
        let mut out = get_strip(prj, a)?;
        out["drawn"] = json!(lines);
        Ok(out)
    })
}

/// The reports a list of their names gives.
fn strip_reports(names: &str) -> Result<std::collections::BTreeSet<StripReport>, String> {
    let one = |name: &str| StripReport::ALL.into_iter().find(|r| r.report().name() == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown report: {}", name)));
    names.split(',').map(str::trim).filter(|n| !n.is_empty()).map(one).collect()
}

fn set_strip(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let labels: Vec<String> = strips::terminals(prj, &strip).into_iter().map(|t| t.label).collect();
        let spares = int_in(a, "spares", 0, i64::from(strips::MAX_SPARES))?;
        let left_out = a.str("left_out_of").map(strip_reports).transpose()?;
        let order: Option<Vec<String>> = a.str("order").map(|o| o.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect());
        if let Some(unknown) = order.iter().flatten().find(|o| !labels.contains(o)) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No terminal {} on strip {}", unknown, a.req("strip"))));
        }
        // Spare terminals and a new order change the blocks of the strip, which a placed strip
        // follows; accessories leave it as long as it is.
        if let Some(n) = spares {
            panel::refitting(prj, &strip, |prj| prj.strips.entry(strip.clone()).or_default().spares = n as u32);
        }
        let data = prj.strips.entry(strip.clone()).or_default();
        if let Some(auto) = a.value("automatic_accessories").and_then(Value::as_bool) {
            data.manual_accessories = !auto;
        }
        if let Some(rail) = a.value("pe_rail").and_then(Value::as_bool) {
            data.pe_rail = rail;
        }
        if let Some(same) = a.value("same_number").and_then(Value::as_bool) {
            data.same_number = same;
        }
        if let Some(side) = a.str("external_side") {
            data.external_below = side == "bottom";
        }
        if let Some(reports) = left_out {
            data.left_out = reports;
        }
        if let Some(main) = a.value("main_terminals").and_then(Value::as_bool) {
            panel::refitting(prj, &strip, |prj| prj.strips.entry(strip.clone()).or_default().no_main_terminals = !main);
        }
        if let Some(order) = order {
            panel::refitting(prj, &strip, |prj| strips::set_order(prj, &strip, &order));
        }
        get_strip(prj, a)
    })
}

fn move_terminal(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        // As written: an empty designation is one; without `before` the end.
        panel::refitting(prj, &strip, |prj| strips::move_before(prj, &strip, a.req("terminal"), a.str("before")))?;
        get_strip(prj, a)
    })
}

fn move_terminals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let target = target(a)?;
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        panel::refitting(prj, &strip, |prj| member_order::move_terminals(prj, &strip, &a.ids("ids"), target))?;
        get_strip(prj, a)
    })
}

fn sort_strip(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let by = SortBy::ALL.into_iter().find(|b| b.key() == a.req("by")).unwrap_or_default();
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        // Only the cables need the connections.
        let conns = if by == SortBy::Cable { Analysis::build(prj).connections } else { Default::default() };
        panel::refitting(prj, &strip, |prj| member_order::sort_strip(prj, &conns, &strip, by));
        get_strip(prj, a)
    })
}

fn join_terminals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let levels = int_in(a, "levels", 2, 9)?.map(|n| n as u8);
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let n = panel::refitting(prj, &strip, |prj| terminal_join::join(prj, &strip, &a.ids("ids"), levels, a.flag("falling")))?;
        let mut out = get_strip(prj, a)?;
        out["joined"] = json!(n);
        Ok(out)
    })
}

fn split_terminals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let n = panel::refitting(prj, &strip, |prj| terminal_join::split(prj, &strip, &a.ids("ids")))?;
        let mut out = get_strip(prj, a)?;
        out["split"] = json!(n);
        Ok(out)
    })
}

/// The most connection points a terminal can be given by hand.
const MAX_POINTS: i64 = 100;

fn optimize_terminals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let options = optimize_options(ctx.project(), a)?;
    let run = |prj: &mut Project| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let an = Analysis::build(prj);
        panel::refitting(prj, &strip, |prj| terminal_optimize::optimize(prj, &PartsDb::default(), (&an.netlist, &an.connections), &strip, &a.ids("ids"), &options))
    };
    let told = |done: &Optimized, out: &mut Value| {
        out["optimized"] = done.made.iter().map(|m| json!({ "id": m.id, "key": m.key, "was": m.was, "drawings": m.drawings, "points": m.points, "part": m.part, "changed": m.changed })).collect();
        out["jumpers_made"] = json!(done.new_jumpers);
        out["order_changed"] = json!(done.sorted);
        out["left_out"] = done.left.iter().map(|l| json!({ "id": l.id, "key": l.key, "reason": l.why })).collect();
    };
    if a.flag("dry_run") {
        let mut copy = ctx.project().clone();
        let mut out = json!({ "strip": strip_tag(&copy, a) });
        told(&run(&mut copy)?, &mut out);
        return Ok(out);
    }
    ctx.edit(|prj| {
        let done = run(prj)?;
        let mut out = get_strip(prj, a)?;
        told(&done, &mut out);
        Ok(out)
    })
}

fn optimize_options(prj: &Project, a: &Args) -> Result<Options, String> {
    let given = |name: &str| a.value(name).and_then(Value::as_bool);
    let parts = [("part", Class::Normal), ("part_n", Class::N), ("part_pe", Class::Pe), ("part_shield", Class::Shield)];
    let standard = Options::default();
    Ok(Options {
        parts: parts.into_iter().filter_map(|(name, class)| Some((class, a.str(name)?.trim().to_string()))).filter(|(_, n)| !n.is_empty()).collect(),
        points: int_in(a, "points", 1, MAX_POINTS)?.map(|n| n as usize),
        keep_designations: given("keep_designations").unwrap_or(standard.keep_designations),
        keep_points: given("keep_point_designations").unwrap_or(standard.keep_points),
        unite: given("sort_connected").unwrap_or(standard.unite),
        unite_pe: given("sort_pe").unwrap_or(standard.unite_pe),
        rule: numbering(prj, a)?,
    })
}

fn renumber_strip(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let n = panel::refitting(prj, &strip, |prj| strips::renumber(prj, &strip));
        let mut out = get_strip(prj, a)?;
        out["renumbered"] = json!(n);
        Ok(out)
    })
}

fn set_main_terminals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let main = a.value("main").and_then(Value::as_bool).unwrap_or(true);
        panel::refitting(prj, &strip, |prj| strips::areas::set_main(prj, &strip, &a.ids("ids"), main))?;
        get_strip(prj, a)
    })
}

fn set_terminals_open(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        strips::set_opened(prj, &strip, &a.ids("ids"), a.flag("open"))?;
        get_strip(prj, a)
    })
}

fn swap_terminal_sides(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        strips::swap_sides(prj, &strip, &a.ids("ids"))?;
        get_strip(prj, a)
    })
}

fn set_area_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let id = a.int("id").unwrap_or_default() as u64;
        panel::refitting(prj, &strip, |prj| strips::areas::set_part(prj, &strip, id, a.req("part")))?;
        let had = if a.flag("designations") { area_parts::take_points(prj, &strip, id)? } else { Vec::new() };
        let mut out = get_strip(prj, a)?;
        if a.flag("designations") {
            out["replaced"] = had.iter().map(|(id, was)| json!({ "id": id, "was": was })).collect();
        }
        Ok(out)
    })
}

fn list_area_parts(prj: &Project, a: &Args) -> Result<Value, String> {
    let strip = strip_tag(prj, a);
    existing(prj, &strip)?;
    let area = area_parts::area_from(prj, &strip, a.int("id").unwrap_or_default() as u64)?;
    let wanted = area_parts::wanted(prj, &area);
    let (mut fitting, mut others) = (Vec::new(), Vec::new());
    for p in openecraft_core::parts::group_choices(&prj.parts, None, "Terminals").into_iter().filter(|p| strips::is_terminal_part(p)) {
        match wanted.fits(p) {
            Ok(open) => fitting.push(json!({ "part": p.number, "description": p.description, "open": open })),
            Err(why) => others.push(json!({ "part": p.number, "description": p.description, "reason": why })),
        }
    }
    let keys: Vec<&str> = area.terminals.iter().map(|t| t.key.as_str()).collect();
    let mut out = json!({ "strip": strip, "terminals": keys, "part": area.part, "parts": fitting });
    if a.flag("all") {
        out["not_fitting"] = json!(others);
    }
    Ok(out)
}

fn number_terminals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let rule = numbering(ctx.project(), a)?;
    edit_unreleased(ctx, |prj| {
        let strip = strip_tag(prj, a);
        existing(prj, &strip)?;
        let an = Analysis::build(prj);
        let changes = panel::refitting(prj, &strip, |prj| member_numbers::number_terminals(prj, &an.netlist, &an.connections, &strip, &a.ids("ids"), &rule))?;
        let mut out = get_strip(prj, a)?;
        out["numbered"] = numbered(&changes);
        Ok(out)
    })
}

fn renumber_jumpers(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let strip = strip_tag(prj, a);
    existing(prj, &strip)?;
    let n = strips::renumber_jumpers(prj, &strip);
    let mut out = get_strip(prj, a)?;
    out["renumbered"] = json!(n);
    Ok(out)
}

#[cfg(test)]
mod tests;
