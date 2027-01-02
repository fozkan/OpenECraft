# Plugins

OpenECraft is extended through the `openecraft-api` crate. A plugin adds

| Extension | What it is | Editor | Command line / MCP |
| --- | --- | --- | --- |
| Command | function on the project with typed parameters, returns JSON | *Plugin commands* pane (*Plugins* tab: every command by plugin with a search; favorites, in the order *Move up* / *Move down* in the pane give them, recently used commands and a menu per external plugin on the tab; a form for the parameters, whose required `page`, `id` and `ids` the page shown and its selection fill in; the properties of a symbol show its item id) and the command search | a command / tool of its own |
| Check | adds issues to the project check | *Messages* pane | `check` |
| Report | table generated from the project, or one that depends on the project (`reg.report_source(…)`), or a code step of report definitions (`reg.report_step(…)`) | *Reports* pane, report pages and report blocks | `report --kind <name>` |
| Exporter | file generated from the project | *File › Export* | `export --format <name>` |
| Importer | project file of another program, read as a new project | *File › Import › Import project of another program…* and *File › Open* | `import_project` |
| Merger | file of another system whose records are imported into the open project, shown as a proposal first | *File › Import › Import into open project* | `import_into` |
| Prompt | task for an AI assistant, written from the project and its parameters | `/name` in the *AI assistant* pane | `list_prompts`, `get_prompt`; MCP `prompts/list`, `prompts/get` |
| Ribbon button | button with a title in a group that starts a command of the same plugin (`Registry::ribbon_button`) | *Plugins* tab | listed by `plugins` |

An importer reads the bytes of a file and answers with a project of its own and, in
sentences, what the file holds and the project does not (`Registry::importer`, with the
file extensions it reads); the front ends choose it by the extension of the file. The
parameters of an importer (`Registry::importer_with`) are what the user may choose: the
editor asks for them before the import, the command line takes them as `--options`. An
importer can also say what to know about a file before it is imported
(`Registry::notes`): the editor shows these sentences above the parameters, the command
line with `import_project --inspect`. An importer that declares an optional parameter
`manufacturers` of the type `object` gets the changed manufacturers of the parts database in
use (`{ "ACME": "Acme Controls", "GE": null }`) in it; nobody is asked for it. The built-in plugin `project_imports` reads the
projects of Elektroplanung (`.epr`), the project exports of EPLAN (`.epj`) and Visio drawings
(`.vsdx`, `.vdx`); for `.epr` it
also names the sheets that do not fit their page.

A merger (`Registry::merger`) reads a file of another system into records (`interchange::Incoming`: the system, and per record its foreign ID, its key and its fields) and never writes. The host matches each record to an object of the open project, first by the foreign key of the system, then by its key (the device tag), else it is new; a record that matches in more than one way is listed as ambiguous, never guessed. `import_into` shows the proposal (added, changed with the old and the new value, unchanged, ambiguous) and with `dry_run` false makes it one undo step that also records the foreign keys of the new objects. The built-in plugin `project_imports` has `device_list`, a device list as CSV (columns `tag`, `id`, `description`, `part`). Only devices are matched: a record of another `kind` is listed as ambiguous. A merger of a built-in or compiled plugin that brings in other objects compares the file itself (`Registry::own_merger`): it makes the proposal from the project, its analysis, the file and the parameters, and applies the rows chosen from it (`Proposal::ticked` names the rows ticked at first, `eplan_symbols` of `project_imports` reads the symbols of an EPLAN symbol library this way); a value marked as a conflict (changed on both sides since the last exchange) stays unless `import_into` gets `overwrite`. The plugin `integration` registers its connectors this way (`erp`, `pdm`, `plm`, `ecad`, `mcad`, `procurement`, `wiring_machine`, `kicad`, `freecad`, with the parameters `profile` and `date`). Without `merger` a file is read by the first import that reads records, else by the only one that reads it; when several connectors do, `import_into` names them and the preview offers the choice. An import scheme of the project (`set_import_scheme`, `list_import_schemes`, `remove_import_scheme`; *Import scheme* in the preview) reads a file whose columns have other names: the column of the key, of the foreign ID and of each field, each with a conversion, an expression of the format language over the column's `value` (`upper(trim(value))`, `"-" & value`, `regex_replace(value, "^=A1", "")`; an empty value stays empty; steps of older versions such as `trim|upper|prefix:-` are converted into the expression when the scheme is read; a field whose conversion cannot be read or fails is listed with the status `invalid` and its `error` and left out, a key or ID column with such a conversion stops the import), and what happens to an object with a key of the system that the file no longer names (`leave`; `mark`: listed; `delete`: proposed for deletion, done only when chosen); `import_into` takes it as `scheme`. A merger keeps every column of a record as the file names it in `source`, which a scheme reads. The same rows describe two built-in imports that are no mergers: `import_integration` (ERP, PDM, PLM) answers with them in `rows` (a record that matches nothing is ambiguous) and remembers the document numbers of the pages it changes as foreign keys of the connector, so that a page renamed since is found by its number; `import_automationml` with `dry_run` answers with a proposal whose `whole` is true (it is applied as a whole: stations, bus systems, modules) and remembers the ID of each module as foreign key of the system `automationml`, so that a card whose device tag changed is found again. A project has an ID of its own (`ProjectInfo::id`, given to every new project; a project of an older version has none): the GUID of an object in exchange files is derived from it and the object's id (`objectid::guid`, `Project::guid`), so it stays when the object is renamed, and the import finds the object by it without storing a key (`objectid::object_of_guid`), also when it was deleted since (listed as ambiguous). A project folder has the ID of its project (a folder of an older version, whose project has another ID, leaves the project its own, so that exchange files written before keep their GUIDs); *Save as…* to another file, *Copy project* and *New project ID* give the project a new ID, so that the GUIDs of the copy are not those of the original, while a clone, a backup or a working copy keeps them. The system of these IDs is `openecraft` (`interchange::OWN`): the exporter `device_list` writes the device list with them by default (`system` names another system whose keys the file gets, also in an export profile), so that a list edited elsewhere comes back through the merger `device_list` with the system `openecraft`; the AutomationML export gives each module the GUID of its device.

A prompt (`Registry::prompt`) is a frequent task for an AI assistant: its text, for the
model and in English, is written from the project and the parameters the user gives.
The built-in plugin `assistant_prompts` has `review_project`, `fix_errors`,
`explain_page`, `draw_circuit` and `suggest_parts`.

Names are snake_case and unique among all plugins; commands must not take the name of
a built-in tool. Changes a command makes to the project are one undo step: every
front end runs a command as a transaction of the project's operation log (with the
command's name and the front end), a command that fails changes nothing, and the
fixups that follow it (devices following structure boxes and regions, cable glands) are part of
the same step. An external plugin's returned project is recorded as the difference to
the project it was given. A change that cannot be made one undo step (it does not fit the
project as last committed) is refused: the command fails and the project stays as it was. Commands of any plugin can
run as a batch (the tool `batch`, `Plugins::run_batch`): one step for all of them, with the analysis,
the report pages that follow and the writing of a project folder once at the end; when one fails
the whole batch is taken back and the error names its step, counted from 0. With `dry_run`
(`output::preview_batch`) the commands run on a copy with a history of its own: the project and
its history stay as they were, and the answer lists the changes of every object (`changes`) and the
typed ops of the step (`ops`, `output::ops_json`); beyond `output::PREVIEW_LIMIT` it gives the counts only.

A Rust plugin can register a command with `reg.command_ctx(name, help, params, body)`
instead of `reg.command(…)`: the body gets a `Ctx` (`project`, `set`, `create`,
`delete`, `edit`) instead of a `&mut Project`, and what it changes is recorded as typed
operations, so undo and redo keep the ids of what the command created, deleted and moved.
`Command` has a new public field `ctx` (`None` for commands registered by `reg.command`; the
commands of external plugins have one) and is
constructed by the registry; code that builds a `Command { … }` literal must add it.
The table type `builtin::Spec` and `builtin::add_commands` of `openecraft-api` are removed: a
built-in command is a `CtxSpec` entry (`add_ctx_commands`).
`openecraft-cli plugins` lists the loaded plugins, *Tools › Manage plugins* in the
editor enables and disables them (remembered by the editor).

In *Plugins › Manage plugins*, enter a plugin folder containing `plugin.json`, or
a parent folder whose subfolders contain plugins, and click *Load plugins*. The
editor loads them for the current session and remembers usable folders for later
launches. A failed sibling plugin does not prevent remembering plugins that loaded.
`OPENECRAFT_PLUGINS` remains available for environment-based configuration.

## Rust plugins

Built-in plugins live in `crates/openecraft-api/src/builtin.rs` and its submodules and
are compiled into every front end (also the web version): the project checks, reports
and exports of `openecraft-core`, project statistics, panel layout checks, panel
manufacturing, part lifecycle, and one plugin per area of project commands (pages,
sheets, drawing, device boxes, devices, plugs, PLC, potentials, process engineering, single-line
diagrams, tables, engineering, electrical engineering, panel layout, rooms, buildings, lighting, 19-inch racks, routing, field
wiring, wiring, harnesses, integration, languages, library items, structure, regions, properties, configurator, report
blocks, project management). An area lists its commands in a `CTX_COMMANDS` table of
`CtxSpec`s (`builtin/<area>.rs`), bodies that run through a `Ctx`; the command line and the MCP server offer them as tools
next to the session tools of `cli/`. The tools a front end with an open
project runs itself, since they need its undo history, its file or the machine (`undo`, `redo`,
`project_info`, `set_project_info`, `assign_part`, `add_title_block_image`, `batch`, `run_code`), are defined once in
`openecraft_api::output::HOSTED`, and what they change in the project is shared; the MCP server
and the AI assistant of the editor run them on the open project, each change one undo step there, and its
`find_tools` and `describe_tool` name the tools of the headless server it leaves out, with why. The project checks themselves are registry
entries of `openecraft_core::checks` (one `Check` per area, with a snake_case name),
and the registry kinds, parameters and tables are defined in
`openecraft_core::{ext, params, table}`. A plugin implements `Plugin`:

```rust
use openecraft_api::{param, Info, Kind, Plugin, Registry, Table, Text};
use openecraft_core::issue::{Issue, Severity};
use openecraft_i18n::tr_const;

pub struct Spares;

impl Plugin for Spares {
    fn info(&self) -> Info {
        Info { id: "spares".into(), name: Text::Borrowed(tr_const!("Spare parts")), version: "1.0".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command("set_spares", tr_const!("Sets the spare quantity of a part"), vec![param("number", Kind::Str, tr_const!("Part number"))], |prj, args| {
            // change `prj`, return JSON
            Ok(serde_json::json!({ "part": args.req("number") }))
        })
        .check("spares_missing", tr_const!("Spare parts"), |prj, analysis| Ok(vec![Issue::plain(Severity::Info, "nothing missing", None)]))
        .report("spares", tr_const!("Spare parts"), |prj, analysis| Ok(Table::new([tr_const!("Part")])))
        .keywords(["IEC 60300-3-4", "Spares"])
        .exporter("spares_csv", tr_const!("Spare parts (CSV)"), "csv", |prj| Ok(String::new()));
        Ok(())
    }
}
```

`accepts` (after an `exporter_with`) declares the characters the target of the exporter
added last takes in names (`Charset`: `Charset::iec_identifier()` for PLC tags,
`with_max_len`). The exporter maps its names through `charset::Names` and returns them
with the file as `Exported { content, changed }`; the editor shows the changed names after
the export, `export` of the command line and MCP lists them under `changed`, and
`list_exports` names the `accepts` of every exporter.

`own_languages` (after an `exporter_with` with the parameter `exporters::LANGUAGES`) declares that the
exporter added last writes several languages into one file, as the PDF export does. When `languages` names any,
the host hands it the project as it is written instead of translated into the language of the export;
`exporters::languages` reads the names, `translation::with_language` translates into each.

An export profile of the project (`set_export_profile`, `list_export_profiles`,
`remove_export_profile`; under *Export profiles of the project* in File › Export) is an
export with its settings for one target: the exporter, the language, the values of its
parameters as text and the characters the target accepts. `export` takes it as `profile`
(the other parameters given win); an exporter with `accepts` then gets those characters
as the parameter `charset` (the JSON of `accepts`; `interchange::charset_of`) and writes
its names in them instead of its own. Import schemes and export
profiles are library items (`import_scheme`, `export_profile`; `library/general/`): a library
sync takes them from the company's master library (`set_library_master`, `sync_library`), and on
the command line `import_into` and `export` also find one of the master library that the project lacks (the project's of the same name, its own or one of its standards, wins). A standard of the project can hold them too. A folder of an older layout keeps them in its index until
the next save.
An empty `style` or `since` of the profile counts (the built-in style, the last released revision), an empty `page` means
all pages also in the editor, which otherwise gives the page open; other options without a value are dropped.

The drawing exports PDF, SVG, HTML, DXF and DWG take a revision marking of their own:
`style` (a revision style of the project by its name; empty: the built-in one) and `since`
(the revision the changes are marked since; empty: the last released one), the parameters
`openecraft_core::exporters::{REVISION_STYLE, REVISION_SINCE}`. An exporter of a Rust plugin
that draws pages adds the two to its parameters and draws through `exporters::marked`, which
gives it a copy of the project with that marking (`revision::set_marking`, which refuses a
name the project does not have) and an analysis with the changes of the copy
(`Analysis::with_changes`); without them it gets the project and the analysis as they are.
The project and the screen never change. The additions are backwards compatible;
`API_VERSION` is unchanged.

`keywords` are further search terms of the report added last, not translated: the
standards it follows and other names. The *Reports* pane, `list_reports` (`search`)
and the website find a report by every word of the search in its title as shown, its
name or one keyword, ignoring case, spaces and punctuation (`Report::matches`), so
`VDE 0100 600` finds the inspection and test report by `DIN VDE 0100-600`.

Reports that depend on the project come from `reg.report_source(|prj, _steps| …)`: a function that gives them for the project asked about, listed after the fixed reports by `Plugins::reports_of(&prj)` (and found by `Plugins::report_of`) in the *Reports* pane, `list_reports`, `report --kind`, report pages, report blocks and the website. A name a fixed report already has is left out. The built-in plugin `project_reports` publishes the report definitions of the project this way (`forms.report_defs`, roadmap 3.20): `define_report` stores one, `list_report_definitions` lists them and `delete_report` deletes one; a definition runs on the project it is asked for, so its table follows every change of the definition. An external plugin offers them with `"report_source": true` in its answer to `describe`: the host then asks `list_reports`.

A report definition can end in a code step (`ReportDef::code`): `reg.report_step(name, title, |prj, an, table| …)` gets the table of the definition and gives the table shown, for what formats cannot express (diagrams, calculations). The report source of `project_reports` gets the steps of all enabled plugins (`reg.report_source(|prj, steps| …)`), so a step of any plugin serves the definitions of every project; a definition that names a step no enabled plugin has, or whose step fails, gives a table that says so (`Table::failed`: its report blocks keep their pages), never the table without the step. A row with more values than there are columns is refused, a shorter one is filled up. `list_report_steps` lists the steps. An external plugin declares them with `report_steps` in its answer to `describe` and answers the request `report_step`.

A step registered with `reg.report_step` reads everything, so the definition naming it is computed again for every analysis. `reg.report_step_reads(name, title, &[Area::…], |rd, table| …)` declares what the step reads: it gets the table and a `Reader` of those areas (`Layout`, `Parts`, `Pages`, `Rest`, `Netlist`, `Open`, `Connections`, `Index`, `Ends`, `Forms`, `Template`, `Info`, `Printing`, `Routing`, `Field`, `Wiring`, `OpenWires`, `DuctFill`, `Issues`), and the definition's table is kept while the areas of the definition, those of the step and the definition stay as they are. Each registration of a step is another for the queries, so a plugin loaded again never serves a table of its step before. `list_report_steps` gives the areas of such a step as `reads`. An external plugin declares them with `reads` of a step in `report_steps` (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`, as for reports): the request `report_step` then carries the project with only those areas; without `reads`, or with a name the host does not know, the step reads everything. A definition with a step and nothing else (no columns, formats or total row) lists no objects: the step makes the whole table, and only the areas of the step are read. The built-in reports that formats do not give run this way; their functions are steps by the names of the reports (`short_circuit`, `cable_diagram`), which the definitions of a project can name too.

The tables of the reports are queries (`openecraft_core::report_queries`): kept while the
project and the language are as they were. A report added with `reg.report(…)` reads
everything, so its table is computed again for every analysis, as before. A report can
declare what it reads: `reg.report(…).reads(&[Area::Pages, Area::Rest, Area::Netlist], stamp, |rd| …)`
(or `Report::reads` and `Report::areas` of a built-in one) gives a function of a
`Reader`, whose `view(&[Area::Pages, Area::Rest])` is the project with only those areas
(the rest is empty), and `netlist()`, `open()`, `connections()`, `index()`, `ends()`, `routing()` (the 3D routing), `field()` (the field plan), `wiring()` (the virtual wiring of the panel layout), `open_wires()` (the connections it could not route), `duct_fill()` (the fill levels of the cable ducts) and `issues()` (what the checks found) are what the
analysis derived; its table is then kept while those areas, the language and the optional
`stamp` (a number for what the report reads beside them, such as the device models of the
simulation) do not change. A read of an area that was not declared is named by
`Analysis::reports_undeclared`, which the tests of the reports check to be empty. A report whose functions are made anew for every project (a report source) sets `Report::key`, a number for what it computes: the queries then tell it by that number instead of the addresses of its functions, so its table is kept across analyses. A report definition without a code step declares its reads this way: `Area::Pages`, `Area::Rest` and `Area::Info`, and the areas of the analysis its root takes (`Area::Netlist` for nets and PLC channels, `Area::Open` for hoses and tubing, `Area::Index` for PCT loops, `Area::Index` and `Area::Connections` for markers and connection points, `Area::Connections` for connections, terminals, plug pins and cable cores, `Area::Routing` for routes and bundles, `Area::Field` for field cables, `Area::Netlist` and `Area::Open` for terminal strips, none for strip elements; the bonding reads the project alone); its key is the definition itself, so an edit of another definition or of a title block keeps its table. Its `stamp` is that of the settings of this computer (`settings::stamp`), which a format can show. A definition with a code step that declares its reads adds its areas and its registration to the key; with one that does not it reads everything. A table that failed (a plugin without an answer in time, an error) is not kept: the next analysis asks again. The ported built-in reports of `project_reports` run from report definitions shipped with the program (`report_def::shipped`: the PLC assignment list, the tubing / piping list, the PCT loop overview, the terminal, pin, device and cable connection diagrams, the routing and bundle lists, the terminal strip overview and the terminal line-up), declare their reads as the definitions of a project do and keep their names: a definition of a project with one of them is refused, under another name it may show the same rows. Checks are queries the same way: `reg.check(…)` reads
everything and runs for every analysis; `reg.check(…).check_reads(&[Area::Pages, Area::Rest, Area::Netlist], |rd| …)`
(or `Check::reading` of a built-in one) finds the issues through the same `Reader`, and
`Check::declared` compares a slice of the project instead; their issues are kept in the
`CheckQueries` of the session's `QueryDb` while what they read and the language do not
change. `Area::Ends` (the wire ends of the analysis), `Area::Forms`, `Area::Template`, `Area::Info` (the project information) and `Area::Printing` (the layers and revisions a page is printed with, and since which revision changes are marked) serve
reports and checks alike. `Area::Issues` is for reports only: the issues are there after the checks ran, so a report that reads them is asked again when they change. A read of an area a check did not declare is named by
`CheckQueries::undeclared`. A registry
entry is the unit of the query; no front end keeps its own cache beside it. A report of an external plugin declares its reads with `reads` in its entry of `describe`: a list of
`layout`, `parts`, `pages` and `rest`, or of the analysis
`connections` and `nets` ([Connections and nets in requests](#connections-and-nets-in-requests)). The `report` request then carries the project with only those
areas, and the table is kept while they stay; without `reads`, or with a name the host does not
know, the report reads everything. An external plugin has no `stamp`. A check of an external plugin
declares its reads the same way, with `reads` in its entry of `describe`: the `check` request then
carries the project with only those areas, and its issues are kept while they stay.

Texts given as `&'static str` are English catalog entries (`tr_const!`, see AGENTS.md)
and are shown translated. Issues of a check carry either a finished text
(`Issue::plain`) or, like the built-in checks, a catalog entry with its arguments
(`openecraft_core::issue!(Severity::Warning, target, "Cable {} defined {} times", tag, n)`),
which `Issue::message()` renders in the current language; the `check` tool reports the
template as `key` next to the message.

A **letter code scheme** says how the letters of device tags are written: the code of
every object class of `openecraft_core::letter_codes::CLASSES` (`relay`, `contactor`,
`fuse`, `motor`, `cable`, …), further accepted codes after `|`:

```rust
use openecraft_api::LetterScheme;

reg.letter_scheme(LetterScheme {
    name: "company_x".into(),
    title: "Company X".into(),
    description: "Two letters, contactors as KM".into(),
    codes: [("contactor".to_string(), "KM|QA".to_string()), ("relay".to_string(), "KA".to_string()), ("winch".to_string(), "MW".to_string())].into(),
    classes: [("winch".to_string(), "Winch".to_string())].into(),
    one_letter: false,
});
```

A project that chooses the scheme (*Structure management › Letter codes*,
`letter_schemes`) stores it with its codes, so it stays readable without the plugin:
new devices get the first code of their class, the check *Letter codes of the device
tags* reports tags whose letters fit none of the codes (a coarser or finer level counts,
`Q` and `QAA` fit `QA`), and the conversion renames them. A class without a code keeps
the letters of the symbol (only the first one with `one_letter`). The built-in schemes
(IEC 81346-2:2009 with one or two letters, IEC 81346-2:2019, DIN 40719-2) are entries of
the plugin `structure`; `letter_schemes` with `codes` lists the classes.

A scheme can bring classes of its own (`classes`, key → title) with their codes:
devices get them as they get the built-in ones, from the class set for them (property
`device.letter_class`), from a user symbol or from the product group of their part; the
check reports a device of a class the project does not know.

A **numbering scheme** says which segments the item numbers of the project's symbols or
function definitions have (`kind`: `symbol` or `function_definition`):

```rust
reg.numbering_scheme(NumberingScheme {
    name: "company_x_symbols".into(),
    title: "Company X symbols".into(),
    description: "Plant, connection points, count".into(),
    scheme: ItemScheme {
        kind: "symbol".into(),
        segments: vec![
            Segment { key: "plant".into(), name: "Plant".into(), step: 10 },
            Segment { key: "points".into(), ..Default::default() },
            Segment { key: "count".into(), ..Default::default() },
        ],
    },
});
```

`list_numbering_schemes` lists the schemes of the plugins under `offered`, and
`set_numbering_scheme` with `kind` and `scheme` (the name) copies one into the project, so
the project needs the plugin no longer. The segment `points` is compared with the
connection points of the item. A scheme of another kind, without segments, with two
segments of one key or with a step of 0 refuses the plugin.

A **view** is a navigator or list of objects as a definition: the objects of one kind
(`root`, devices so far) that `filter` keeps, grouped level by level, with a text per
column. It is data only; the host evaluates it:

```rust
use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef, ViewLevel};

reg.view(ViewDef {
    name: "devices_by_location".into(),
    title: "Devices by location".into(),
    root: ReportRoot::Device,
    levels: vec![ViewLevel { by: LevelKey::Format("device.location".into()) }],
    ..Default::default()
});
```

A level groups by the structure (`LevelKey::Structure`, as JSON `{"by": "structure"}`), by
the type (`{"by": "type"}`) or by the value of a format (`{"by": {"format": "…"}}`); without
levels the view is a list. `leaf` is the title of an object as a format, `sorts` give the
order, and each of the `inputs` is a text that keeps the objects where one of its formats
(`of`) contains it. The built-in plugin `project_views` brings `devices_by_structure` and
`devices_by_type`, for the pages `pages` and `pages_by_structure` (levels `section`,
`page_tree` and `panel_layout`) and the table `page_list`, and `connections` and `cables` (the cables also by `structure`: `cables_by_structure`). The root `wire_unit` lists the numbering units of the
connections, made from the analysis; a unit is the object `wire:<id>` of its first wire and its
formats read `wire.number`, `wire.points`, `wire.name`, `wire.source`, `wire.target` (the devices of its first connection), `wire.potential`, `wire.color`, `wire.cross_section`, `wire.class`, `wire.cable` and `wire.page`. The views `messages` (root `issue`: the messages of the check by the category of their
check, each the object `issue:<key>` of its finding; names `issue.severity`, `issue.check`, `issue.message`,
`issue.code`, `issue.page`, `issue.object`, `issue.category`, `issue.accepted`) and `comments` (root `comment`:
the comments of the review, `comment:<id>`; names `comment.number`, `comment.status`, `comment.page`,
`comment.author`, `comment.date`, `comment.text`, `comment.done`) are what the Messages pane and the list of the
Review pane show. The views `plc` (root `plc_point`: the channels of the PLC cards, also those no symbol stands
for, by station and rack, and a row for a card without channels; names `channel.card`, `channel.address`, `channel.name`, `channel.terminal`, `channel.kind`, `channel.text`,
`channel.connected`, `channel.location`, `channel.placed`, `channel.symbolic`, `channel.station`, `channel.rack`, `channel.type`; `plc_by_type` groups them by the type of the card), `terminal_strips` (root `strip_terminal`: terminals and
spare terminals; `strip.tag`, `strip.terminal`, `strip.spare`) and `plugs` (root `plug_contact`: pins and unused
pins of the plug parts; `plug.tag`, `plug.pin`, `plug.connected`, `plug.placed`) are those of the PLC and the
Strips / plugs pane, `plug_sides` (root `plug_side`: a row for each side of a pin; `plug.tag`, `plug.pin`, `plug.side`, `plug.housing`, `plug.contacts`, `plug.connected`,
`plug.potential`, `plug.core`, `plug.function_text`, `plug.location`, `plug.counterpart`, `plug.placed`) is the list of that pane and gives the plug window its columns (a formula such as a `filter` can read these names too: `plug.side = "female" and plug.placed`), and `unplaced` (root `unplaced`: free channels, functions of the parts and defined potentials
without a symbol; `unplaced.kind`, `unplaced.device`, `unplaced.title`, `unplaced.label`, `unplaced.symbol`) that of
the Unplaced pane and the insert center; `harness_items` (root `harness_item`: each harness with its connectors, wires, protections, fixings and parts; `harness.tag`, `harness.kind`, `harness.name`, `harness.text`, `harness.part`, `harness.location`, `harness.number`, `harness.color`,
`harness.cross_section`, `harness.length`, `harness.count`) is that of the Harness navigator, its rows the objects `place:harness_<kind>:<tag>:<designation>`; each of the rows of these views of places is the object `place:<kind>:<tag>:<designation>`, the same before and after
it is placed. A project keeps views of its own (`forms.view_defs`), which `define_view`
stores and `delete_view` deletes; renaming a property rewrites their formats that read it. `Plugins::views_of(&prj)` lists the views of the plugins,
then those of the project (`Plugins::view_of` finds one by name); a name already listed is
left out. `list_views` lists them and `run_view` shows one group of a view: the groups below
it, each with its `path` and its number of objects, and the objects directly in it (from
`offset`, at most `limit`). A `path` given as `group` shows that group. An external plugin
declares them with `views` in its answer to `describe`. A view marked `working_section` is a
working section of the project (`openecraft_core::working_sections`): an exporter that takes the
parameter `exporters::WORKING_SECTION` and gets its pages from `exporters::selected_pages` can be
limited to one.

A **device model** tells the simulation what a placed symbol is in the circuit: the
paths between its connection points (contacts, loads, sources) and what moves its
device. It is a function from the placed symbol to its `Shape`, `None` for a symbol it
does not know:

```rust
use openecraft_api::DeviceModel;
use openecraft_core::parts::FnKind;
use openecraft_core::simulation::{Drive, Path, Shape};

reg.device_model(DeviceModel::new("beacons", "Beacons of company X", |_, symbol, _| {
    let lamp = Shape::new(FnKind::Signal, vec![Path::Load { a: 0, b: 1 }], Drive::None);
    (symbol.sym == "x_beacon").then(|| Shape { power: Some(12.0), voltage: Some(24.0), ..lamp })
}));
```

The simulation asks the model registered last first, so a plugin can replace what a
built-in model makes of a symbol (plugin `simulation`: `contacts`, `switches`,
`protective_devices`, `loads`, `sources`, `passing_devices`). `power` (W) and `voltage`
(V) stand in where the project has no data of the device. The command `simulate`, the
check *Simulation scenarios*, the reports of the simulation and the tool
`simulation_step` build the circuit with the models of all enabled plugins.

## External plugins

An external plugin is a program in any language in a folder of its own:

```
my_plugin/
  plugin.json
  main.py
```

```json
{
  "id": "my_plugin",
  "name": "My plugin",
  "version": "1.0",
  "description": "What it does",
  "api": 1,
  "run": ["python3", "main.py"]
}
```

`plugin.json` may also say `"graphics": false`: no entry of the plugin reads the drawings of the pages unless it says otherwise (`graphics` of `describe`, below).

The folders containing plugin folders are given in the environment variable
`OPENECRAFT_PLUGINS` (separated like `PATH`) for the editor and the command line, or
with `openecraft-cli --plugins <folder>`. Plugins that are programs are not
available in the browser, [WASM plugins](#wasm-plugins) are.

### Install, update and uninstall

`openecraft-cli plugin install` puts an external plugin into the folder of the installed plugins, which the editor and
the command line load at every start:

```bash
openecraft-cli plugin install https://github.com/owner/repo/my_plugin
openecraft-cli plugin list --check true
openecraft-cli plugin update my_plugin
openecraft-cli plugin uninstall my_plugin
```

- **Source.** A Git repository (`https://`, `ssh://`, `git@host:…` or a path on this computer), a folder or a ZIP
  archive (`https://….zip` or a file). A folder of the repository follows its name on GitHub or after `.git/`;
  otherwise name it with `--folder`. git must be installed for a repository.
- **Version.** Of a repository the tag of the highest version is installed (`v1.2.3` or `1.2.3`, no previews such as
  `v2.0-beta`), without such tags the default branch; `--version <tag>` chooses a tag. `plugin update` takes the next
  higher one, without an id for all plugins; `--check true` only asks. A folder or an archive counts as newer when the
  `version` in its `plugin.json` differs.
- **Safety.** Installing starts nothing of the plugin: its files are copied, without hooks and submodules, and its
  `plugin.json` is read. Once you trust it ([Trust](#trust)) it is loaded: a program runs with the rights of
  the user, a [WASM plugin](#wasm-plugins) in a sandbox.
  An id that is not snake_case, a path that leaves the source, a symbolic link and an address with a password are
  refused. An AI agent (MCP) can list the installed plugins, not change them.
- **Files.** An update replaces the whole folder of the plugin: it must not keep data of its own there. The folder is
  `plugins` in the data folder of this computer (Windows: `%LOCALAPPDATA%\OpenECraft\data`), or the one in the
  environment variable `OPENECRAFT_INSTALLED_PLUGINS`.

The tools are also called `plugin_install`, `plugin_list`, `plugin_update`, `plugin_uninstall` and `plugin_trust`.

The Plugins pane of the editor does the same: type the source and choose Install, Check for updates shows a button for each newer version, and Uninstall removes a plugin. A plugin just installed starts with Load plugin or at the next start; an update of a loaded plugin loads the new version at once.

### Trust

An external plugin that is a program has all your rights: it can read, change and send all files you have access to. The
command line therefore loads no external plugin before you said that you trust it. Until then a note names the plugin, and everything else works
as usual:

```bash
openecraft-cli plugin trust my_plugin
openecraft-cli plugin trust my_plugin --digest <digest>
openecraft-cli plugin trust my_plugin --digest <digest> --decline
```

The first line shows the plugin without starting it: who it says its author is, where it came from, the command line it
starts, what it may do, the key that signed it and its digest. The second trusts these files, the third declines them; a
plugin declined is not asked about again. The answer can be changed the same way. A [WASM plugin](#wasm-plugins) needs an
answer too, but it starts no program: it runs in a sandbox without files and network, and the question shows which of its
`capabilities` it declares: to read the open project, to change it too, or neither.

- **The answer is for the digest**, that is for the names and contents of all files: after an update or any other change the
  command line asks again.
- **`--plugins <folder>`** counts as the answer for that one command, which suits a plugin you are developing. The folders of
  `OPENECRAFT_PLUGINS` and the installed plugins need an answer.
- **Where it is kept:** in `trusted-plugins.json` in the data folder of this computer, never in a project.
- **An AI agent (MCP)** can neither answer nor name a file in the folders of the plugins or the file of the answers,
  whatever `OPENECRAFT_MCP_ROOT` says. An agent that runs commands on this computer by itself is not held back by this.

The editor asks in a window when it starts or when you load a plugin, with the same facts; its buttons take a click only after
a second. The answers are the same file, so a plugin trusted in the editor also runs on the command line. The Plugins pane
lists the plugins not started: **Answer…** opens the question again, also after a no, and **Do not trust any more** takes a
loaded plugin out. The AI assistant and other agents connected to the editor can neither answer nor open the question.

### API versions

`api` in `plugin.json` is the lowest API version the plugin runs with, `api_max` (optional) the highest one it supports:
`"api": 1, "api_max": 2`. A host outside the range refuses the plugin when it is installed, updated or loaded, with a
message that names the range; the version installed before an update stays. Without `api_max` every later version loads it.

| API version | Changes |
| --- | --- |
| 2 | The order, levels and blocks of the terminals and pins are on their symbols instead of `strips[].order`, `strips[].levels` and `plugs[].order`; the rows of `plugs` have `mate`. A project a plugin written for API 1 answers with is converted. |
| 1 | The first version |

Additions that change nothing for an existing plugin do not raise the version; they are described with the data they concern.

### Signatures

`author` in `plugin.json` names who made the plugin; it is only a claim. A signature shows that the files are the ones
the owner of a key signed:

```bash
openecraft-cli plugin key company.key
openecraft-cli plugin sign my_plugin --key company.key
```

`plugin key` writes a new secret key to the file and answers the public key. Keep the secret key out of the plugin and
of every repository. `plugin sign` writes `plugin.sig.json` into the folder of the plugin: an Ed25519 signature over the
names and contents of all its files. Sign last, after every
change. In a Git repository the last commit is signed, because that is what gets installed: commit the changes, sign, then
commit `plugin.sig.json` and set the version tag. A working copy with other line endings or ignored files does not match
that signature itself.

A plugin whose files do not match its signature is not loaded, and a signed plugin whose files change while it is loaded
stops until it is loaded again; so it must not write into its own folder. Symbolic links cannot be signed. A signature
alone does not make a plugin trusted. An AI agent (MCP) can neither make keys nor sign.

The first entry of `run`, also of a PLC gateway, is the program. Given by a relative path (`bin/tool`) it must be a file in
the folder of the plugin, or the plugin is not loaded; `..` does not lead out of it. A bare name (`python3`) is searched in
`PATH`, and an absolute path is taken as it is: both lie outside the plugin, so its signature says nothing about them.
`plugin sign` refuses a command line with a relative path that contains `..`.

### Plugins of a company

A company chooses plugins for all its computers in the file `plugins.json` beside the settings file that
`OPENECRAFT_COMPANY_SETTINGS` names. They are installed and start without a question:

```json
{
  "plugins": [
    { "id": "house_rules", "source": "https://github.com/acme/openecraft-plugins", "folder": "house_rules", "version": "1.4" },
    { "id": "sap_export", "source": "plugins/sap_export", "digest": "<digest>" }
  ],
  "keys": [{ "name": "ACME", "key": "<public key>" }]
}
```

- **`digest`** names exactly these files; `plugin trust <id>` shows the digest of an installed plugin. Without it an entry needs
  the exact `version` of its `plugin.json` and the signature of one of the `keys`. Of a repository the tag of that version
  (`1.4` or `v1.4`) is installed.
- **`source`** is what `plugin install` takes, or a path from the folder of the file. Without it the plugin may start, but is
  not installed by itself.
- **The company decides:** another version of a plugin named here is refused, also a signed one, and the answer of the user does
  not count for it. A plugin signed with one of the `keys` starts on every computer, also when it is not named.
  The same holds for a WASM plugin loaded from a ZIP file, also for one kept from an earlier session: when its key
  is withdrawn, or the company no longer names it, it asks at the next start and does not run before you said yes.
- **When it is installed:** the editor does it beside the window after its start, the command line before a command that uses
  plugins. A plugin that cannot be fetched within a minute gives a note; what is installed stays.
- **When the file cannot be read** (the folder is away, or one entry is wrong), nothing of it counts: a note says so, and its
  plugins ask like any other.
- **Who may change it** is decided by the rights on the folder: whoever can write the file can start programs on every computer.
  AI agents (MCP) cannot name it, and a project cannot hold such entries.

### Protocol

For every request OpenECraft starts the program (`run`, in the plugin folder), writes
one JSON object to its stdin and reads one JSON object from its stdout, both in UTF-8
(`LC_MESSAGES` holds the language of the editor, such as `de`; Python is started with `PYTHONUTF8=1` and `PYTHONIOENCODING=utf-8`; where `python3` is
not installed, as on Windows, `python` is started instead). Every request
has `"api": 2`, a `method` and `lang`, the code of the language the host writes its texts in (`en`, `de`, `fr`, …), for texts a plugin writes in the language of the user. An answer `{"error": "message"}` (or a non-zero exit
code, with the message on stderr) is an error. An error answer may name its kind with an optional `code`, one of the codes of the [command line](command-line.md#error-codes-and-the-log-file) (`{"error": "No pump P9", "code": "not_found"}`); the host passes it on to the command line, the MCP server and the editor, and an unknown or missing code is `failed`. A Rust plugin names it with `openecraft_api::coded(ErrorKind::NotFound, message)`, a front end reads it with `openecraft_api::kind_of`; `API_VERSION` stays the same. `project` is the project as in a
`.oec` file. A program that has not answered after 5 minutes is stopped and the request
fails. A program runs with the rights of the user, a [WASM plugin](#wasm-plugins) in a sandbox: load only plugin folders you trust.

Requests also include `project_features`, an array advertising model support in the
running host (`PROJECT_FEATURES` in `openecraft-api`); each is described with the data
it concerns, for example `directional_pin_contacts`, `explicit_wire_junctions`,
`directed_junction_paths`, `fluid_port_roles`, `wire_hide_labels` and
`scoped_connections`; with `simulation_scenarios` the project keeps the scenarios of the
simulation (`simulation.scenarios`). Importers can require features before returning a changed
project; using a separate updated CLI does not give an older editor these features.

| Request | Answer |
| --- | --- |
| `{"method": "describe"}` | `{"commands": [{"name", "help", "params": [{"name", "kind", "required", "help"}], "effect", "needs_project", "graphics", "right"}], "checks": [{"name", "title", "explanation", "scope", "pages", "reads": ["…"], "graphics", "trade"}], "reports": [{"name", "title", "keywords": ["…"], "reads": ["…"], "graphics"}], "exporters": [{"name", "title", "extension", "params", "accepts", "own_languages", "graphics"}], "importers": [{"name", "title", "extensions": ["…"], "params", "notes"}], "mergers": [{"name", "title", "extensions": ["…"], "params"}], "letter_schemes": [{"name", "title", "description", "codes": {"<class>": "QA\|FC"}, "classes": {"<class>": "<title>"}, "one_letter"}], "numbering_schemes": [{"name", "title", "description", "kind": "symbol", "segments": [{"key", "name", "step"}]}], "views": [{"name", "title", "root": "device", "filter", "levels": [{"by"}], "leaf", "sorts": [{"format", "descending"}], "columns": [{"header", "format", "width"}], "inputs": [{"name", "label", "of": ["…"]}]}], "prompts": [{"name", "title", "help", "params", "graphics"}], "device_models": [{"name", "title", "symbols": ["…"], "kind", "drive", "latching", "paths": [{"type", "a", "b"}], "power", "voltage"}], "ribbon": [{"command", "title", "group"}], "panes": [{"name", "title", "help"}], "symbols": [<user symbol>], "events": ["changed", {"event": "changed", "areas": ["…"], "kinds": ["…"], "objects": ["…"], "interval", "edits", "own"}], "report_source", "report_steps": [{"name", "title", "reads": ["…"]}], "translators": [{"name", "title", "help"}], "gallery": [{"key", "name", "description", "class", "format"}], "record_kinds": [{"name", "title", "version", "fields": {"<name>": {"title", "type", "merge"}}}], "operations": [{"name", "title", "help", "params", "effect", "graphics", "right", "changes": ["…"]}], "property_editors": [{"name", "title", "keys": ["…"], "dialog", "graphics"}], "before_removal": [{"name", "title", "kinds": ["…"], "graphics"}], "plc_gateways": [{"name", "title", "run": ["…"], "params"}]}` (`report_source`: the plugin answers `list_reports`; `report_steps`: code steps of report definitions, answered by `report_step`; a host that does not know them ignores them) (all lists optional, `params` of exporters, `keywords` of reports and `scope` of checks too: `"local"` when the findings depend only on the objects asked about and their neighbours, `"global"` (default) when they depend on the whole project, as duplicate names do; a host that does not know `scope` ignores it; `explanation` of a check says what its messages mean and how to fix them, shown with each message in the Messages pane and given by the tools `check` and `list_checks`; `notes` of an importer is `true` when the plugin answers `import_notes`; letter schemes and views are data only, no request follows; `graphics` of a command, check, report, exporter or prompt is `false` for one that reads no drawing, see below; a view the host cannot evaluate, such as one with a format that does not parse, refuses the plugin) |
| `{"method": "command", "name", "params": {…}, "project": {…}}` | `{"result": <any JSON>, "project": {…}}` – `project` only if the command changed it |
| `{"method": "check", "name", "project"}` | `{"issues": [{"severity": "error" \| "warning" \| "info", "message", "page": <page index>, "item": <item id>, "objects": [<id>, …], "parts": ["<part number>", …], "discriminator", "fix": {"title", "command", "args"}}]}` – `page` / `item` / `objects` / `parts` / `discriminator` / `fix` optional; `page` alone points at the page, a page the project does not have at nothing. `objects` names further objects of the message and `discriminator` tells messages about the same objects apart: both make its key, by which an accepted message is found again (without `discriminator` the text tells them apart). `parts` gives the numbers of the project's parts the message is about: the part tree marks them and a click on a message without a page opens the first. `fix` offers a quick fix: the command `command` of the plugins with its `args`, offered as `title` in the Messages pane and given by the tool `check`. A check that declares `"pages": true` in `describe` is local and is asked with `"pages": [<page index>, …]` by a run on some pages, in one request: it answers with the issues on those pages (the host keeps only those) |
| `{"method": "report", "name", "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page": <page index>, "item": <item id>}]}` – `targets` optional, one per row (`null`: none): where the row leads, a link on the report page and in the PDF; `item` optional, a page the project does not have leads nowhere |
| `{"method": "list_reports", "project"}` | `{"reports": [{"name", "title", "keywords": ["…"], "reads": ["…"]}]}` – asked only of a plugin with `"report_source": true`: the reports it offers for this project, each run with `report` like a fixed one; a name a fixed report already has, or one that is not snake_case, is left out, and an error lists none |
| `{"method": "report_step", "name", "headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths": [1.0], "sum_rows": 1, "not_summed": [<column>], "tag_columns": [<column>], "device_link_columns": [<column>], "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths", "sum_rows", "not_summed", "tag_columns", "device_link_columns"}` – asked only of a plugin with `report_steps`: the table of a report definition that names the step, translated headers, `targets` one per row (`null`: none); the answer is the table shown, read like the answer to `report`; `widths` (relative column widths), `sum_rows` (how many of the last rows are totals, not data), `not_summed` (columns whose value there is no sum), `tag_columns` (columns of device tags) and `device_link_columns` (columns whose tags link to their devices) are optional: left out, those of the request stay when the headers are the same |
| `{"method": "pane", "name", "project"}` | like `report`: the table the pane shows |
| `{"method": "event", "event": "changed", "revision", "pages", "enclosures", "areas", "everything", "steps": [{"seq", "kind", "origin", "command"}], "objects": {"<change>": {"<object>": [<id>, …]}}}` | `{"commands": [{"command", "args"}]}` of a plugin that `edits`, otherwise any answer; an `error` is shown, the change stays |
| `{"method": "events", "event": "changed", "since", "events": [{"revision", "pages", "enclosures", "areas", "everything", "steps", "objects"}]}` | any answer; an `error` comes with the next event, and the events are sent again with the next request |
| `{"method": "before_removal", "name", "removed": {"<object>": [<id>, …]}, "project"}` | `{"refuse": "…"}` when the objects must not be deleted, anything else when they may |
| `{"method": "property_choices", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"choices": [{"value", "title"}]}`: the values to choose from; `title` is shown instead of the value |
| `{"method": "property_form", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"title", "fields": […]}`: the dialog of an editor with `"dialog": true`; `fields` as `params` of a command |
| `{"method": "property_value", "name", "objects": ["device:-K1"], "key", "value", "project", "fields": {…}}` | `{"value": "…"}`: the value the filled-in `fields` of the dialog give; an error stays in the dialog |
| `{"method": "apply", "name", "params": {…}, "project"}` | `{"records": [{"id", "kind", "fields": {…}}], "deleted_records": [<id>, …], "project": {…}, "result": <any JSON>}` – changes to records of its kinds and, if it changed more, the project; all of it optional |
| `{"method": "export", "name", "params": {…}, "project"}` | `{"content": "file content", "changed": [{"from", "to"}], "left_out": ["…"]}` (text; `changed` optional: the names the plugin changed because the target does not take them, as declared by `accepts` of `describe` (`{"extra": "_", "replacement": "_", "unicode", "max_len", "no_leading_digit", "collapse"}`); the front ends show them; `params` holds what the front end passed: by convention `page`, the name of one page, and `file`, the file name; `charset`, the characters of an export profile, to an exporter with `accepts`; `languages` to an exporter with `own_languages`: it translates by itself, so when this names languages the project comes as it is written, not in the language of the export; `left_out` (optional) says in sentences what the file lacks, which the front ends show too) |
| `{"method": "import", "name", "params": {…}, "data": "<base64>"}` | `{"project": {…}, "left_out": ["…"]}` – `data` is the content of the file, base64 encoded; `left_out` (optional) says in sentences what the file holds and the project does not; an element of a page (or a page) that cannot be read is left out and named there too, a project that cannot be read without its pages is refused |
| `{"method": "import_notes", "name", "data": "<base64>"}` | `{"notes": ["…"]}` – only asked of an importer described with `"notes": true`: what to know about the file before it is imported, in sentences; a sentence may be followed by lines of details (after `\n`), which the editor lists below it |
| `{"method": "merge", "name", "params": {…}, "data": "<base64>"}` | `{"system": "…", "records": [{"kind": "device", "foreign": "…", "key": "…", "fields": {"description": "…", "part": "…"}, "source": {"<column>": "…"}}], "left_out": ["…"]}` – only asked of a merger listed under `mergers`; `source` (optional): the columns of the record as the file names them, read by an import scheme; `left_out` (optional) as for `import`; a record whose `kind` is not `device` is listed as ambiguous and not imported |
| `{"method": "prompt", "name", "params": {…}, "project"}` | `{"text": "the request for the model"}` – only asked of a prompt of `describe` |
| `{"method": "translate", "name", "lines": ["…"], "source", "target"}` | `{"translations": ["…", null]}` – only asked of a translator of `describe`: one translation per line, in the order of `lines` (`null`: none); the request holds the lines and the language codes, never the project |

A ribbon button of `ribbon` is data: the `command` of the plugin it starts (one the plugin
describes, or the plugin is not loaded), its `title` (default: the name of the command) and
its `group` (default: the name of the plugin). The editor shows the buttons in the Plugins
tab of the ribbon; `plugins` lists them. No request follows.

A pane of `panes` is a table of the open project: its `name`, `title` (default: the name)
and `help` (what it shows). The editor shows it in View › Panes › Plugin panes and asks for it
again after every change of the project (`pane`, answered like `report`); `plugin_pane` reads it
on the command line and in MCP. A built-in plugin adds one with `reg.pane(name, title, help, |prj| …)`.

A symbol of `symbols` is a user symbol as a project file stores it (`UserSymbol`: `key`,
`name`, `library`, `letter`, `prims`, …); its key starts with `user:` and no other plugin has
it. A command that names it as `symbol` (`place_symbol`) puts the definition into the project's
library in the same step, and Add plugin symbols in the Plugins tab adds all of them, so the
project draws them without the plugin. The project keeps its definition: neither a later version
of the plugin nor a symbol of the plugin under a key the project has replaces it, so choose keys
of your own (`user:<plugin>_…`). `plugins` lists their keys. A built-in plugin adds one
with `reg.symbol(…)`.

An event of `events` tells the plugin that the project changed: `changed` is the only one so
far (another name refuses the plugin). It comes after the change is committed, one for a
step, a batch or an undo, from the editor, the command line and MCP alike, and an opened
project is no change. It names what changed, never the values: the hidden ids of the `pages`
and `enclosures`, the other `areas` (`pages`, `layout` or a field of the project), or
`everything`. It carries no project, so that an event is cheap; the plugin reads the project
with its next command. An error the plugin answers is shown and the change stays. The editor
does not wait for the plugin: what changes while it runs is one event after it. The command
line and MCP wait. A program that has not answered an event after 30 seconds is stopped. A built-in
plugin adds a handler with `reg.on_change(name, |prj, event| …)`, which reads the project and
cannot change it.

An entry of `events` may also be an object, `{"event": "changed", "areas": ["layout"]}`: the
plugin is then told only of those areas, `pages` (the page ids and the list of pages), `layout`
(the enclosure ids and the panel layout) or the name of a field (`devices`, `parts`,
`structures` …), and gets no event for a change without them; an event of `everything` comes
to every plugin. `steps` lists the steps of the log that made the change, oldest first: `kind`
(`do`, `undo` or `redo`), `origin` (`editor`, `cli`, `mcp`, `plugin` or `import`) and
`command` (empty for an edit in the editor). A built-in plugin subscribes with
`reg.on_change_of(name, Subscription::areas(&["layout"]), |prj, event| …)`. A host before it does not know the object
form and refuses the whole `describe`: a plugin that uses it declares `"api": 2` in `plugin.json`,
so that a host before API 2 says it needs a newer OpenECraft. A host before it sends no `steps`;
`API_VERSION` stays the same.

`objects` holds the ids of the objects by kind of change, `created`, `changed`, `moved` (a symbol
placed elsewhere on its page, or an object moved to another page) or `deleted`, and by kind of
object: `page`, `symbol`, `wire`, `text`, `shape`, `dimension`, `image`, `ref_drawing`,
`conn_def`, `cable_def`, `junction`, `structure_box`, `macro_box`, `region`, `device` or `record`. A batch of
1,000 moves is one event with 1,000 ids. When the steps changed objects they do not name (a
merge of a shared project, a level of the structure renamed), the event says `everything`.
`kinds` and `objects` of an `events` entry subscribe to those kinds of change and of object
(each empty for all of them): the plugin is told only of their ids, and of the `areas` it names
beside them; a misspelled name refuses the plugin. Without `kinds` and `objects` the event keeps
all of its `objects`. A built-in plugin subscribes with
`reg.on_change_of(name, Subscription::objects(&["moved"], &["symbol"]), |prj, event| …)`. The objects
on a page created or deleted are listed with it.

An `events` entry with `"interval": 2` (seconds, 1 to 3,600) gathers the events: the plugin
gets one `events` request at most once in that time, with the events in order. Ten quick edits are
one request with ten events. Each step has `seq`, its number in the log; `since` is the last step
the plugin was sent before. A request that fails is sent again with the next events and the same
`since`, so none is lost; its error is shown with the next event. More than 200 events waiting
(the steps the log keeps) become one of `everything`. When the plugin is unloaded or the program
ends, what it gathered is sent at once. A host before it ignores `interval` and sends `event`
requests.

An `events` entry with `"edits": true` lets the plugin answer an `event` with changes: `{"commands":
[{"command": "set_page", "args": {…}}]}`, the steps of `batch`, stored scripts included. They run after
the change as one undo step with the origin `plugin`, on the project as it is by then; their `steps`
name the `cause`: the `plugin` and the `seq` of the step it answered (of a
step of a stored script the `plugin` is its command `script_<name>`, with the `seq` 0 when it was called). Without `edits` an answer has no
effect. The commands do not run when the event has only undone or redone steps or the changes of another
user or program (whose own plugin answers them), and not when something was undone in the meantime. The editor
waits with them until a drag ends. They are held to the rights of the user and the limits of a stored script; one that
fails takes back the whole answer and is shown. The plugin is not told of steps it made this way unless
the entry says `"own": true`; after eight answers to one another the plugins are stopped with a
message. `edits` and `interval` exclude each other. A built-in plugin adds such a handler with
`reg.on_change_edit(name, Subscription::default(), |prj, event| Ok(vec![…]))`. A host before it ignores
`edits` and `own`.

Parameter kinds: `str`, `int`, `num`, `bool`, `ids` (list of item ids), `points`
(list of `[x, y]` in mm), `object` (JSON object), `list` (JSON array; a host before it
does not know it). `required` defaults to `true`. A parameter may also declare
`values` (the fixed set a text may take), `minimum` and `maximum` (of a number)
and a `default`; the host checks them and shows them in the JSON Schema of the
tool (`enum`, `minimum`, `maximum`, `default`). `file` says whether a `str` parameter
names a file or folder: the MCP server keeps such a file inside `OPENECRAFT_MCP_ROOT`
and reads a relative path from there. Without `file` it goes by the name of the
parameter (`path`, `output`, `folder`, `target`, `base`, `template`, …), so declare
`"file": true` for a file under another name and `"file": false` for a text that is
only called like one. A host before it ignores `file`.

A number beyond the range of a 32-bit float (about ±3.4e38) is refused, at any depth of a
parameter: most fields of a project could not hold it. So is an absurd number under a name that
tells what it measures, at any depth too: over 1,000,000 for `count`, `columns` and `rows`, over
1,000,000,000 for `start` and `step`, beyond ±10,000,000 for sizes and distances (`width`,
`length`, `distance`, …) and beyond ±10,000,000,000 for places (`x`, `y`, `z`, `points`, …). A
number parameter that declares a `maximum` has only that one.

A device model of `device_models` is data: the `symbols` (keys) it stands for, the
`kind` of function as in the parts (`Coil`, `Signal`, `No`, …), the `drive` (`none`,
`hand`, `sensor`, `overload`, `protection` or `coil`: its loads are the coil that moves
the device), `latching` for a device operated by hand that stays where it was put, and
the `paths` between connection points, each given by its index or its designation:
`{"type": "pole", "a": "13", "b": "14", "closes": true}` (a contact, closed while the
device is on, with `"closes": false` while it is off), `{"type": "link", "a", "b"}`
(always conducting), `{"type": "load", "a", "b"}`, `{"type": "source", "plus",
"minus"}` and `{"type": "diode", "anode", "cathode"}` (conducting from the anode to
the cathode only). `power` (W) and `voltage` (V) are taken where the project has no
data of the device. A symbol whose connection points the model does not find is left to the other
models; no request follows.

A command that answers with an error leaves the project unchanged, also in the editor
and the MCP server.

The structure identifiers are in the text form in `project.structures` (`entries` per aspect, as in a structure template file), without the hidden ids of their levels. The host carries the ids over to the project a command answers with, by aspect and identifier; a project answered with `segments` rows works too. An entry may have a `sort_key`, the manual place of the identifier among those of its level (`move_structure`): optional, base-62 characters (`0-9A-Za-z`) not ending in `0`, compared in plain byte order (`"10"` comes before `"2"`); identifiers with a key come before those without, which follow by text, and a level with a key that breaks these rules gets new keys at its next move. A plugin that leaves the keys out keeps the order the host had. An entry may also have a `supplement`, the supplementary field beside the description; one left out or empty stays as the host has it. The same holds for the codes of a page aspect (`page_aspects[].entries[]`). `API_VERSION` stays the same.

Devices and cables are named by their tags in the project a plugin gets: a symbol, wire, connection or cable definition, enclosure, panel item, harness end, cable accessory or side table holds the tag of its device or cable (a connection point `tag:pin`), and the tables `devices`, `strips`, `plugs` and `plc_cards`, the layings of routes and the fluid links are keyed by tag. The ID form in which project files store them since format 2026.12.27 (`{"id": 17}`, `~17`) never reaches a plugin; the hidden ids stay in `device_ids`. The host binds the texts of the project a command answers with to the devices and cables of those tags. `API_VERSION` stays the same.

The number of a connection is on its definition points, `conn_defs[].number` (and `fixed`), the source. For plugins written before, the host also puts it on every wire of the connection in the project it sends, `wires[].number` (and `number_fixed: true` where it is set by hand): a mirror, not stored with the project. A wire number a command answers with as it got it changes nothing; a changed one becomes the number of its connection, whichever of its wires carries it (of several changed wires of one connection, the last); an empty one takes no number away. `API_VERSION` stays the same.

The order of the terminals of a strip and of the pins of a plug is on their symbols, `pages[].symbols[].sort_key` (roadmap 2.21): a key as those of `structures` are, a symbol without a key ranks by its designation among the keyed ones. `strips[].order` and `plugs[].order` are gone; a project a plugin written for API 1 answers with them has them turned into keys. `API_VERSION` is 2 from this change on. The level of a terminal of a multi-level block is `pages[].symbols[].level` (2 to 9; missing: 1), and `block` the hidden ID of the terminal whose block it stands on (missing: none); `strips[].levels` is gone too and is turned into levels and blocks the same way.

Report blocks (roadmap 2.33): `report_blocks[].id` is the hidden ID of a block and `pages[].report.block_id` the block a page belongs to; `pages[].report.block` still holds the name of that block. A plugin that knows only the names goes on working: in the project it answers with, a `block` it changed to the name of another block (or emptied) decides over `block_id`, and a block written without its `id` is the one of that name in the project that was sent. `API_VERSION` stays 2.

The jumpers of a strip are links between its terminals, `strips[].links` (roadmap 2.21): each has the ends `a` and `b` (`symbol`, the id of the terminal's symbol, and `point`, the id of its connection point, left out for the whole terminal) and `kind` (`PlugIn`, `Saddle`, `Wire` or `Busbar`, left out for `PlugIn`). Terminals joined by links are one jumper; the number `get_strip` shows is counted 1 … n in strip order and is not stored. `strips[].jumpers` and `strips[].jumper_kinds` (jumpers by number) are read from older projects and from a plugin's answer and turned into links. `API_VERSION` stays 2.

A revision keeps the whole project of its release in `revisions[].project` (without revisions and review), and a state of the project kept by hand is a revision with the `state` `checkpoint`, which locks no pages and takes no revision index (#1178). `baselines` is gone: a project a plugin answers with `baselines` has them turned into revisions. `API_VERSION` stays 2.

The numbering schemes of the revision index are `revision_marking.index_schemes` (roadmap F19.4), library items of the kind `revision_index_scheme`: each has a `name` and `elements`, a separator (`{"kind": "separator", "text": "Rev. "}`) or the one counter (`{"kind": "counter", "characters": "AKS", "width": 2, "filler": "0"}`, numeric without `characters`). `revision_marking.index_scheme` is the library ID of the scheme the project uses; empty, the index counts as before (A, B, ... Z, AA). `API_VERSION` stays 2.

The look of the revision markers is `revision_marking.marker` (#1362): `hidden` (true: no triangle with the revision index, also where the revision style puts one), `color` (`[r, g, b]`, absent: the colour of the style's mark) and `size` (the height in mm; 0 or absent: 3.8). `set_revision_marking` sets them with `marker` (bool), `marker_color` (`#rrggbb`, empty clears) and `marker_size` (1.5 to 20, 0 the default) and reports them as `marker` (`shown`, `color`, `size`). `edit_revision` (`revision`, `date`, `author`, `description`) corrects a revision or checkpoint in any state; `delete_revision` (`revision`) deletes one in any state: a released one takes back `info.revision` to the last released one left and `revision_marking.since` when it named it. A cover page with the page property `page.cover_layout` = `own` draws no built-in title, description and box: `edit_cover_layout` (`page`) puts them on the page as texts and a rectangle and sets the property, `copy_page_template` (`name`, `new_name`) copies any page template, a built-in one too, into the project (a cover sheet with the built-in layout gets the same items). The additions are backwards compatible; `API_VERSION` is unchanged.

Property values are SI (#1211): the built-in numbers with a unit (`device.rated_power` in kW, lengths in mm, times in ms, temperatures in °C …) are quantities, kept in `property_rows` in the SI unit of their group and no longer in the `values` of their object. `get_properties` gives `value` in SI (`"5500"` for 5.5 kW) and `unit`, that SI unit (`"W"`; `null` for a property that is no quantity); `display` stays in the unit of the property (`"5.5 kW"`). `set_properties`, `set_project_defaults` and the `values` of a region take a number in SI or a number with a unit (`"5.5 kW"`). An area also takes and shows wire sizes: `"14 AWG"`, `"2/0 AWG"`, `"250 kcmil"`. Every other stored built-in value is a row of `property_rows` too (#1211, step a2) and no longer an entry of `values`: numbers and yes / no values typed, other values and a text that does not read as its type (`"007"`) as text. Only the values the model reads without the project stay in `values` (`page.explicit_wire_junctions`, `page.use_drawn_wire_targets`, `page.cable_per_connection`, `function.cable`, `function.connection_scope`, `function.unused_pins`, `function.plc_*`). `API_VERSION` stays 2.

Every page of `project` has a `kind`: `"Schematic"`, `"Cover"`, `"Overview"`,
`"Graphic"` or `"Document"`, and for a page that shows something of the project, what
it shows: `{"Report": "terminal_diagram"}` (a report by its name in `list_reports`,
also one of a plugin), `{"Mounting": 12}` and `{"Drilling": 12}` (the id of the
enclosure). A project OpenECraft cannot read is refused with the place of the mistake
(`pages[2].kind.Report: invalid type: unit variant, expected newtype variant`).

A report page of a plugin report is computed whenever it is drawn: in the editor and in
every export (PDF, SVG, DXF, DWG, the PDF of an archive) of a host that has loaded the
plugin. Where the plugin is not loaded, the page shows its frozen table (`report.frozen`
of the page) if it has one, otherwise a note that the report is not available. A frozen
table keeps where its rows lead in `links`: per row `[<page id>, <item id>]` (item 0:
the page) or `null`.

A command that builds a set of pages fills the start page of a new project (its only
page, a schematic page without content; `openecraft_core::ops::blank_page` in Rust)
and keeps its name, instead of adding a page beside it. The pages it adds take names
the project does not have yet: the check warns about a page name used twice.

`effect` of a command says what it does: `read` (it only reads: the project stays as it
is), `add` (it only adds to the project) or `change` (it may change, replace or remove
what is there; the default). The MCP server passes it on as the annotations of the
tool (`readOnlyHint`, `destructiveHint`), by which a client decides whether to ask its
user before a call; a plugin in Rust says it with `.effect(Effect::Read)` after
`reg.command(…)`; `.scope(Scope::Local)` after `reg.check(…)` says that a check reads
only what it is near, and `Check::declared(name, title, read, run)` makes a check that
runs again only when its slice of the project (what `read` returns) changes; `.check_reads(areas, run)`
after `reg.check(…)` makes one that runs again only when those areas change. The title of a tool is its name as words (`set_spares`: *Set spares*).

`needs_project` of a command is `false` for one that reads no project, only data of its own
(the shipped library, as `library_items` does): the editor (without an open project), the command line and
the MCP server run it before a project is open, on an empty project that is then thrown away;
the default is `true`. Only a command with the effect `read` may say so: a plugin that declares
it for another command is refused when it is loaded, so that no change is lost without a word.
A plugin in Rust says it with `.without_project()` after `reg.command(…)` and `.effect(Effect::Read)`.

`right` of a command names the right per function it needs besides the right to change what it changes
(roadmap 4.11): `edit_library`, `edit_parts`, `generate`, `release` or `export`; a plugin in Rust says it with
`.right("edit_library")` after `reg.command(…)`. Every command runs under the rights of the user on the open project
(`Plugins::set_rights`, a shared project: given by the project server): a missing right, or a step that changes a page
without `edit_pages` or project data without `edit_project`, is refused with the error kind `refused` and the project
stays as it was, in the editor, on the command line and in MCP alike. Reading needs no right per function, except
`export`. Review records and inspection results need `review` or a right to edit, and starting, releasing
or removing a revision (also with `start_revision`) needs `release`.

Whatever the rights, a step of a plugin completes no release and no safety sign-off, also when a person starts the command in the
editor ([programs and AI agents](features/revisions-and-review.md#programs-and-ai-agents)): it is refused with the error kind
`refused`, and what it changes of the check settings is recorded under the id of the plugin. The host reads the ops of the
step (`openecraft_core::signoff`), so a plugin declares nothing for it. `agents`, `agent_changes` and `suggestions` of
`check_settings` in the project are written by the host.

`graphics` of a command, check, report, export or prompt of `describe` is `false` for one that reads no drawing
(the `document`, `shapes`, `dimensions`, `images` and `ref_drawings` of a page): its requests then get `project`
in the engineering form, every page without these five fields, also the pages of `revisions` and of their `project` and
the switched-off ones of `model_options`, so that a project folder, which reads the drawing of a page only when it is needed,
reads none for it. `"graphics": false` in `plugin.json` is the default of every entry of the plugin,
also of its panes, report steps and report source, which have no `graphics` of their own; without either,
an entry gets the whole project, as before. A page of the project a command answers with keeps the drawing of the
page sent with its `id` (switched off or not); a page answered under a new `id` is a new page and keeps none, while the page
of the old `id` is deleted with its drawing. A revision answered stands for the one sent with its `name`
(in their order where names repeat), else, when renamed, for the next one sent that no name took; its pages and those of its `project` keep the
drawings of that one's pages only. The pages of a revision the command adds keep those of the project.
With `"graphics": false` the command answers its pages without drawings, and a drawing answered for a page sent
without one is an error, since it would replace a drawing the plugin never saw: every page is sent without one, so
such a command cannot add a shape, dimension or image to a page that exists, even one with nothing drawn, only to a
page it adds; a command that draws on existing pages says `"graphics": true` or leaves the field out. Otherwise a
page keeps the drawing sent where its drawing is that one, compared by the hash of its graphics file, and a drawing
answered for a page replaces the one sent. A command that changes one field of a page of a project folder writes one
page file. `API_VERSION` stays the same.

The lists of a page (`symbols`, `wires`, …) and `pages` hold what is in effect. The items of a switched-off option of
`model_options` are in `switched_off` of their page, each with its `index` in the full list and the `item`, and
switched-off pages in `switched_off_pages` of `model_options`. A plugin that does not work on options answers both as it
got them.

Every built-in command with the effect `change` takes the parameter `start_revision` (`openecraft_api::START_REVISION`, in the
description of the command): when the change would edit released pages, the host starts the next revision for exactly
those pages and runs the command again, in the same undo step; without it the command fails with an error that names the
pages and the parameter. A command refuses released pages with `openecraft_core::model::released::Refusal` (its `refuse()`
is the error text); a plugin in Rust or an external plugin gets the parameter only when it declares it itself.
The host refuses the step of any command, also of a plugin, that changes a released page and leaves it released.

Scoped check runs (a page, the selection, a structure node, a device, only the accepted
messages; tool `check`) run a local check with an entry for some pages only on the pages of the
scope, in one call: `Check::on_pages(run)` or `.check_pages(|prj, analysis, pages| …)` after `reg.check(…)`
give that entry, `Plugins::check_run(prj, analysis, &CheckRun { … }, previous)` runs a scope.
Every other check runs whole, and only its issues on the pages or objects of the scope are
kept: an issue lies in the scope by its page or by any of its objects (its item and `objects`);
an issue without a page or objects lies in no scope but the whole project.

A check names its trade with `Check::of_trade("fluid")` or `.check_trade("fluid")` after `reg.check(…)`, an external
plugin with `"trade"` in `describe` (`electrical`, `fluid`, `process`, `installation`, `mechanical`; empty, the
default: every trade). A check scheme that keeps some trades only (`set_check_scheme_trades`) does not run the checks
of the others; a check of no trade runs under every scheme. `list_checks` names the trade of each check.

`describe` is asked once when the plugin is loaded; checks run after every change of
the project in the editor, so they should answer quickly. The project's check settings
apply to the issues of plugins as well: a check can be switched off by its name, and
its plain messages share the check's name as code (level changes then apply to all of
them) and can be accepted one by one.

Parts may set `symbol` to the key of a project symbol definition. The shared part
placement logic uses that definition in the editor, CLI and MCP. An empty key keeps
the existing template-based selection. `source_data` on parts and symbol
definitions can retain importer identifiers and vendor properties as JSON.
`Project.import_sources` maps stable source IDs to JSON datasets, including records
that have no native editing surface. These fields are optional for older files.

Portable native macro clips may carry `symbol_defs`, an array of project symbol
definitions. Inserting a clip installs missing definitions and renames conflicting
incoming keys, preserving local edits and updating the incoming instances. The
optional `devices` map and `parts` array carry device assignments and catalog records.
Insertion renames device assignments with their instances and installs missing parts
without overwriting local catalog records. `Part.symbol` follows renamed definitions.
Macro previews resolve bundled definitions before consulting the destination project.
The
`insert_macro` command accepts a native macro as a JSON string plus `page`, `x`
and `y`. A macro with `autoconnect` (an EPLAN window macro, which holds no wires)
draws the automatic connections between its own items, which belong to its macro box;
the result counts them in `wires`.
The editor, CLI and MCP expose the same command. Large CLI parameter
objects can be supplied as `--json @parameters.json` to avoid shell argument limits.
A macro may carry `properties`, the user defined property definitions its values use
(optional; older macros have none). When a macro is inserted, the project setting
`accept_properties_from_macros` (`ask`, `always`, `never`) decides whether definitions
the project lacks are merged into its property database (by id, then key, like
`import_property_library`). `insert_macro` follows the setting with `ask` treated as
`always`; only the editor asks. A definition whose id another definition of the project
already has gets a new id. `set_accept_properties_from_macros` (`value`: `ask`,
`always` or `never`; without `value` it reports the setting) changes the setting.
User symbol pins may set `internal: true` for jumper attachment nodes. They still
participate in local bridges but do not appear as physical device endpoints. A wire
passing through an internal pin connects to it; other pins need a wire end there.
`find_shorts` names the wires, symbols and jumpers that join potentials the check reports
as a short circuit; `together` says that all of them have to go to part the potentials.
`list_nets` exposes native membership by symbol ID and zero-based pin index;
its `pins` array contains physical device endpoints. The additional
`connection_points` array includes junction and internal bridge attachment points
that belong to a wired or physical net, without adding device endpoints or empty
nets. Importers can verify paths ending at these points through the same command
in the editor, CLI and MCP.
`bridge_terminals` defaults to true and can be disabled for individual wire runs.
`list_connections` returns physical pin-to-pin wire targets as `from` and `to`
objects containing a symbol ID and zero-based pin index, together with the
potential, conductor number, color, cross section, cable and core. Internal device
bridges retain electrical continuity without creating external manufacturing wires.
User junction symbols may set `directed_junction: true`: their `bridges` then also
describe physical target paths between spaced ports. `set_symbol_junction_paths`
accepts a symbol key and `paths: {"links": [[0, 1], [0, 2]], "directed": true}`;
the symbol editor exposes the same paths. The page property
`page.use_drawn_wire_targets` preserves explicit branches at device connection points
and traces wires through the internal bridges of devices. On such pages and on pages
with explicit junctions, pins of one symbol at the same position count as one attachment.
User symbols can supply `pin_directions`, a map from zero-based pin indices to local
direction masks (up 1, right 2, down 4, left 8). Omitted entries allow every side;
zero disables automatic side contacts. Directions follow instance rotation and
mirroring. Saved wire endpoints always connect. `set_pin_connection_directions`
accepts `symbol`, `pin` and `directions` (`"up,right"`, `"all"` or `"none"`); the
symbol editor exposes the same directions. New automatic wires use these directions.
User symbols can also supply `pin_label_sides`, a map from zero-based pin indices to the
side (`left`, `right`, `above`, `below`, in the symbol's own orientation) that the
automatic placement tries first for the designation of that connection point; other
sides follow where it is taken. `set_pin_designation_side` accepts `symbol`, `pin` and
`side` (one of these or `auto`); the symbol editor exposes the same sides.
User symbols can declare `inputs`, a list of parameters with `name`, `kind` (`bool`, `number` or
`text`), `default` and `values` (the values they take; empty: all). A pin with `when` and a
graphic wrapped as `{"When": {"when": "outlets >= 2", "draw": {…}}}` are there only while this
condition of the format language holds for the values of the placed symbol, which are part of its
key: `user:socket?outlets=3&usb=true`. A condition that cannot be decided shows its element.
`set_symbol_inputs` (`id`, `values`: `{"outlets": 3, "usb": null}`) sets values of a placed symbol,
`define_symbol_inputs` (`symbol`, `inputs`, `pins`, `graphics`) the inputs and conditions of a user
symbol; both refuse to take a connection point away that has a wire. The check `symbol_inputs`
reports missing and wrong values and conditions that do not work.
A user symbol with `retired` (left out when false) is no longer offered: `retire_symbol_definition` (`symbol`, `retired`,
default true) sets it, `list_symbols` leaves it out unless `query` is its exact key or name and then marks it `retired`, and
`list_symbol_replacements` leaves it out like the symbols with more connection points than the placed ones. Every command
still takes its key. `same_category` in `list_symbol_replacements` tells the symbols of the same function category.
The page property `page.explicit_wire_junctions` makes endpoint-to-interior crossings
nonconductive unless a junction connects them, and device ports connect only to
authored wire endpoints. Internal rail attachments and junction ports retain side
contacts. Junction dots and open-end checks use the same rules.
`device_box_roles` adds `SymbolInst.box_role` to device boxes: `extension` adds connection points to
the device of the box's tag, `view` shows connection points it already has and connects them across
pages by device and designation; the default `device` is left out of the file.
`device_box_outline` adds `SymbolInst.outline` (corners `{"x", "y"}` relative to `pos`, before the
rotation; empty for a rectangle, else `size` is the extent) and `SymbolInst.scale_texts` (its texts in the
scale of the page, on schematic pages only) to device boxes; both are left out of the file at their default.
An interruption instance can store `function.connection_scope` in its `values`.
Points connect and cross-reference only others with the same scope and label;
an empty scope retains the existing project-wide behavior. The label stays the
displayed name. This property is editable through the property database in the
editor and the shared CLI/MCP property commands.
User symbols can supply `fluid_ports`, a map from zero-based pin indices to
`supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`, `suction`, `leakage`,
`measuring` or `passage`. An omitted entry keeps designation-based inference.
These roles survive library copies, portable macros and project serialization;
`list_symbols` exposes them and `set_fluid_port_role` edits or clears an entry
(`role: "automatic"`) through the editor's Plugins pane, CLI and MCP. The symbol
editor also offers the role on the selected fluid connection point.
`FieldKind::TagName` displays the device name without inherited structure while
remaining linked to the instance tag. Plot frames can set `visible: false` when
imported artwork includes its own border and title block; paper geometry remains
available. `ZeroBasedNumbers` is supported for source drawing column labels.
PNG drawing images, including palette images and transparency, export to PDF with
an image soft mask.
`Func::Graphic` keeps decorative artwork outside device identification and netlist
evaluation while retaining editable symbol primitives.

Project symbol definitions can contain an `Image` drawing primitive. It carries a
file `name`, base64 encoded `data`, and four `corners` in
local symbol coordinates, ordered top left, top right, bottom right, bottom left.
The editor and SVG/PDF output apply the symbol's
rotation and mirror to these corners. Existing drawing primitive representations
are supported alongside images.

User symbols can specify a `domain` of `Electrical`, `Fluid`, or `Process`.
Older symbol files default to `Electrical`. Fluid and process connection points
participate in fluid nets, and connecting them to an electrical pin is reported as
a mixed net.

`Field` primitives accept an optional `angle` in degrees using the same convention
as symbol text. Omitting it keeps the historical horizontal-label behavior. Their
`kind` can also be `{"Pin": 0}` (zero-based pin index), which follows the placed
instance's connection designation. A terminal's displayed designation uses `Label`.

The `Auxiliary` function represents an additional device function with electrical
pins and a cross-reference to its main function, without inventing a contact type.
`Junction` has no device tag and connects only the paths listed in its bridges.
Its connection points are local routing nodes and are excluded from device
endpoints in the netlist.

Wires can set `hide_labels: true` when their wire numbers and cable/core labels
are already drawn as separate annotations. Electrical properties and reports stay
available. The wire properties panel and `update_wire` command can restore the
automatic labels; new wires show labels by default.

A complete example is in [`examples/plugins/page_notes`](../examples/plugins/page_notes). [`examples/plugins/measuring_points`](../examples/plugins/measuring_points) keeps records of its own, adds an operation and refuses a deletion.

### WASM plugins

A plugin can also be a WebAssembly module, which runs in a sandbox: it reaches no files, no network, no clock and no random numbers, only the requests it gets. It is one file for every operating system. Its `plugin.json` has `wasm` instead of `run`:

```json
{
  "id": "my_plugin",
  "name": "My plugin",
  "version": "1.0",
  "api": 2,
  "wasm": "my_plugin.wasm",
  "capabilities": ["read_project"]
}
```

`wasm` is the name of a file in the plugin folder that ends in `.wasm`; a signature of the plugin covers it. The requests and answers are those of the protocol above. The module exports its `memory` and two functions: `oec_alloc(len: i32) -> i32` gives the address the host writes a request of `len` bytes to, `oec_request(address: i32, len: i32) -> i64` answers it with the address of the answer in the upper 32 bits and its length in the lower 32 bits. A module that imports anything, WASI included, is refused with the names it asks for. Every request gets a new instance, so nothing stays in memory from one to the next.

`capabilities` names what the plugin may do:

| Capability | Needed for |
| --- | --- |
| `read_project` | every entry whose request carries the project: checks, reports, report steps, exporters, panes, prompts, operations, `before_removal`, `property_editors`, `report_source` and commands without `"needs_project": false` |
| `edit_project` | commands with another `effect` than `read`, operations, `mergers` and events with `edits` |

A plugin that describes an entry without the capability it needs is not loaded, nor is one with a capability the host does not know. A file to import is the one the user chose and needs no capability.

- **`reads` is required** of every check, report and report step (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`): the plugin gets only those parts of the project and of its analysis, and its result is kept until one of them, the language or the plugin changes. In a project folder the findings of its checks are kept from one session to the next too, by the content of the module and of what it was sent: a reopened project asks the plugin only about what changed.
- **Limits:** a module of 16 MB, 3 GB of memory and 250 billion steps per request (counted, not timed: the result is the same on every computer), 30 billion for an event or a property editor and 20 billion for `before_removal`. The sample reads a project of 5,000 pages with all drawings in 110 billion steps and 2 GB, without them in 24 billion and 0.4 GB. A request that reaches a limit fails with a message that names it and is not run again while it stays the same. Checks end when their run is cancelled, `before_removal` after 2 seconds.
- **Not available:** `plc_gateways` and the `interval` of events.
- The web editor loads WASM plugins only, from a file (Manage plugins › Load WASM plugin…): a ZIP archive with `plugin.json` and the module. It keeps them in the browser, and their checks run in a worker of the page. The desktop editor loads such a file too. Before it loads a plugin that is unsigned, or signed with a key nobody confirmed, the editor names its author, its signature and what it may do, and asks whether you trust it; its card names them too. A plugin you trusted is kept and not asked about again, another version of it is. An archive whose signature does not match its files is refused. A kept plugin that does not load any more stays kept until you remove it.

A complete example with its source in Rust is in [`examples/plugins/wasm_sample`](../examples/plugins/wasm_sample).

### CAD drawing coordinates

The CLI/MCP `import_dxf` and `import_dwg` tools return `source_bounds` (`min` and
`max` points in decoded drawing millimetres, Y up) and `page_origin` (the page
position of the source top-left bound), alongside `scale`. For an imported page
point `p`, its source coordinates are `source_bounds.min.x +
(p.x - page_origin.x) / scale` and `source_bounds.max.y -
(p.y - page_origin.y) / scale`. This includes the drawing's unit conversion and
permits external importers to apply an authored viewport. Existing page placement
and parameter defaults remain unchanged.

### EPLAN window macros

The drawing plugin accepts PXF window macro XML with `import_ema` (parameter `xml`). Its result lists native symbol definitions, function types, variant IDs, the macros (`macros`: one for each representation type, with its variants and value sets), and unresolved references. Reimport preserves locally edited definitions. The `place_part` command accepts an optional `variant` symbol key: an imported variant of the part, or any symbol of the project (one drawn or imported from KiCad) whose connection points are those of a function of the part. The CLI and MCP file tool `import_eplan_symbols` reads an EMA, an EDZ, a companion article XML, or a vendor folder with a selected part number; without a part number it imports every window macro below the folder, with one report per file. The symbol library holds no 3D models: a 3D window macro on its own gives its model to the project part named with `part`, otherwise its size is only reported. A 2D window macro does not use `part`.

`import_eplan_symbol_definitions` (drawing plugin) reads the symbol definitions `user:eplan-lib:LIBRARY:NUMBER:VARIANT` of an EPLAN project export (parameter `xml`, the PXF text). `symbols` names them (`IEC_symbol/20/0`, `IEC_symbol/20` for all variants); without it the command reads the masters the project's parts' macros could not map that have no definition yet, and with `refresh` also the project's definitions. Its result lists the `keys` read, the `added` count, the `replaced` keys and the symbols `not_found`. `import_eplan_symbols` passes a project export file to it.

`product_designation_fields` advertises `Prim::Field` kind `{"Product":N}`. It displays the final N product designation levels of the current instance tag, excluding function and location aspects; zero behaves as one. The field updates after renaming and survives symbol-library and project serialization. The symbol editor exposes the level count; plugins use the same serialized primitive through symbol definitions. Hosts without this feature cannot load these field variants.

`function_text_fields` advertises `Prim::Field` kind `"FunctionText"` and the optional user-symbol `default_function_text`. Shared placement initializes the native instance function text from the library default. Fields render the current instance value, including transformed multiline text; the automatic tag block omits a duplicate function text when an explicit field exists. `list_symbols` returns the library default.

`function_part_selection` advertises function-specific assigned-part references. The `function.part_index` property selects a one-based position in the device parts and records its part number in `SymbolInst.values["function.part_number"]`. Removing earlier parts does not change this reference. A removed selected part yields an empty selection, position zero, and a project issue; setting an existing position repairs it, while clearing the position resets automatic first-part selection. `part.*` properties on a function read only its selected part; device properties retain their aggregate behavior. `function.manufacturer` supports an explicit editable override with selected-part fallback, and `function.selection_text` retains authored selection text independently of catalog type numbers. The registered `list_function_parts` command returns every function’s selected part and editable attribute values for batch inspection.

`part_pictures` lists the placeholders of part pictures (`Prim::PartPicture`): their `source` (`{"part": n}`, the n-th part of the device, 1 its main part, or `"function"`, the part of the function), their local `corners` and the file name of the `fallback` image drawn when the part has no picture (null: nothing). The renderer fits the part's picture into them keeping its aspect ratio, upright. `property_blocks` advertises `Prim::PropertyBlock` with ordered `Property(key)`, `Field(FieldKind)` and `Text(value)` rows, local `pos` and `step` vectors, font `size`, horizontal `anchor`, text `angle`, `align` (`Start`, `Middle`, `End`) and optional RGB `color`. The shared canvas/export renderer resolves properties on the original full-tagged function, skips empty values, and flows every line before applying symbol transforms. User-symbol `default_values` initializes editable instance properties during shared placement; `list_symbols` exposes defaults and blocks. The symbol editor supports creation and editing of blocks and default properties.

The `wire_type` project feature preserves conductor construction on `Wire.wire_type`.
`update_wire` accepts `wire_type`; `list_connections` returns it for each physical
connection. The editable connections table appends Wire type after its original
nine columns; connection reports include the same value. Empty means unspecified.

Connection classes (`Project.connection_classes`: `name`, `color`, `cross_section`,
`wire_type`, `description`) give wires shared values without joining their nets. A wire
refers to a class by name (`Wire.class`), a connection definition point gives its
connection the class it holds (`ConnDef.class`); both are empty and left out of the
file when no class is used. A wire's colour and cross-section come from the project
default, then the potential, then the class (the wire's own, else that of a wire joined
to it), then what is set on the wire, a wire joined to it or its definition point, the
nearest winning; renaming or removing a class whose wires lie on released pages is
refused unless `start_revision` is given; `get_page` (`resulting_color`,
`resulting_cross_section`), the wire list, the wire colours on the pages and the colour and cross-section wire labels read them the same way,
and `list_connections` takes the class's `wire_type` where the wire has none. Cable cores
keep the values of their cable. `list_connection_classes` lists the classes with their
number of wires, `set_connection_class` creates or changes one (`new_name` renames it
and its wires), `remove_connection_class` removes one: its wires and definition points
lose the class and take their values from the potential or the default again
(`wires_released`). `update_wire` and `add_connection_definition` take `class` (empty:
none; an unknown name is refused).

The `physical_wire_routes` feature advertises contact-aware conductor tracing.
`list_connections` includes `route_traced`, `kind`, `administration`, `part`, `length`, `color_name`, `description`, `group` and `wires` (native page ID and wire ID).
Each connection also has a `key`, its two connection points sorted, written
`<symbol id>:<pin>-<symbol id>:<pin>` (pin index from 0): exchanging the ends, a
rename and a move keep it, reconnecting an end changes it. The points of a net of three or
more without drawn routes (`route_traced` false) are chained in their order on the pages and
in the enclosures: another device in the net, another order of the pages or another place can
give other pairs, and so other keys. Parallel cable cores between the same two points are
connections with the same key. The object `connection:<key>` names the pair of points; it has
properties only in a report definition with `"root": "connection"` (`from`, `connection.from`, …).
A connection definition point (`ConnDef`) is bound to its line: `line` is the ID of its
wire and `t` the share of the wire's drawn length from its end `a` (0 to 1); `pos` stays beside
them for builds that do not know the binding, and a point without a line is bound by its
place when the project is opened. Moving, stretching, bending or rerouting the wire, splitting it
by an inserted symbol and joining it with a wire in line keep the point on its piece of
the line; a point on no line is reported by the check `orphan_definition_point`.
`targets` is kept in the file, nothing acts on it yet; `fixed` marks a number set by hand.
`place_definition_point` places a point by `line` and `t` (refused outside 0 to 1 or for a
wire not on the page); it takes the values of `add_connection_definition`. With `line` 0
it places a point on no line that pre-plans the connection between `from` and `to`, two
connection points written `<symbol id>:<pin>` (refused for an unknown one or the same one
twice): `list_connections` lists that connection with the values of the point and no
`wires` while no drawn connection has its key, and a point whose connection point is gone
is reported by `orphan_definition_point`. Planning the same connection again
changes its point; a planned point whose connection is drawn is reported by
`conflicting_definition_points`. Automatic numbering does not give its number to
another connection.
`place_definition_points` (`page`, a line of two `points`, not snapped to the grid) places a point on every wire
the line crosses and answers `ids`, `points` (`id`, `line`, `x`, `y`) and `wires_changed`; a point
already there is used again. `update_definition_points` (`page`, `ids`) changes only the values given.
With `number_only` a point gives the number of its connection only (`ConnDef.number_only`): the commands that place or change it take its other
values off and refuse new ones; the wires keep theirs.
The cores of a cable carry connections by key (roadmap 2.29): `assign_core` (`cable`, `core`,
`connection` as the `key` of `list_connections`; without it the core is freed) refuses a
connection another core carries, `set_core_spare` marks a spare core, `add_shield` (`extent`
`all`, `group` with the `cores` it covers, `external`, or `none` for a cable without a shield)
and `remove_shield` edit the shields, and `list_cable_cores` lists cores and shields with their
IDs and ends, and the definition lines of the cable (`lines`). `in_part` of each core and `missing` compare the cores with those of the part (`null`: the part states none).
`show_shield` (`page`, `id` of a definition line, `name`) draws
the shield of that name at the line, `shown` false takes it off. The shield over all cores, or one of extent `none`, tells whether the cable is
shielded and where its shield is connected (`set_cable_shield` writes it); without one the type
and bus of the cable tell. `add_shield` with the opposite of that shield turns it around instead of adding another. `set_shield_point` (`id`, `cable`, optional `shield`) binds a placed symbol `cable_shield` to a shield, whose connection it then draws. The `shielded` and `shield_ends` of an older file become that shield. A pasted cable carries no
connection. The check `cable_cores` reports a core whose connection is not drawn, a connection
carried by two cores, and data or a group shield on a core the cable does not have. Wires keep
their `cable` and `core` until the cores are read instead.
`set_core_values` gives a core its own `color` and `cross_section`, which the connection it carries
reads where its wires set none (empty: the colour its designation names and the cross-section of
the cable). `set_core_pairs` says which cores are twisted with each other: `pairs` gives the pair index of each core in
their order (`1 1 2 2`, `-` for none), `size` groups them (2 for pairs, 4 for star quads; protective conductors and cores left
over are in none). `list_cable_cores` and `list_connections` give it as `pair`, and `cable_cores` reports a pair of one core. A connection definition point asks for a pair with `pair` (`ConnDef.pair`): `reassign_cores` gives `pair` as
the `reason` where no core of it is there, and `list_connections` gives what is asked for as `pair_asked`.
`unused_cores` lists the cores of a cable that carry no connection. `select_line` picks
the part of a cable from a preselection list (`parts`, in order; without it the cable parts
with at least the cross-section of the cable, the nearest one and then the fewest cores first): the first with enough cores for the cores in use and `spares`; a
core whose designation the part lacks takes a free one. `reassign_cores` puts the connections of a cable on cores
of their kind, colour and cross-section (`all`, `dry_run`) and names in `not_fitting` those no core fits.
`standard_cable` (`part`; empty: none) shows and sets the cable whose cores `add_cable_definition` gives the connections it
crosses, without its part and type.
`generate_lines` makes a cable with the
next free tag and one core per connection for each pair of devices whose connections have no
cable (the `connections` given, else those between devices of different locations that are in no harness), with
`dry_run`; the protective conductor takes the core `GNYE`, and a cable definition line is drawn across the wires
unless `draw` is `false`. `pages` limits it to connections on these pages, `devices` takes all connections of these
devices, `per_function` makes a cable for each symbol of a device. A further run replaces what the run before
made (`generated` in `list_cables`) and keeps its tag, part and length; `delete_generated_cables` removes it and
`keep_generated_cables` makes it a manual cable, which no run touches. Cables shown on released pages stay (`released`),
and connections that end on one are only counted (`connections_on_released_pages`).
`number_cables` gives the cables new tags in the order of the drawing, per structure and identifying letters
(`start`, `step`, `keep_existing`: only tags with a question mark, `keep_letters`: on unless `false`, `manual_first`, `by_ends`,
`cables`, `dry_run`); cables of released pages keep theirs (`released`). `cable_selection` shows and sets the preselection list of the project (`list` of objects with
`part` and `max_voltage`, `spares`, `spares_from`), which `select_line` takes too; `select_cable_parts` chooses the
parts of the generated cables from it (`cables`, `manual`: those made by hand too, `dry_run`) and names in
`not_verified` what missing data left uncompared. A cable with `manual_part` (`set_cable`) is left alone.
`cable_end_rules` shows and sets the rules that say which end of a cable is its source (`rules`: objects with
`by`, one of `terminal`, `structure`, `letters` and `tag`, `letters` and `end`; `default`); `set_cable` with
`exchange_ends` turns one cable round, and `list_cables` gives the devices at its `source` and `target`.
`generate_lines` numbers and selects in the same step with `number` and `select`. The check `core_count_mismatch` reports a cable whose number of cores differs from
the cores its part names.
`cable_length_unit` (`unit`: `m` or `ft`) shows and sets the unit the window *Cables* and the reports of cables show lengths in; commands take and give metres.
`voltage` of `add_cable` and `set_cable` is the rated voltage of a cable; `list_cable_voltages` compares it with the potentials of its connections (`status`: `pass`, `fail`, `not_verified`), and so does the check `cable_voltage`.
A line bundles one medium (`media` of `add_cable` and `set_cable`: `cable`, `conduit`, `pipe`, `hose` or
`busbar`). The cores of a pipe or hose line carry hoses, by the `key` of `list_hoses`, and refuse an electrical
connection, as a cable refuses a hose; a hose carried by a core takes the line's tag as its number (`-H1`, with
the core, `-H1:2`, where the line has several). `cable_cores` reports a core on a connection of the other medium.
A harness owns lines (D-AG26): its `lines` (IDs of lines) and its single `wires` (keys of connections no line carries)
replace the `connections` of an older file, which are moved onto them when it is opened. `set_harness_line`
(`harness`, `line`, `remove`) makes a line a member, so that the connections its cores carry are wires of the harness;
`list_harnesses` lists its `lines`. A connection a core carries goes to a harness with its whole line.
`create_harness` (`tag`, or the next free one in `structure`), `edit_harness` (`tag`, `description`, `part`, `length`) and
`delete_harness` make, change and delete a harness; `assign_harness` (`harness`, `connections`) puts connections into it,
each by its two ends (`-S1:13|-K1:A1`) or by its key and separated by semicolons, and with an empty `harness` takes them out.
`place_harness` (`harness`, `enclosure`) lays a harness out in an enclosure, so that its stored topology moves with it and
its connector nodes stand on their devices, and `release_harness` takes it out again.
The number of a connection is on its definition points (placed points first: on a
connection between two connection points the one nearer its source along the wires, else
the lowest ID), never on its wires; the check `conflicting_definition_points` reports a
connection whose placed points give different values (it replaces the check
`connection_definitions`). On its wires there is no number: placing or changing a point puts its other values onto the
wires (`wires_changed` counts them) but not its number. `update_wire number=` and wire
numbering write the number onto the points of the connection; a connection without one gets
a point placed for its number (`hidden: true`, drawn only as the wire number). The wire
numbers of an older file move onto such points when it is opened.
`get_page`, `trace_wire_routes` and `update_wire` answer the number of the points.
When `route_traced` is false, the wire list is the existing net-wide property scope,
not a demonstrated point-to-point path. Explicit-junction pages keep wire-local
vertices separate until a valid endpoint, junction or directional pin contact joins
them. These rules also apply when a crossing belongs to one net by another route.

`trace_wire_routes` accepts `routes: {"pairs": [{"from": {"symbol": 12, "pin": 0},
"to": {"symbol": 34, "pin": 0}}]}` and returns an ordered result for each pair.
It traces exact local drawn endpoints, including virtual interruption points,
without jumping between equal potential or interruption names. Each result has
`route_traced` and `wires` with native page/segment IDs and their conductor properties.
This verifies a particular branch even when the physical wiring list chooses another
valid path through a named net. An invalid or disconnected endpoint has no traced route.

### Complete PLC module channels

The `multi_channel_plc` project feature advertises `UserSymbol.plc_channels`, also exposed by `list_symbols`. Each channel definition contains a stable `key`, zero-based directional `index`, optional `input` direction, `analog`, `data_type`, `designation`, zero-based physical `pins`, and an optional `signal_pin`. Existing single-channel `plc_channel` metadata remains supported. A single PLC connection point without channels (`plc_in`, `plc_out`, `plc_ai`, `plc_ao` and their copies) states its direction and signal in `UserSymbol.plc_point`: `digital_input`, `digital_output`, `analog_input` or `analog_output`, also exposed by `list_symbols`.

Channel instance values use one-based property keys `function.plc_address[1]`, `function.plc_symbol[1]`, `function.plc_comment[1]`, and `function.plc_data_type[1]`. Library definitions should leave configured addresses and signal names empty. Property blocks can reference these keys to display current configuration. `get_plc_points` returns a row per channel with its physical pin indices; `set_plc_channel` edits one channel using a symbol ID and a zero-based channel index. PLC table row keys use `symbol_id:channel_index` for complete modules and retain numeric symbol IDs for legacy single points. Blank and directionless channels are excluded from PLC tag exports.

### Linked PLC channel representations

The `linked_plc_channels` feature adds `SymbolInst.plc_bindings`, a map from zero-based channel indices to `{group, primary}`. A nonempty group identifies the same logical channel across representations with the same full device tag. Set `primary` on the electrical representation whose physical pins and location should be used for I/O navigation. Different full device tags keep copied devices independent.

The PLC overview, hardware counts, tables and tag exports use logical channels. Channel edits, indexed channel property edits, card readdressing and symbol-table import update all linked views; a released view rejects the whole channel edit. Existing authored values remain stored on each view. Empty displayed fields can fall back to another linked view. `get_plc_points` returns logical I/O rows by default; `representations:true` returns all schematic representations with their own stored values, physical pin indices and binding metadata for lossless import verification.

The `plc_channel_indices` feature adds optional `ChannelBinding.index`, the card-relative hardware channel number. Store the module overview's hardware number on every linked view, even when an electrical view contains only one local channel. `get_plc_points.hardware_index` exposes this number separately from the symbol-local `channel` index used by `set_plc_channel`. Readdressing and the logical channel designation use the hardware number. Older bindings without an explicit number fall back to the most complete linked module definition, keeping continued projects usable after sheet reordering.

Parts representing complete PLC modules use one `FunctionTemplate` per channel, with `PlcInput`, `PlcOutput`, `PlcAnalogInput` or `PlcAnalogOutput` and that channel's physical pin designations. Leave reusable signal descriptions empty. Native function usage and reserve calculations count linked schematic channels once and exclude cabinet graphics. `list_device_descriptions` includes analog function capacities; `list_unplaced` recognizes occupied module channels by hardware identity independently of configured address text.

`set_plc_card` preserves authored channel addresses for metadata-only changes. Supplying `start_byte`, `output_byte`, `readdress:true`, or a Rockwell `slot` rebuilds addresses from configuration. An imported head description with empty ports and no configured bus keeps an empty port list; it does not acquire an inferred PROFINET interface.

Racks are rows of their station (`racks` of a station in `get_plc_hardware`: number, slots, part). `set_rack` creates or changes one, `remove_rack` removes it and leaves its cards on the station without rack. A card refers to its rack by a hidden ID; `set_plc_card` takes the rack number of the card's station and creates the rack when the station has none of that number. `plc_hardware` reports a card on a rack its station lacks and a slot beyond the slots of its rack.

The PLC structure (F10.1): `set_configuration_project` creates, renames or removes a configuration project, which groups stations for an exchange (`configurations` in `get_plc_hardware`); `set_station` takes it as `configuration`, by name, and a station refers to it by a hidden ID. `set_plc_card` sets the structure data of a card: `cpu` with its `cpu_name`, `bus_coupler`, `power_supply`, `bus_distributor` and `on_head` (placed on the head station of its rack; a head station is a card with the CPU or the bus coupler), and refuses a tag that is no PLC device (a PLC box of the schematic, a configured card or a device with a PLC part). `set_plc_subdevice` edits up to 12 subdevices of a card by index (name, position, start bytes, data lengths, safety addresses, type designation, index in file with its prefix `D/`, `R/`, `DAP/` or `M/`). The cards of a rack are listed in the order of its table (`cards` of a rack): `move_plc_card` puts one before another, `number_rack` numbers their slots in that order from `start` by `step`; the report `plc_racks` lists the cards of every rack in that order with slot, type designation, card name (`description` of `set_plc_card`) and roles. Names of configuration projects and CPUs contain no period. `plc_hardware` reports a configuration project without a CPU on a main rack, a CPU without a name, a CPU name used twice, a card on a head station its rack lacks and subdevices without name or position or with an index or position used twice.

PLC points and drives (F10.1): `set_plc_point` sets the function definition group of a PLC point (`group`: `io`, `power_supply`, `card_supply` or `variable`, the property `plc.function_group`) and the subdevice of its card it belongs to (`subdevice`, 1 to 12, `plc.subdevice`). A supply point (`power_supply`, `card_supply`) has no direction and gets no address: `get_plc_points` lists it with the kind `PS` or `CS`, and several of them may share one description. A card is addressed from its start byte, the points of a subdevice from the start bytes of the subdevice; those of a subdevice without start bytes count with the card (`readdress`). `set_drive` puts a function into a drive by name (`function.drive[1]` to `function.drive[64]`) or takes it out of one, and sets its device type (`function.drive_device_type`; a function without one shows that of its part, `part.drive_device_type`); `get_drives` lists the drives with their functions. `plc_hardware` reports a point that names a subdevice its card lacks.

PLC channels (F10.2): `set_plc_point` also sets the channel designation of a point (`channel`, the property `plc.channel_designation`), its signal type (`signal_type`: `DI`, `DO`, `AI`, `AO`, `F-DI`, `F-DO`, or two of them such as `DI/DO` for a multi-function point, `plc.signal_type`), its signal range (`signal_range`, `plc.signal_range`) and its data type (`data_type`, `plc.data_type`). A point without its own value shows that of the point its card keeps with its designation, then that of the function template of the card's part it fills: a template has the optional fields `channel`, `signal_type`, `signal_range` and `data_type`. `get_plc_points` gives `signal_type`, `signal_range` and `placed`; a point of two functions has the kind of both (`DI/DO`), and its direction and address stay those of its symbol. `set_plc_card_point` keeps a point on a card without a placed symbol (`card`, `designation` unique on the card, channel data, `address`, `symbolic`, `comment`; `remove`): `get_plc_points` lists it with `placed: false` and the unplaced functions offer it until a point of the card with its designation is placed. The open PLC functions of the part of a card without a device description are offered there too, with their channel and signal range. `set_plc_free_address` keeps a free symbolic address on a card (F10.6): a state without a channel or a point (`symbolic`, `address` such as `M10.0` or `MW20`, `data_type`, `comment`; `new_symbolic`, `remove`). `get_plc_hardware` lists it as `free_addresses` of the module; the symbol table, IEC 61131-3, TIA Portal, STEP 7 and PLCnext exports write it, and the import of a symbol table takes its name and comment.

Safety channels, supply points and tag adoption (F10.2): the fail-safe points of a card (signal type `F-DI` or `F-DO`, or the property `plc.fail_safe`) that share a channel designation are a safety channel pair, of which one is the active point (`set_plc_point` `active`, the property `plc.active_channel`); `get_plc_points` gives `fail_safe` and `active`. `terminal_strips_and_plc` reports a pair without an active point or with several; the points of a pair share their symbolic address, which another point or pair may not use. A supply point (`power_supply`) without a channel designation of its own lists the channel of the nearest I/O point of its card above it on its page. A single PLC point that is placed takes the card of the device box it sits in, then that of the PLC symbol in the search direction of the page (`page.search_direction`, `project.search_direction`), then the card placed last.

Symbolic addresses (F10.6): a PLC point has three symbolic addresses. The one entered (`symbolic` of `set_plc_point`, the property `plc.symbolic`) beats the one determined; the one shown is the one entered, else the one determined, and the symbol table exports, the PLC reports and the check of symbolic addresses used twice take the one shown. With the project setting `project.plc_symbolic_automatic` (`set_setting`) target tracking determines it: the tag of the device the point's connection leads to through terminals and plugs, else the terminal or plug reached last. With `project.plc_symbolic_fallback` a point whose search finds nothing is determined its address. `target_search: false` (the property `plc.no_target_search`) skips the search, so the fallback applies. `get_plc_points` gives `symbolic` (the one shown), `symbolic_entered` and `symbolic_determined`. An input looks for a sensor, switch or contact and passes by actuators, an output the other way round, unless `project.plc_targets_alike` is on. A new station gets the address scheme of `project.plc_scheme` (`siemens`, `iec` or `rockwell`) when none is given (F10.9). The editor shows these settings in *Settings › PLC*. A symbolic address can be in a user-defined data type of the PLC program: `udt_name` and `udt_type` of `set_plc_point` (the properties `plc.udt_name` and `plc.udt_type`, without a period). `get_plc_points` gives the whole address as `symbolic_full` (`Motor1.Start`), which has to be unique in its address space and names the tags of the exports.

Address areas (`areas` of a module in `get_plc_hardware`, as `I0:16`: inputs or outputs, start byte, size in bits) are derived from the start bytes and the description of a card. `set_plc_card` takes `areas` to store them, which sets the start bytes too; a new start byte moves stored areas with it, and an empty text goes back to the derived ones. `plc_hardware` reports two cards of one address space whose areas share a bit. `terminal_strips_and_plc` reports a symbolic address used by more than one point of an address space, without regard to case.

A drive, valve terminal or converter on a bus that is no station has bus ports of its own (`bus_ports` in `get_plc_hardware`: device, port, kind, network, address). `set_bus_port` creates or changes one, `remove_bus_port` removes it with its connections. `connect_ports` and `disconnect_port` take a port as `station:port` or `device:port`; a port without bus system joins the one of its connection. `plc_hardware` checks these devices like stations: an address used twice, a device that is not connected, a port of another kind of bus. AutomationML files contain stations only.

Station scheme conversion includes complete-module digital channels and their linked representations. It retains each configured address offset and signal name. Custom address text that is not a supported digital address remains unchanged.

The `explicit_panel_mounts` feature supports `EnclosureKind::Assembly`, an open mounting canvas without implicit shell or plate geometry, and `ItemKind::MountingPlate`, an explicit item with authored position, size and thickness. Explicit plate items also suppress the default plate of a cabinet. Coordinates remain in the enclosure's common frame. `PanelItem.mounted_on` references another item in the same enclosure; `mounting_explicit:true` distinguishes an explicitly free item from legacy inferred rail placement. `rail_mount_override:true` retains the instance datum through native loading and part refresh. `rail_vertical:true` measures the cross-rail datum along x instead of y.

Use `add_enclosure` / `set_enclosure` with `assembly:true`, `place_mounting_plate`, and `set_panel_item` with `mounted_on`, dimensions, `rail_offset`, `clip_on`, `rail_vertical` and `rail_mount_override`. Parent moves and depth changes carry descendants once, including nested supports. Explicitly detached items keep their position. Item lists expose the mounting fields. Portable and pattern copies remap internal mounting references; deleting a support detaches surviving children. Both horizontal and vertical rails support snapping and arrangement. Original project data without these optional fields retains legacy behavior.

`list_mounting_points` lists the mounting points of an enclosure with their places on the face: those of the rails (`line`, `start`, `center`, `end`) and the nine points (`top_left`, `top`, `top_right`, `left`, `middle`, `right`, `bottom_left`, `bottom`, `bottom_right`) of the mounting plates and, as `id` 0 with their `face`, of the faces, inside their flanges. It also gives the handles of the devices at the rail clip (`start`, `center`, `end`). With an `id` it gives every handle and mounting point of that item: the nine points of its back and of its front, and the drill holes of its part (`hole1`, `hole2`, …). `mount_panel_item` puts a `handle` on a `receiver` of the item `support`, or with `support` 0 of the face. `start`, `center` and `end` clip a device onto a rail (the nearest one by default; `rail` names it too), or onto its `line` at an `offset` in mm. Every other handle goes on a point of a face, a mounting plate, a device or an accessory, where the middle of the item has to be on that support. The item keeps the pair (`handle`, `receiver`) while its support moves and loses it when it is moved off the point itself; `holds` tells whether the two points still lie on each other.

`set_part_mounting` gives a part of the project the mounting points of its maker: `points` is a list such as `handle foot 10/95/0; receiver front 0/0/60 45 x 90`, each `handle` or `receiver` with a name and its place `x/y/z` in mm from the left top edge of the back of the part (`y` down, `z` to the front). One with a size is a placement area. The answer has the keys: `point:foot` for a point, `area:front:top_left` and so on for the nine points of an area. Every item of the part has them beside the built-in points, turned with it. On a point of its part an item may stand where its middle is not on the support. A handle in front of the back of the item lets the item into the support by that depth. The part data has the list as `mounting_data.points`, the CSV column is `Mounting points`.

`add_constraint` states how points of two items of an enclosure lie to each other: `coincide`, `align`, `distance`, `offset`, `angle`, or `fix` for one item that stays where it is. A `point` is `origin` (the left top corner on the mounting surface), `start`, `center` or `end` of a rail or a rail clip, or one of the nine points or a drill hole of the item's back; an `axis` is a direction in the enclosure. Without a `value` the present one is taken. `list_constraints` gives what is measured now and the `state` (`satisfied`, `broken`). No item follows a constraint: the check `layout_constraints` warns of a broken one unless `driving` is false, and of one whose item was deleted. `edit_constraint` and `delete_constraint` change and remove it.

`add_panel_dimension` draws a dimension (`kind`: `horizontal`, `vertical` or `aligned`) on a `face` of an enclosure. Each end is a place in mm (`x1`, `y1` and `x2`, `y2`) or a point of an item (`item`, `point` and `other`, `other_point`; item 0 is the face), which it then follows. `offset` is the distance of the line from the first point. `list_panel_dimensions` gives the `length` in mm and the `text` in the units of the layout, which `set_layout_units` sets: `mm`, `in` or `fraction`. All other commands stay in mm.

`save_layout_view` keeps a view of the 3D view under the name `view`: its `enclosure`, the direction it is looked from (`yaw` and `pitch` in degrees), the `distance` in mm from the point looked at (`x`, `y`, `z`) and the view settings that are on (`shown`). Without a `distance` everything shown is fitted. `section_axis`, `section_at` and `section_flip` cut it open at a plane. A view of the same name is replaced. `set_layout_view` gives it a `new_name` or makes it the `home` of its enclosure, `delete_layout_view` deletes it and `list_layout_views` lists them all. Only the editor shows a view.

A panel item of a device comes twice in `list_placements` (roadmap 2.26), as `panel_2d` and as `layout_3d`, both with the same `id`: it is one item, and an edit of it shows in both. The row `layout_3d` also has its `pose` in the enclosure, its `size` along its own axes, `support` with the `id` of the rail, plate or device it is mounted on and its pose against that, and `room` with the `name` of the room the enclosure stands in and its pose there; `support` and `room` are `null` without one. A pose is a place `at` in mm and a `rotation` as a quaternion `[x, y, z, w]`, in the coordinates of the 3D view: x to the right, y up from the bottom of the enclosure, z to the front. The item's own axes start at its left bottom rear corner; a rail has x along it. A client that counts items counts each `id` once.

The `individual_panel_terminals` feature adds `PanelItem.terminal`: a nonempty designation binds a footprint and its own part to one terminal of a strip. Empty retains whole-strip layout. Physical points, meshes, virtual wiring and 3D cable endpoints resolve each terminal separately; ambiguous repeated placements do not select an arbitrary item. Function-specific selected parts also drive terminal strip layout. `place_panel_device` creates an explicitly dimensioned device or terminal; `set_panel_item` can edit its terminal designation. `place_panel_device` refuses a whole device or a terminal that is already placed; footprints with `single_part` or without a tag may repeat. `get_panel_points` exposes generated or exact physical points through the shared API.

The `explicit_panel_geometry` feature retains `PanelItem.single_part`: the footprint represents only its own catalog part even with no terminal designation. Missing catalog dimensions can generate non-exact connection points using the instance footprint, without rewriting the catalog. Multiple physical views resolve by selected article only when unique. `Enclosure.no_implicit_plate` suppresses the default plate, while `mounting_origin: [x,y,z]` gives an explicit mounting-face datum in enclosure coordinates. Open assemblies default to the zero datum and full canvas extent; their routing spaces have no cabinet walls. The add/set enclosure commands expose `implicit_plate`, `mounting_origin` (object with x/y/z; empty resets) `mounting_size` (object with width/height for a plate that is not centred; empty resets) and `door_hinge` (`left` or `right`, the edge the door is hinged at seen from the front), and device placement/edit commands expose `single_part`. Explicit plates contribute their own part to the material list.

`similar_enclosures` lists the ten cabinets of the project most similar to an `enclosure`, each with its `id`, its `percent`, the `pairs` of items that belong together and its number of `items`. `take_over_enclosure` gives a cabinet the mounting planes, the plate area and the settings of items of a `template` (the name or the `id` of a cabinet) that it lacks. It answers with the new `planes`, whether the `plate` was set, the `items_changed` and in `open` what is left to do by hand, each with a `reason` and the IDs of its `items`.

The `mounting_planes` feature preserves `Enclosure.planes`, the mounting planes of a cabinet (`id`, `name`, `kind` `plate`, `partition` or `swing_frame`, the face `base` they are parallel to, `x`, `y`, `w`, `h`, `distance`, `thickness`, `part`, `standoff` (empty: the catalog stand-off as long as `distance`), `hinge`), and the face value `{"Plane":[id, side]}` of the items on side 0 or 1 of such a plane; their coordinates are measured on the sheet as that side is seen. Use `add_mounting_plane`, `set_mounting_plane`, `remove_mounting_plane` and `list_mounting_planes`, and the face keys `plane1a`, `plane1b`, … wherever a command takes a `face`; `mount_in_rack` takes `side` `rear` for the rear rails of a 19-inch rack. A host without the feature cannot read a project that uses mounting planes.

The `internal_separation` feature adds the plane kind `barrier` (a cover of insulating material that divides the cabinet like a `partition`) and `Enclosure.separation`, the form of internal separation of a cabinet to IEC 61439-2 (`Form1`, `Form2a`, `Form2b`, `Form3a`, `Form3b`, `Form4a`, `Form4b`; absent: not declared). Use `set_enclosure` with `separation` (`2b`, empty to clear) and `list_compartments`; the check `separation` reports what the form does not allow. A host without the feature cannot read a project with barriers.


The `cached_impossible_routes` feature adds `layout.routing.reuse_failed_searches` (default false), also exposed by the `routing_rules` command. A project can explicitly retain impossible ahead-search results after channel fill changes instead of repeating exhaustive searches. Ordinary projects keep the existing retry behavior. Successful cached routes still require capacity and clearance checks.

The `literal_part_quantities` feature adds `PartRef.total`. A true value makes `count`
the literal quantity for the whole device/strip (including an explicit zero), instead
of multiplying terminal articles by strip positions. The default false preserves
legacy counting, including the legacy zero-as-one default. Primary automatic and
additional literal references may use the same article number; their quantities
add, so newly drawn terminals still increase primary material without multiplying
spares. Literal material-only devices also appear in `list_devices` and the BOM.
The shared `add_device_part` and `set_device_part_quantity` commands expose both
count and mode; the latter uses a 1-based assignment index. The device parts editor
also exposes the total quantity flag. Zero literal references contribute no function
capacity, pieces, weight, heat loss or material quantity.

Every `PartRef` is a row of its device with an `id` of its own (roadmap 2.22), a `role`
(`main`, `further` or `accessory`; at most one `main` per device) and, for an accessory,
`accessory_of`, the id of the row it accompanies. A row written without an id gets one
when the project syncs its ids, with its role from the part data. `list_devices` gives
`id` and `role` for every row. `replace_device_part` gives a row another part and keeps
its id; `remove_device_part` removes a row with its accessories. A project with part
references is written in the newest file format. A part's `required_accessories` (a
subset of its `accessories`) come with it: `select_part` adds those its main row lacks as
accessory rows of it, unless the setting `project.skip_required_accessories` is on, and
lists them as `accessories`; `add_accessories` adds those a device still lacks; the check
`required_accessories` reports a part without one. `replace_part` and `replace_device_part`
add those of the new part in the same way.

`select_part` and `assign_part` of a base part take its variant whose `variant_rule` holds at the
device (roadmap 4.4); `part` of the answer of `select_part` is the part taken. `select_variants` follows the rules
again for one `tag` or every device and lists `changed` (`tag`, `old`, `part`) and `problems`.
`set_part_data` sets the `description` and `note` of a part of the project per `language`, its `price` and
`price_unit` per `currency` and its `variant_rule`. The part data has them as `descriptions`, `notes`
(by language code) and `prices` (by currency, each `price` and `price_unit`) beside `description`, `note` and
`price`; the setting `project.part_currency` chooses the currency reports and exports show.

`paste_part_data` puts `areas` of the data of the part `from` on many `parts` of the project as one step: `texts`,
`classification`, `purchasing`, `technical`, `documents`, `mounting`, `functions`, `macros`, `accessories`,
`components`, `graphics` and `lifecycle`. An area is taken as a whole; the numbers and the manufacturer stay. The
answer lists `changed` (`part`, `areas`). `compare_parts` gives 2 to 10 `parts` value by value as `rows` (`field`,
`area`, `key` of a technical value, `values` in the order of the parts, `differs`), with `differences` only those that differ.
`copy_project_part` makes a new part `to` of the part `part` and copies its `variants` (or `all_variants`) along: they
belong to the copy, and the answer has their new numbers.

`set_part_macro` gives a part of the project the macros of its maker (`native_macro` of the part data): `macro` is a
window macro as JSON, `panel_macro` the name of a 3D macro of the project with an item of the part; without either
the part has none. `place_part` without `variant` and `tag` then draws the window macro, and the answer has its `ids`,
`macro_box` and the `tag` of the device, and a `note` when a standard of the project has another macro of its name:
`update_macro` would draw that one in its place. `place_cabinet_device` and `place_accessory` bring the other items of the 3D
macro, in one group with the item placed, and list them in `macro_items`; a device that is placed again only
moves, on the same face with what is mounted on it.

`list_part_functions` gives the functions of a part of the project: `function` (its number), `kind`, `pins`,
`description`, `symbol`, `default` and `sizes` (of the ports of a fluid part; `set_part_function` sets them too). `set_part_function` sets the `symbol` the `function` is placed with (the key of a
built-in symbol, of one of the project or of a symbol variant of the part, with as many connection points; empty for
the built-in one of its kind) and with `default` the function `place_part` places; it answers with the list.
`open_templates` shows the `symbol` of a template that names one, and `place_open_template` places it.

`copy_part_symbols` puts copies of the project symbols a part names into the part data (`symbols`), with the `date` given;
`list_part_functions` lists them as `symbols` (`key`, `name`, `from_key`, `from_name`, `date`). `save_project_part` brings
the copies of its part into the project. Where the project has another drawing under the key, `clash` decides: `rename`
(the copy comes under a new key, which the part then names; the default, but for a part the project already has with its
own symbol), `keep` or `replace`. `use_part_symbols` changes that answer later. `parts_save` stores the part data as given:
call `copy_part_symbols` before a part of the project goes to the parts server that way.

`list_part_variants` gives the symbol variants an EPLAN import put on a part of the project (`eplan_variants` of the
part data): `key`, `name`, `description`, `function_type`, `plc_channel`, `default`, `placeable`, `warnings`,
`unresolved` and the `error` of a macro that could not be read. `set_part_variant_default` makes the `variant` with
that key the one `place_part` places without `variant`, `remove_part_variant` takes it away; both answer with the list.
The part data keeps the choices as `eplan_choices` (`default`, `removed`), so that another import does not undo them.
The function types of the variants stay as imported. When the imported symbol `place_part` places lacks poles of a circuit
breaker, motor protection switch or main switch, the answer has them in `missing_poles`, a `note` and in
`built_in_symbol` the key that places the built-in symbol as `variant`; the editor asks the user instead.

`place_part` and `assign_part` add the required accessories of a part the device did not have, and
list the ones added in `accessories` and those still to choose in `offered_accessories` (so does
`select_part`). A shared accessory list is a part record with `accessory_list` (`choice`: one of its
accessories has to be chosen when the list is required, `complete`: all of them come with the part):
its `number` is the key the `accessories` and `required_accessories` of parts refer to, its
`description` the name, its `components` the accessories with their quantities. `list_accessory_lists`
gives the lists, `set_accessory_list` makes or changes one, `set_part_accessory` and
`remove_part_accessory` edit the accessories of a project part, and `add_accessory` with the key of a
list adds all its accessories.

A function keeps the function template it was paired with: `template` of its symbol, the
template's number among the templates of the device's parts (from 1; 0 or missing is none).
The pairing takes it before the connection point designations, and `select_part` sets it on
the functions it pairs. `open_templates` lists the templates no function fills, each with its
`template` number; `unpaired_functions` lists the functions no template provides;
`place_open_template` places a function from an open template (without `template` the first
one) at `page`, `x` and `y`, with the template's designations, and sets its `template`;
`place_open_functions` places all open ones in one step, each `dx` and `dy` further than the one before. A
project with such a function is written in the newest file format.

`Enclosure.device_tag` binds a physical body to its primary device assignment, like
the `tag` on a structural panel item. Their primary automatic article is counted by
the physical layout, with additional literal articles counted separately. Changing
the physical article through `set_enclosure`, `set_panel_item` or profile replacement
updates its primary assignment and function part bindings while retaining literal
spares. Add/set enclosure commands expose `device_tag`; item edits expose `part`.

The `material_ownership` feature adds `owner_device` and `bom_excluded` to panel items
and enclosures, exposed by the panel query and editing commands. Ownership records
the device accounting for an article and never changes `mounted_on`. A placement
exclusion suppresses only its physical material entry; the editable device properties
`device.material_owner` and `device.exclude_from_bom` retain material-only devices
and can suppress all material assigned to a device. Ownership references follow
device renaming. Reusable panel macros clear external owner tags and retain explicit
placement exclusion. Panel queries expose `mounting_height` above the explicit
support (null if unknown); generated standoffs of rails on an explicit support use
that height and require
`layout.hardware`, rather than treating the support thickness as a spacer.

Cabinet device bindings also participate in `list_devices` and the material list
when no schematic function is drawn, independently of any additional articles.
An individually placed terminal not yet represented in the schematic contributes
its primary part once per terminal designation. Repeated physical views and newly
drawing the same terminal do not add another piece. Existing whole-strip placement
keeps its schematic terminal expansion.

The `portable_macro_materials` feature guarantees that portable macro insertion
preserves device property values and distinct automatic
and literal references to the same article, including zero. When extending an
existing device, missing reference modes and properties are filled while local
quantities and property values remain unchanged. Articles the device does not use are
added only when it has none yet or when a function of the clip selects them, unless explicitly opted in below. Material owners within a clip
follow target page structure and collision renaming; external owners are cleared.
Incoming device tags are reserved before allocating replacements, including
material-only existing tags. Conductive auxiliary views follow their master tag.
Device property placeholders resolve together with macro tags and part numbers.

The `explicit_macro_part_additions` feature adds optional `Clip.device_part_additions`, a map of device tags to article-number arrays. It explicitly requests adding missing **literal** accessory references already present in the clip's matching `devices[tag].parts`. It cannot add an unassigned article or an automatic reference, replace an existing article, or overwrite a local quantity. Without this map, paste and macro insertion keep the existing-device rules above. Tags and numbers support macro parameters, target structure and collision renaming. This is insertion intent, not an instruction to change the project's ordinary copy/paste defaults.

The `per_wire_junctions` feature adds optional `Wire.explicit_junctions`: omitted
inherits `page.explicit_wire_junctions`, true requires authored junction contacts,
and false permits implicit T contacts. Implicit wire-to-interior joins require
both conductors to permit them; explicit junctions and saved endpoints still
connect. Pin-side attachments use the individual conductor policy. An explicit
wire also enables drawn physical targets on its electrical net.
The shared add_wire, connect, route and update_wire commands accept
`junction_policy: inherit|explicit|implicit`. update_wire returns that policy;
page queries and portable clips retain the optional native field. The editor
offers the same choices in wire properties. Inserting an explicit macro never
changes the page setting or other wires. Scan caching tracks policy edits, and
wire cleanup and collinear merging preserve different policies and properties.

`apply_cable_part` (`cable`, `part`) applies a project or built-in catalog part to
an existing cable. It uses the same operation as the editor, including type,
supplied core names and cross-section, and `Outer diameter` from technical data
in millimetres. Missing or invalid diameters reset the override to zero so routing
uses its estimate. It returns the configured cable fields and `diameter_mm` (zero
means estimated), and rejects unknown cable or part names without changing state.

`list_cable_parts` takes no parameters and returns the available cable articles
from project parts and the built-in catalog, sorted by number and without
duplicates. Project definitions take precedence, including a local change of
product group. Rows include number, type, description, manufacturer, supplied
cores and cross-section, and a positive declared `diameter_mm` or null. The
editor uses the same precedence with its configured parts database.

The `portable_cables` feature carries cable inventories and their referenced local
parts in `Clip.cables`. Copy/paste and macro insertion allocate fresh cable IDs
and collision-free tags in the destination structure, consistently remapping
marker symbols, wires, connection definitions and cable definition lines. Core
assignments are retained only for cables owned by the clip. Legacy clips without
cable definitions continue to clear wire/core references. Cable text fields also
support native macro placeholders. This behavior is shared by all frontends.

An explicit function article reference can resolve the matching cable article
when the same tag also has an ordinary device material record. The selected
article must match an actual assignment; unknown references remain invalid.
Cable material stays in the cable inventory rather than being duplicated in
the ordinary device bill of materials.

Physical connection results can contain the same endpoint pair more than once
when separate cable cores have distinct simple drawn routes. Each connection
retains its own wire IDs and cable/core properties for reports and routing. A
dangling spur is not treated as an additional complete connection. The existing
connection commands and report registry expose this behavior in every frontend.

The shared `apply_cable_part` command updates explicit placed-function references
that belonged only to the previous cable article. References to an ordinary
device article under the same tag, and invalid or unrelated explicit references,
are preserved. The cable editor uses the same core reference operation for
catalog selection and direct part-number edits. Length and conductor assignments
are retained when applying catalog cable data.

The `macro_definition_parameters` host feature extends native macro placeholders
to portable symbol definition letters, default labels/function texts/properties,
pin labels, text primitives and literal attribute-block rows. Symbol keys, property
keys, encoded images and raw source metadata retain their identity. Resolution
operates on a clip copy before installation and is shared by desktop, CLI and MCP.
Importers converting source template parameters should require this feature so
older hosts do not leave static graphics inconsistent with resolved instances.

`insert_macro` accepts optional `values`, an object mapping placeholder names to
strings. It resolves instance and portable definition fields together before paste;
unknown placeholders stay literal. Invalid non-string values fail before any edit.
Omitting the parameter preserves existing unresolved template text. This option is
available through the shared registry in every frontend.

`macro` may be left out: `insert_macro` and `update_macro` then take the macro `name` the
project has, that of the first of its standards that holds one, else the copy General
keeps (kind `component_class`). A macro of that name in a standard in front of General, or
one pinned, also comes before the one given in `macro`; the answers of both name
the `standard` the macro came from, `null` for the one given (`update_macro` also gives `null`
for the copy of a project without a standard or pin for it).

`macro` may also be a macro library (the editor's JSON export): `name` picks the
macro, which may be left out when the library holds only one, and `variant` one of its
variants (default the first). It is pasted at `x` / `y` and recorded as a
macro box (the answer's `macro_box`), as when placing it in the editor; a macro of a
whole page is inserted as a new page after `page` (the answer's `page`). `make_macro` returns the
macro of items of a page (`ids`) or of the whole page with the symbol definitions,
devices, cables and parts it uses, without changing the project. `handle_x` and `handle_y` (mm on that page, both or none) set
its insertion handle, the point that comes to `x` / `y`; the macro holds it as `clip.anchor`, left out when there is none. `pages` (page names
separated by commas, not with `ids`) makes one macro of `page` and those pages: its `kind` is `Pages`, and `pages` holds the further ones
(`clip`, `page_description`, `representation`), whose project data is in the `clip` of the first. `insert_macro` inserts them all and
names them in `pages`, without a macro box.

A macro may hold several representation types (`representations`): multi-line (its own
items unless `representation` names another type), single-line, panel layout
(`panel_2d`) and pre-planning. `insert_macro` places the one of the page: the
single-line items on an overview page, the panel items on a mounting layout (into the
enclosure it shows, the answer's `items`), the multi-line items on every other page;
with `segment` instead of `page` it adds the planned devices to that pre-planning
segment (the answer's `planned`). A page without its type in the macro takes the
macro's own items; a mounting layout or a segment refuses it. The answer's
`representation` names the type placed. `set_macro_representation` returns the macro
with a type added from items of a page (`ids`), panel items of a mounting layout or the
planned devices of a `segment`, without changing the project.

In a macro project (project property `project.macro_project` set to `true`),
`define_macro_box` makes items of a drawing page (`ids`) a macro box with `name`,
`variant` and `representation` (`multi_line` or `single_line`, default that of the page),
and `generate_macros` returns the macros of the project without changing it: every box a
window macro, every page with `page.macro_name` a page macro, boxes of one name its
variants and representation types (`macros`, `files`, `library`). The order and the
content are the same for the same project. The command line tool `generate_macro_files`
writes the files into `folder`.

A macro with parameters takes them in `values` too, as strings, numbers or booleans, and
`preset` names one of its value sets. Values that no combination of the macro has fail
before any edit, as do names it does not know. `define_macro` gives a macro its
`parameters`, `combinations`, `bindings`, `presets` and the keys of its `children`, checks
them and returns the macro; without any of them it lists what the macro has.
A further representation type of a macro with parameters takes their values in its
placeholders and in the inputs of its symbols; its bindings reach only its own drawings.

`set_macro_values` (`macro_box`: the id from `insert_macro` or `list_macro_boxes`, `values`:
`{"outlets": 3, "usb": null}`) changes the values of a placed macro in place, in
one step; null takes a value back, those not named stay. `preset` names a value set of the macro, over which `values` come
first; one of both is needed. `macro` (the macro or a library, JSON) is needed for a macro without parameters, which the
project does not keep. It returns the ids `added` and
`removed`, `removed_devices`, `overwritten` (values set by hand that the macro wrote over, with
`id` or `device`, `property` and the former `value`) and `left` (wires and graphics changed by
hand that stay as they are; terminals, plug pins and PLC points that keep their number or
address where the macro has another one now). `set_symbol_inputs` refuses an input that a macro gives.

`set_macro_box_items` (`macro_box`, `add`, `release`: item ids of its page) takes items into a macro box, out of another one they are
in (unless that one is around the box), or releases them, and returns the `ids` it has then and how many `changed`. `remove_macro_boxes` (`macro_box`, `name` or `all`)
removes boxes and leaves their items; it returns the ids `removed` and how many stay on released pages or pages a working section keeps (`locked`).

`set_macro_box_data` (`macro_box`, `version`, `source_project`, `reference`, `description`) changes the data a macro box holds; what is not
given stays, a blank one is taken out. `define_macro_box`, `make_macro` and `define_macro` take the same, `list_macro_boxes` gives them. In the
JSON of a macro they are in `data` (`version`, `source_project`, `reference`), left out when empty. A box is outdated when its macro has
another `version`, if both have one. `update_macro` lists in `data_replaced` what had been entered at the boxes (`macro_box` with the values
it had) and is that of the macro now.

`set_macro_update_scheme` keeps a scheme of the macro boxes an update takes (`macros`, `pages`: lists of names with `*` and `?`, empty: all;
`new_version`: only macros that state another version than the box), a library item of the kind `macro_update_scheme`;
`list_macro_update_schemes` lists them with `boxes`, how many boxes their names fit, and `unmatched`, the names nothing in the project
has. `update_macro` with `scheme` updates only those of its boxes the scheme takes. The project keeps one macro with parameters of a
name: where the scheme takes only some of its boxes, none is updated and `refused` says so.

`define_macro` also takes `components`, the macros a macro contains, in an `items` array
with `key`, `macro`, `count`, `enable`, `values` and `structure`; `macro` then has to be the
library with their macros, unless the project keeps them. `show_component_tree` resolves
them for the given `values` and returns `components`, a list from the top with `path`,
`macro`, `values`, `structure`, `page`, `state` (`on`, `off` or `error`), `error` and `pin`. It
changes nothing.

`create_config_instance` (`name`, `macro`: the name of a macro, `library`: the macro library that
has it and those it contains, optional when the project keeps them, `values`, `structure`,
`section`) makes a configuration. `set_config_values` (`instance`: name or id, `values`,
`structure`, `section`) changes it; null takes a value back, those not named stay.
`pin_component` (`instance`, `path`, `pin`: `on`, `off`, `detached` or `none`) decides for one
component. These commands and `list_config_instances` answer with `id`, `name`, `macro`,
`values`, `structure`, `section`, `pins`, `components` (how many are on) and `errors` (`path` and
`error`); `show_component_tree` with `instance` in place of the macro gives the whole tree.
`generate_configuration` (`instance`, `replace`, `dry_run`) makes the pages follow the configuration and answers with
`inserted`, `changed` and `deleted` (`path`, `page` and `id`), `conflicts` (the same with the
`reason`: pages that stay as they are, and symbols, texts and page descriptions changed by hand
on pages that follow, with `child`, the key in the macro, `item`, its id, and `name`),
`replaced` (what `replace` wrote over, see below),
`kept_devices` (tags of devices and cables of deleted pages whose data was changed by hand and
stays) and `errors`. With `dry_run` the answer is the same and nothing is changed; `batch` with
`dry_run` lists the changes of every object. `made_by` answers for such a page
with `instance`, `configuration` (its name) and `path` in place of `rule` and `number`.
`delete_config_instance` (`instance`, `pages`: `keep` or `delete`, needed when there are generated
pages) deletes the configuration and answers with their names. Each is one step.

`replace` is a list of what is to be as generated although it was changed by hand: ids of pages,
symbols and texts, or entries of `conflicts` as they are (`id`, the page, and `child`; an empty
`child` is the description, none the page as a whole). Each entry of `replaced` has `path`,
`page`, `id`, `kind` (`page`: deleted with what was on it; `child`: a symbol, a text or the
description; `item`: another item; `data`: the data of a device or cable), `child`, `item`, `name`
and `was`, the former values of the fields and properties that were others (empty for what had
been deleted). What cannot be
replaced stays in `conflicts` with the reason. `detach_generated` (`objects`: such a list) takes
them out of the generated set in one step and answers with `detached`: `path`, `page`, `id` and
`children`, the keys that were taken out, or null for the page, whose component is then pinned as
`detached`.

`convert_configurator` (`library`: the macro library with the macros of the rules, optional
when the project has them, `name`) makes one macro and one configuration of the options and
rules of the configurator and answers with `instance`, `name`, `renamed` (`option` and
`parameter`: options that got another name), `kept_options` (those the condition of a project
option reads), `pages` and `outdated` (`path`, `page` and `id`; the latter are changed or
deleted by the next run). It is refused with the reasons, one per line.

The `parallel_cable_cores` host feature confirms that physical connection consumers
retain distinct authored parallel core routes. Importers must check the running
host as well as any separate verification CLI before accepting circuits containing
assigned cable cores; a newer verifier cannot update an older editor's report engine.

The `page_property_blocks` feature resolves project/page properties in symbol
attribute blocks using their placed drawing context. Other fields retain function
selection, including the selected part article. Read-only `page.local_name` returns
the page number without its section prefix; `page.section_pages` counts pages in
the same section (top-level pages form section zero). Both update after edits.

The `page_template_values` feature retains a page template's `values` map when
saving, exchanging and inserting it. Empty legacy maps remain compatible. The
shared list_page_templates command returns these defaults, and every frontend
applies them through the same insertion operation. Importers should check both
features before supplying reusable source frames with editable context fields.

The `page_frame_fields` feature adds computed `page.section_last_number`,
`page.previous_local_name` and `page.next_local_name` properties. The last number
uses natural ordering; adjacent pages follow the editable order of their section,
with empty values at either end. For sheets 11 through 23, the page count is 13
while the last number is 23. Insertions, deletions and renumbering update these
fields. `page.function_designation` and `page.location_designation` include the
`=` and `+` aspect signs, including bare signs for an unconfigured aspect.
These read-only properties are available through the shared property registry,
symbol attribute blocks, free-text placeholders and title-block forms.


The `function_cable_references` host feature provides the editable Function
property `function.cable`, containing the full cable tag for a placed marker.
Renaming the cable through the cable table or editor updates these references,
matching marker tags, wire assignments, connection points and definition lines,
including inactive model options. Ordinary device symbols sharing a tag remain
separate. Deleting the inventory entry clears its explicit marker association and
core assignments, removes its owned route and accessory definitions, and retains
ordinary device endpoint places. Portable macro/clipboard content carries the referenced cable
and maps the association to the fresh pasted cable tag. Use `set_properties` on
`function:<symbol id>` to edit the association; existing registry operations apply
equally to desktop, CLI and MCP.


Cable tag cells (`table_set`, table `cables`, column `Cable`) and the cable manager
use the same atomic `ops::rename_project_cable` operation. It trims the entered
tag, validates its designation, refuses duplicates and released drawing changes,
and updates references only after validation. The cable manager keeps draft text
outside the project until Enter or focus loss; Escape cancels the draft.

A function with an explicit `function.cable` reference resolves its selected and
assigned primary article through that cable inventory entry. A changed, cleared or
missing cable article is reflected immediately, including direct cable property
and table edits. Cached function part selections do not shadow this association.
Ordinary function article selection keeps its existing explicit-reference rules.


The `cable_property_blocks` feature resolves Cable-class rows in symbol attribute
blocks against the symbol's explicit `function.cable` reference. A missing explicit
target stays unresolved; symbols without that reference retain the legacy
same-tag cable context. This context also applies to placed cable properties and
is shared by the canvas and exports. The symbol editor offers Cable properties.
Placed Part-class properties resolve the function's selected catalog article,
including the current linked cable article and non-primary device assignments.

Hosts advertising `placed_wire_labels` retain `Wire.labels` even when
`hide_labels` suppresses automatic labels. Each layout contains `kind` (`Core`,
`Cable`, `Number`, `Color` or `CrossSection`), attachment fraction `along` (0..1 from a to b),
`offset` in drawing mm, `size`, `anchor`, `angle` and optional RGB `color`.
Text comes from the current owning wire; `Color` and `CrossSection` show the
resulting value, the `resulting_color` and `resulting_cross_section` of `get_page`:
the wire's own, else one set on another wire of its run, else a cable core's from its
cable and core designation, else the potential's, else the wire defaults (PE never
takes the default colour, and a defined potential without a colour does not fall back
to the defaults). Hosts advertising `wire_cross_section_labels` know the kind
`CrossSection` and draw these resulting values; hosts without it cannot load a project
with that kind. A kind the host does not know otherwise loads as `Unknown` and draws
nothing. `update_wire` accepts
`labels: {"items": [...]}` to replace the layouts, or an empty items array to
remove them. Invalid layouts reject the entire command. Labels follow their
wire during editing and are redistributed once when routing creates new legs.

Unattached core markers can retain independent editable text in the indexed
`function.cable_core[1]` through `[64]` properties. Importers should use placed
wire labels for markers that reference an actual physical wire, so wire core
edits change the displayed text automatically.

`rename_symbol_device` accepts a placed symbol `id` and `new_tag`. An explicit
`function.cable` reference matching its displayed tag selects the cable inventory;
ordinary shared-tag devices remain independent. Missing cable targets, duplicate
cable tags and released drawing references reject the operation. The editor's
selected-function rename uses the same operation. `rename_device` follows the
cable inventory when no ordinary device identity shares that tag. Material owner
references follow cable edits only while the old tag has no ordinary device identity.
Renaming a device or cable can retain an unchanged imported prefix containing
spaces; the new final device name still follows the normal tag validation rules.

A tag edit has two scopes (issue #1132). `update_symbol` with `tag` changes the
device of that function only: it leaves its device and joins the device of the new
tag, which is made when missing, with what is set on it (properties, connection
points, further placements and, as the main function, the parts of the device and its
panel item). A device left without functions is deleted in the same undo step; a
device whose only function moves to a free tag is renamed and keeps its id. Joining a
device that exists is one undo step, and the checks report what does not fit (two main
functions, auxiliary functions without main function). `rename_device` and
`rename_symbol_device` rename the device: every function, part, panel item and cable
end follows it. `rename_device` with `merge` joins the device that already has the new tag:
it keeps its id, main part, description and values, the other device fills what is missing. Two
main functions are left to the checks. Two terminal strips, plugs, PLC cards or heads of PLC
stations are not merged, nor two devices that both have results in the inspection and test
report. Without `merge` a tag that exists is refused.

`list_merge_conflicts` (`tag`, `into`) says beforehand what does not go together: `problem` (why it cannot be merged) and
`conflicts` of the kinds `value`, `main_part`, `main_functions` and `connection_points`. `take` of `rename_device` names
the properties whose value comes from the device that joins.

`exchange_device_tags` exchanges the tags of two devices (`tag`, `other`) in one step: each keeps its id,
functions, parts, data, places and connections. Cables and harnesses, and devices with functions on released
pages, are refused.

`create_devices` makes devices without a symbol, to be placed later: `count` devices (default 1) from `tag` on,
whose last number is counted on and keeps its leading zeros, each with `description` and the main part
`part`. Without `tag` the next free one is taken, by the letters of the part and in `structure`. When one of
the tags exists already nothing is created. `list_unplaced_devices` lists the devices with data, no symbol
and no place in the panel layout (`tag`, `description`, `parts`).

`delete_device` takes a device `tag` and deletes the device from the whole project:
its functions on all pages, its places in the panel layout and its device data. Pages
that cannot be edited keep their functions (`kept`). Delete completely in the editor
(Ctrl+Delete) uses the same operation; a terminal selected there goes alone.

`list_function_texts` lists the functions of a device (`tag`) on the pages with their function texts;
`set_function_texts` gives all of them one `text`, or single ones the `texts` (`[{id, text}]`), in one step. With `text`
the functions on released pages keep theirs and are named in `released`; in `texts` such a function is refused.

### Explicit cabinet orientation

Hosts advertising `explicit_panel_rotations` preserve optional numeric
`PanelItem.rotation` values 0, 90, 180 and 270 (clockwise in the face plane).
Negative multiples of 90 are accepted and normalized. Missing values preserve
legacy dimension inference; explicit zero suppresses that inference. The saved
`x`, `y`, `w`, `h` remain the already oriented footprint. Importers must not rotate
those dimensions a second time. Graphics, meshes, connection point positions and
exit directions, assembly accessories and exact drilling patterns follow the angle.

`set_panel_item(rotation: ...)` changes orientation without moving or resizing the
footprint. `infer_rotation: true` clears the explicit angle; supplying both is an
error. Item queries return `rotation` and `effective_rotation`.
`arrange_panel_items(action: "rotate")` turns selected items 90 degrees around their
centres and swaps width and height, matching the editor Rotate action.
The actions `pack_left`, `pack_right`, `pack_top`, `pack_bottom` push items
together `gap` mm apart, `fit` (or one end:
`fit_left`, `fit_right`, `fit_top`, `fit_bottom`) fits rails, ducts and busbars in up to
the nearest duct or the edge, and `length` gives them the `length`. For `fit` and `length`
the answer has `refused`, the ids of the items left as they are. Packing without room is an
error and changes nothing. The additions are backwards compatible.

Optional boolean parameters in the editor offer Use plugin default, Enabled and
Disabled. The first omits the argument so external plugins retain their documented
defaults; explicit false remains distinct from omission in every frontend.

### Symbol definition revisions

`merge_symbol_definitions` accepts `definitions: {"items": [<UserSymbol>, ...]}`.
The complete batch is deserialized and validated before any change. It returns
`keys`, one resolved key per input in source order, and `added`, the number of new
definitions. Identical typed definitions reuse their existing key. Conflicts try
`<original>_import_1`, `_import_2`, and so on, reusing an equal existing revision.
Existing definitions and page instances remain unchanged. Two inputs sharing an
original key can return different revision keys, so importers should map references
within each incoming clip rather than build one global map of original keys.

The editor, CLI, MCP and external plugins all use the same registered command.
Native typing normalizes default fields and numeric precision before comparison;
importers should use this operation instead of comparing raw saved JSON objects.
This is the same core operation used when pasting portable macro definitions.

### Authored plot frames

Hosts advertising `plot_frame_artwork` accept `forms.frames[].artwork`, an array
of symbol drawing primitives in paper millimetres. Nonempty artwork replaces the
generated border and title block; `visible` controls the complete frame drawing.
Property blocks resolve live project and page properties for each page using it.
Artwork belongs to the reusable frame and is not selectable circuit content. Primitives with a `color` (paths, circles, texts, property blocks: a coloured logo) keep it; the others are drawn in the frame colour.
The shared `set_frame` command accepts optional JSON `artwork: {"items": [...]}`; an empty items array
restores the generated frame. `list_frames` includes the artwork. Canvas, frame
preview and exports use the same renderer. Older project files keep generated frames.
Texts of the artwork fill the title block placeholders and `{frame.column}` /
`{frame.row}` (the column and row at the text). Hosts advertising `plot_frame_numbering`
accept `forms.frames[].column_numbering`:
`"page"` (left out), `"project"` or `{"structure": "Function"}` (an aspect: the columns
count on over the pages with the same identifiers of it and the aspects above it);
`set_frame` and `list_frames` take and give it as `page`, `project` or the key of an
aspect (`function`, `location` …). The field is optional; `API_VERSION` is unchanged.

### Title block images and text styles

Hosts advertising `title_block_images` accept `Image` elements in title blocks
(`forms.title_blocks[].items`) and in drawn report forms (`layout.header`, `layout.row`):
`{"type": "Image", "a": {…}, "b": {…}, "picture": {"file": {"name", "data"}, "px": [w, h]}}`
with a base64 PNG or JPEG fitted into the rectangle `a`..`b` keeping its aspect ratio.
Without `picture` the element shows `info.logo` (same shape as `picture`), the project
logo that the cover page also shows: above the project name, or fitted into
`info.cover_logo` (`x`, `y`, `width`, `height` in mm from the top left corner of the
drawing area; command `set_cover_logo`). `Text` elements take optional `bold`, `italic`,
`angle` (degrees, counter-clockwise) and `width_factor` (0.1 … 10, left out: 1). Placeholders `{page.previous}`, `{page.next}` and
`{rev.N.name|date|author|description}` (N-th last released revision) are filled like the
others. The shared commands `list_title_blocks`, `set_title_block` (elements as
`items: {"items": [...]}`), `rename_title_block` (the pages, page templates, plot frames and page types that
chose the title block follow), `delete_title_block` (they get the default),
`set_default_title_block`,
`title_block_from_dxf` (read from the `content` of a DXF drawing) and `set_page`
(`title_block`) edit them; the command line adds `add_title_block_image` and
`set_project_info` (`logo`) for image files, `title_block_from_file` for a title
block read from a DXF or DWG file and `title_block_to_file`, which writes one as such a file.

A title block element `Area` is a filled area: `pts` (its corners), `holes` (lists of corners, may be left
out) and `color`. Older versions cannot read a project that has one.

### Form conditions, styles, QR codes and stamps

Hosts advertising `form_customization` accept these further fields of
`forms` (all optional, older files and plugins leave them out):

- Every element of a title block or drawn form takes `show: {"filled": "…",
  "page_types": [...]}`: it is drawn only when `filled` (with placeholders) is not empty
  and only on pages of the given types (`schematic`, `cover`, `report`, `mounting`,
  `drilling`, `overview`, `graphic`, `document`). `Line`, `Rect` and `Text` take `color: [r, g, b]`,
  `Line` and `Rect` `dashed`. `{"type": "Qr", "a": {…}, "size": mm, "text": "…"}` draws a
  QR code (byte mode, level M) of the filled text.
- `forms.page_type_title_blocks` maps page types to title block names and
  `forms.frames[].title_block` names the title block of a plot frame. A page uses its
  own title block, else the one of its type, of its frame, the project default, Standard.
  `forms.frames[].title_height` is the height the frame keeps for its title block in mm
  on a 400 mm wide border (left out or 0: 32 mm), e.g. 16 for a one-row title block.
  `forms.frames[].margin_y` is the distance of the border from the top and bottom
  paper edges (left out: `margin`, then the distance on all sides); `right_strip` and
  `bottom_strip` repeat the row labels right of the drawing area and the column labels
  below it (left out: false). `set_frame` stores no `margin_y` for null or the value of
  `margin`, and `list_frames` gives null for a frame without one. `strip` is the height of
  the column strip and `row_strip` the width of the row strip in mm (left out: `strip`, then
  the size of both), stored and listed the same way.
- `forms.stamp` (`draft`, `review`, `approved`, `released`, `size`, `angle`, `color`)
  is a text drawn across every page by the state of the revision workflow; placeholders
  `{rev.status}`, `{rev.approved_by}`, `{rev.approved_date}` and
  `{rev.N.approved_by|approved_date}` give the state and who approved a revision.
- Report forms take `totals` (columns summed below the last row), `hide_sums` (leaves
  out the sums the report makes itself, the prices of the parts list per currency; a
  form otherwise adds them to its total row in place of the report's own sum rows),
  `new_page` (columns whose value starts a new page when it changes), `shade_rows` and `align`
  (`{column: "Left" | "Center" | "Right"}`); frozen report pages keep them in
  `totals`, `shade_rows` and `align` of their table.

Commands: `set_stamp`, `set_default_title_block` (`page_type`), `set_frame`
(`title_block`, `title_height`, `margin_y`, `strip`, `row_strip`, `right_strip`, `bottom_strip`, `ladder`, `first_rung`,
`rungs_after_page`: the rows of a ladder frame are numbered rungs, one ladder per column, after NFPA 79;
`list_frames` gives `ladder` as null or `{first_rung, rungs_after_page}`); `set_title_block` takes the new element fields. The form library
(file and the parts server library `forms`, `GET` / `PUT /api/v1/libraries/forms`)
also carries `frames`; the command line loads and publishes it with
`parts_company_forms` (with `publish`).

### Live function reference fields

Hosts advertising `function_cross_references` resolve the read-only
`function.cross_references` property from the current native device/interruption
index and reference settings. Property-block rows retain authored placement and
flow while their text follows renamed pages, sections and changed device targets.
Their per-line target-page links survive PDF export; canvas and SVG text use the
same resolver. An explicit field replaces
the automatic reference text; ordinary symbols retain automatic annotations.
Library/ghost previews without project context leave the reference row empty.

The shared `list_cross_references` command returns each function's `id`, `page`,
`tag`, multiline `text` and `references` (`text`, target `page`, null for missing
targets, and `id`, the symbol it leads to, null for a linked fluid device). A function
drawn more than once lists its further placements after the other functions, by
representation type (one of each with `first_only`); a placement refers to its function. A cable definition line has a row too: its `id`, the `tag` of its cable and the lines of the cable on other pages. Optional `id` and `page` filters use native symbol IDs and page names.
The property is also available through `get_properties` and property pickers;
`set_properties` rejects attempts to freeze its computed value.

Hosts advertising `function_io_points` also resolve `function.io_address[n]`, `function.io_description[n]` and
`function.io_location[n]` (`n` from 1 to 128) at the main function and the overviews of a device: the address, the
function text and the cross reference of its n-th I/O point by address. They are read-only and empty without such a
point; `function.io_location[n]` keeps its link to the point. A symbol with all channels of a card on it shows the
address and the comment of its n-th channel instead, without a location.

### Property paths and queries

A property path names a property of an object: `device.rated_power` (full name), `rated_power` (short name within the object's kind), `device.supplementary[2]` (index) or `device.part.manufacturer` (`.part.` and `.device.` hops to the related part or device). A missing relation has no value; a name no property has is an error.

`query_property` returns the objects of a `kind` (default: the first name of the `path`) whose property has a value or satisfies `compare`: an operator (`=`, `!=`, `<`, `<=`, `>`, `>=`, `~` for contains) and a value read in the type of the property. A quantity takes a unit of its group (`> 5 kW`; without a unit the SI base unit) and is compared in SI; a unit of another group is an error.

```json
{"path": "device.drive_power", "compare": "> 5 kW", "kind": "device"}
```

Each result has `object` (as `get_properties` reads it), `title` and `value`. `define_property` also takes `id` (change that property), `kinds` (object classes separated by commas), `unit_group` (e.g. `power`), `bounds` (`min..max`) and `pattern`, and the type `quantity`; `list_property_definitions` shows `id`, `kinds` and `unit_group`; `rename_property` gives a user property a new key and keeps its `id`, values and placements; the property arrangements, title blocks, plot frames, page templates, symbols and report definitions of the project and of every standard then name the new key. Property IDs are written `"client.counter"` (format 2026.12.27): `list_property_definitions` also shows `id_text`, the ID in that form (`"0.65536"`), and `rename_property` takes it as `property`; `id` stays the whole number of the ID (a custom property of client `c` that had the number `(c + 1) × 65536 + k` has that of `"c.(65536 + k)"` now, the same number for client 0). The additions are backwards compatible; `API_VERSION` is unchanged. A later addition: `define_property` takes `overrides` (the levels at which a value may be set, separated by commas: `project`, `function`, `object`; all by default, `library` for none), `set_properties` and `define_function` refuse a value at a level the definition does not allow, `set_project_defaults` sets values for the whole project (the level between the part and the definition default; `get_properties` shows `origin` `project` and `overridden`), and `reset_property` removes the value of an object so that the inherited one shows again. A value stored at a level the definition no longer allows stays in the project but no longer applies, until the level is allowed again; `get_properties` shows the allowed `levels` and the `inherited` value (the one shown without the object's own) of each property, and `unapplied` the object's own value kept at a level the definition no longer allows (`reset_property` removes it). Block properties: `define_property` takes `format` (the text of a format that computes the value, in the format language; a redefinition without `format` keeps the format, an empty one removes it), `list_property_definitions` shows it, `get_properties` shows `error` where a format fails (the value is then `#ERR`), and the command `eval_format` (`object`, `text`) gives the value as `text`, its `type`, the `steps` taken, the properties it `reads` and the `errors`. The command `check_format` (`text`, `class` of the property, `device` by default) checks the text of a format without evaluating it: `ok`, the `errors` (a syntax error with its place, a name no property has), the properties it `reads` and its `cost`, the steps it is estimated to take (the longest way through the compiled format, a path that goes through a set weighted by the size the set may have in the project); `expensive` says that the cost is above the `limit` of 2000 steps, which the check `expensive_formats` reports for the formats of the property definitions. Every format runs compiled and its program is kept by the bound text. A value set at an override level the definition allows wins over the format; without one (`overrides` `library`) `set_properties` refuses it. Formats that read each other share one budget of 10000 steps and nest at most 16 deep; a cycle gives every property in it an error. Regular expressions and replacement tables: formats have `regex_match`, `regex_find`, `regex_find_all`, `regex_replace`, `regex_split` and `regex_captures` (patterns with backreferences and look-arounds included; a pattern that backtracks beyond the steps left gives the error of a format over its budget) and `replace(value, table)`. The commands `define_replacement_table` (`name`, `entries` as an object of values and the texts that replace them, `level` `project` or `global`, `fallback`) and `remove_replacement_table` (`name`, `level`) keep the tables: the global ones are exported and imported with the property library, the project's own are not. A table a format names cannot be removed while it is the last of its name, and `check_format` reports a format that names a table no level has. The additions are backwards compatible. Format additions: address functions `address_byte`, `address_bit`, `address_add(a, bits[, startbit, bitsize])`, `address_byte_add`, `address_word_add` and `address_next_even_byte` work on PLC addresses written `byte.bit` (`2.3`, also after an operand such as `I0.6` or `%IX1.7`, which the result keeps; a number only when it is whole; the result is an address as text), `error(text)` ends a format with an error value (`#ERR`, the text as the error of the property: its tooltip in the property panel and `error` in `get_properties`; `on_error` catches it), and the command `freeze_property` (`object`, `keys`) writes the value a property's format computes as the object's own value in one undo step, where the definition allows a value of its own at an object and no value of the object or the project wins over the format (`reset_property` lets the format apply again). The additions are backwards compatible. `define_function` takes `through`, the pairs of connection points the current passes through (`1:2 3:4 5:6 N:N'`, separated by blanks, commas or semicolons; a pair that is not two designations joined by one `:` is refused), and the function definitions `list_function_definitions` lists and `define_function` returns show it; an empty value declares none. A pair naming a connection point the definition's designations, else its symbol, lack is refused (a connection point without a designation cannot be named: the definition needs designations of its own then), and so are a pair of one point, a point in two pairs and pairs of a definition whose function template is not a meter or a generic function (pairs it already has stay, unused, until its template passes the current again). Without `through` a definition keeps the pairs of its base, also pairs that no longer fit; a call that sets `symbol` or `pins` drops those (declares none), and refuses pairs given in `through` that do not fit; pairs that are the built-in ones of the base's symbol follow a new symbol with built-in pairs of its own or new connection points. `through_inherited` is `true` for a meter or generic definition without pairs of its own (a built-in one other than the energy meters `fn.energy_meter` and `fn.energy_meter_ct`, which have pairs of their own, a copy of one, or one stored before it declared pairs; it keeps inheriting when its symbol or connection points change): it takes those of the built-in definition of the symbol it is placed on, which name the connection points by the labels of that symbol whatever designations the definition has, and `through` shows those of its own symbol. Pairs of its own name the definition's designations: after the designations are written in another order, the pairs need to be written again. Transformer-operated meters (`kwh3_ct`) have a built-in definition of their own, `fn.energy_meter_ct`. The additions are backwards compatible. Validation: `set_properties` and `set_project_defaults` refuse a value outside the `bounds` of its definition (a quantity compared in SI) and one that does not match all of its `pattern`; `define_property` refuses a `pattern` that is no regular expression and takes `protection` (`none`, `read_only`: only imports, scripts and plugins change the values, the editor shows them as not editable; `locked`: every change of a value is refused; a redefinition without it keeps the protection), which `list_property_definitions` shows. The additions are backwards compatible. Protection: the command `set_protection` (`object`: `page:<name>`, `function:<id>` or `device:<tag>`; `off`; `source` `manual` or `automatic`) protects a page, a function or a device, or removes its protection; a command or an edit that changes or deletes a protected page (with what it holds) or function, changes the parts of a protected device or deletes one of its functions, is refused with the reason and changes nothing; only `set_protection` changes the protections, and an `automatic` one never removes a `manual` protection. The addition is backwards compatible. `define_function` takes `residual_release` (a circuit breaker with a residual current release, an RCBO; refused for a definition that is no circuit breaker; without it as the built-in definition of its symbol has it), and the function definitions `list_function_definitions` lists and `define_function` returns show it. The addition is backwards compatible. The check `values_at_disallowed_levels` lists, per property and level, the values kept at a level the definition of a user property no longer allows (roadmap 2.14); its quick fix, the command `remove_disallowed_values`, removes them in one undo step and returns `removed` and `values` (`key`, `level`, `count`). The addition is backwards compatible. Life cycle of user properties: `deprecate_property` (`key`, `deprecated`, `true` by default) marks a property as no longer offered for new use; its values stay, `get_properties` with `all` lists it only at objects where it has a value, and `define_property` keeps the mark. `find_property_uses` (`key`) gives the `count` and the `uses`, each with its `kind`, its `name` and, for an object, the `object` other commands take; an object counts once, whatever it holds of the property, and so does a library item, a setting or a revision that names it. `list_property_definitions` takes `usage` (`used`, `unused` or `deprecated`), which lists only those user properties, each with the number of its `uses`, and always shows `deprecated`. `remove_unused_properties` removes the user properties nothing uses in one undo step (it only lists them unless `dry_run` is `false`), and `remove_property_definition` now refuses a property in use and names the first places. `API_VERSION` is unchanged.

Regions (roadmap 2.37): the built-in plugin `regions` has the commands `add_region` (`page`, `points`, `name`, `kind`, the six aspects, `values`), `update_region`, `delete_region`, `list_regions` and `get_regions_at` (`x` and `y` or `symbol`). `define_property` takes `inherit_from_region`: an object without a value of its own takes the value of the innermost region around it that has one. Left out, a redefinition keeps the flag; asking for it is refused for classes other than device, function, terminal and PLC point, for a format and for a definition that allows no value per object, and a redefinition that keeps it where it can no longer apply drops it. `list_property_definitions` shows `inherit_from_region`, `get_properties` shows `origin` `region`, and `get_page` lists the page's `regions`. An empty value in `values` always removes the value; an array or object as a value is refused. `points` may repeat the first corner at the end (it is left out); a corner more than 1000000 mm from the origin is refused. `assign_model_option` leaves regions out (they follow their page) and answers `skipped_regions` with a `note`. The additions are backwards compatible; `API_VERSION` is unchanged.

Missing words (roadmap 2.35): the built-in plugin `languages` has the command `missing_words` (optional `language`): for each target language of the project (or the one given) `language` and `words`, the distinct lines of the project texts without a translation, each with its `places` (`kind`: `project`, `page`, `symbol`, `text`, `device`, `cable`, `plc_card`, `harness`, `potential`, `pct_loop` or `revision`; `page`; `object`, its id or tag; `field`). `define_property` takes `translate`: the values of a text or multi-line text property are texts in the source language, which the dictionary translates in output of another language and `missing_words` lists. Asking for it on another type is refused, a redefinition without it keeps the flag, and a definition changed to another type drops it. `list_property_definitions` shows `translate`. The check `translations` declares what it reads. The additions are backwards compatible; `API_VERSION` is unchanged.

System dictionary (roadmap 3.11): a dictionary shared by all projects of a computer, the CSV of the dictionary export (the first column the source line, one column per language code, semicolons or tabs) in the file `OPENECRAFT_DICTIONARY` names, otherwise `dictionary.csv` in the data folder of the editor; the editor and the command line read it on start. `OPENECRAFT_DICTIONARY` must name an absolute path; a write replaces the file whole by a rename, so that a program reading it meanwhile sees the old or the new dictionary. The language code heading the first column stays with every line (`import_system_dictionary` counts lines as `imported`): a line the dictionary has in another language and not in the source language of the project gets no translation. It changes no project by itself: `missing_words` gives each line the translation it has as `system` (a code with a region, `de-de`, serves `de` and the reverse), and the command `take_system_translations` of `languages` copies those into the project dictionary as one undo step (`taken`). The command line tools `import_system_dictionary` (`path` or `csv`, optional `file`) add the translations of a CSV to it, the new ones winning, and `system_dictionary` (optional `file`) shows its `file`, `entries` and `languages`; the editor's MCP server leaves both to the headless one. The additions are backwards compatible; `API_VERSION` is unchanged.

Display languages (roadmap F22.3): `set_project_languages` takes `display`, the languages of the project the pages show together in this order (empty: the source language alone), and `separator`, the text between them on one line (empty: one below the other); every command that answers with the languages gives both. `add_text` and `update_text` take `languages`: `source` (as the project says), `stacked`, `side_by_side`, `neutral`, a language code, `dialog` (the language of the user interface) or `display1` to `display5`; the placed properties take the same values. `export` without `language` shows the display languages, with it that language alone.

Machine translation (roadmap 4.13): the command `fill_translations` of `languages` (`language`, `translations`: an object of source line to translation) takes the translations of a machine, an MCP agent that read `missing_words` or a translation service, into the project dictionary as one undo step (`filled`, `skipped`). It fills only lines without a translation into that language: a translation a person made stays. The filled translations are marked as machine-made until a person sets them again (`set_translation`, a CSV import, the system dictionary or the Languages pane, which shows them in the warning colour). `list_dictionary` gives each line the languages of its machine-made translations as `machine` and takes `machine` (a language code) to list only those lines. The project file keeps the marks as `machine` in `data/languages.json`, left out when there are none. The additions are backwards compatible; `API_VERSION` is unchanged.

Translators (roadmap 4.13): `reg.translator(name, title, help, |lines, source, target| …)` adds a machine translation of the project texts that answers one translation per line (`None`: none); an external plugin lists it under `translators` of `describe` and answers the request `translate`. The command `machine_translate` of `languages` (`language`, optional `translator`: the first one when empty) sends the lines without a translation into that language to it and fills its answers like `fill_translations`, as one undo step (`filled`, `skipped`, `translator`). The Languages pane of the editor has a *Machine translation* button for each target language when a plugin offers a translator, and runs it beside the window. A translator gets only the lines and the language codes and runs only on such a command or click; a service it calls keeps its address and key in the settings of its plugin, never in the project. The additions are backwards compatible; `API_VERSION` is unchanged.

Placeholders in the dictionary (roadmap F22.1): `%0` to `%99` in a source line each stand for one whole run of the digits 0 to 9, and the translation puts them where it names them: `Motor %0` translates "Motor 1", and "1.3kw" is `%0.%1kw`. The same number twice stands for the same digits; `%05`, `%100` and a percent sign without digits are text. The entry of a line itself wins, then the one with the fewest placeholders, then the one with the fewest different ones. `set_translation`, `fill_translations`, `import_dictionary`, `import_system_dictionary` and `sync_library` refuse a new translation that names a placeholder its line does not have; `machine_translate` counts one as `skipped`. `missing_words` leaves out the lines such an entry translates, `collect_texts` those that are translated into every target language, `take_system_translations` copies the entry itself, and `suggest_translations` offers it for a typed text it fits. The additions are backwards compatible; `API_VERSION` is unchanged.

Numbered texts (roadmap F22.1): lines of the project texts that differ only in their numbers are one line to translate. `missing_words` gives "Motor 1" to "Motor 40" as one word `Motor %0` with the places of all of them, `collect_texts` makes one entry of them (their own entries without any translation go), a translator gets the one line, and `untranslated` of `list_project_languages` and the check `translations` count it once. A translation given for that line, by `set_translation`, `fill_translations`, `machine_translate`, a CSV or the Languages pane, is the entry with placeholders. At least two different lines of the project must share the form, translated or not: a line alone stays as it is ("24 V DC"). A translator has to give `%0` back: `fill_translations` and `machine_translate` count an answer that lost a placeholder as `skipped`. `API_VERSION` is unchanged.

Translating some pages (roadmap F22.5): `missing_words`, `collect_texts` and the command `run_translation` of `languages` take `pages` (names and ranges) and `working_section`; together they mean the pages in both. The texts of such a scope are those on its pages and those of the devices, PLC cards and cables drawn there; texts of the whole project, like its description, belong to no page. `missing_words` then adds `elsewhere` to each word: the places outside the scope that use it too. `run_translation` (`language`, every target when not given) translates the open texts of the scope with the system dictionary and, only when `translator` names one, with a translator, whose answers are marked as machine-made; `dry_run` lists the `translations` (`language`, `text`, `translation`, `machine`, `elsewhere`) without changing the project, a run without it applies them as one undo step, and `open` counts the texts still without a translation per language. A script and the editor's agents may not name a translator. `remove_project_language` (`language`) removes a target language with all its translations (`removed`: their number); the source language is refused.

The exports `missing_words` (CSV) and `missing_words_xlsx` (Excel) write the open texts of a scope for a translator: the source text, `used_in` and a column per target language (`target`: only one). A CSV cell that a spreadsheet would read as a formula starts with an apostrophe, which the import takes off again. The merger `missing_words` reads the list back through `import_into`, so with a dry run, `only`, `overwrite` and one undo step: texts the project does not have are listed and not taken, an empty cell changes nothing, a translation that names a wrong placeholder or lacks one and a formula without a text are left out with the reason, and a translation a person made stays unless it is overwritten. An exporter whose texts have to stay in the source language calls `Registry::source_texts` after it is registered. The additions are backwards compatible; `API_VERSION` is unchanged.

Quantities of the bill of materials (roadmap F13.13): the exports `bill_quantities_csv` and `bill_quantities_xlsx` of the built-in plugin `devices` write a row for each part reference of a device with the columns `id`, `device`, `part_number`, `description`, `manufacturer`, `position`, `quantity`, `counted` and `editable`, and a row with `editable` `no` for what the program counts beside them. The merger `bill_quantities` reads `id`, `part_number`, `quantity` and, if there, `position` back through `import_into`; an `.xlsx` file has more than one merger, so name it with `merger`. The command `import_bill_quantities` (`text`: the CSV, `dry_run`: true when not given) answers as `import_into` does: `applied`, `changed`, `unchanged`, `ambiguous`, `rows` with the changes or the reason, and `ignored_fields`. The additions are backwards compatible; `API_VERSION` is unchanged.

Texts that are not translated (roadmap F22.1): the commands `add_do_not_translate` and `remove_do_not_translate` of `languages` (`text`: a line, or several) put a line of the project texts on the project's list of texts that stay as they are and take it off again, one undo step each (`added`, `removed`); `list_do_not_translate` gives the list. An entry may have placeholders (`OEC-%0`). A listed text is left unchanged in output of every language, also when the dictionary has an entry for it; `missing_words`, the check `translations`, `collect_texts`, `suggest_translations`, the dictionary CSV and the lines a translator gets leave it out, and `fill_translations` counts it as `skipped`. Its entry in the dictionary stays and counts again once the text is off the list. The project file keeps the list as `keep` in `data/languages.json`, left out when it is empty. The additions are backwards compatible; `API_VERSION` is unchanged.

What is translated (roadmap F22.4): `translation_extent` of `languages` lists the kinds of texts (`text_kinds`: the `kind` and `field` of the places `missing_words` gives, such as `symbol.function_text`, `text.text` or `device.` with the key of a property that has the Translate flag) and the types of pages (`page_types`), each with `key`, `title` and `translated`. `set_translation_extent` (`text_kinds`, `page_types`: keys separated by commas or blanks; `translate`) switches them on or off in one undo step. A text switched off is left unchanged in output of every language and in the display languages of the pages, and `missing_words`, `collect_texts`, the check `translations` and the lines a translator gets leave it out. Its entry in the dictionary stays and still translates the same words elsewhere. The project file keeps what is off as `skip_texts` and `skip_pages` in `data/languages.json`, left out when everything is translated. The additions are backwards compatible; `API_VERSION` is unchanged.

Suggestions while typing (roadmap 4.13): the command `suggest_translations` of `languages` (`text`, optional `limit`, 10 when not given) lists the lines of the project and system dictionaries that contain the text, case ignored, and have a translation into a target language: those that begin with it first. Each has `text`, `translations` (language code to translation, the project's winning over the system's) and `system` (true for a line only the system dictionary has). The function text, the page description and the free texts of the editor offer them in a popup under the field while it is typed; choosing one sets the text and copies the translations the project dictionary does not have into it, as one undo step. Only the dictionaries are read: nothing leaves the computer while typing. The additions are backwards compatible; `API_VERSION` is unchanged.

Placed property texts: the command `remove_placed_property` (`id`, `key`) of the built-in plugin `properties` removes the text of the key, every copy of it, and answers `removed` and `placed`; a key not placed at the symbol and a key another text of the symbol is docked to are refused. `get_page` lists the `placed_properties` of each symbol: `key`, `dx`, `dy`, `size`, `hidden` and `dock_to`. `place_property` and `remove_placed_property` ignore blanks around `key`. The additions are backwards compatible; `API_VERSION` is unchanged.

List properties: a `format` of `define_property` that begins with `each` defines a list (`each point in connection_points`, then `name: point.name` and further parts, one per line). `list_property_definitions` gives its `parts` (`null` for any other property), and `get_properties` a value for every part of every entry, `user.io[2].address`; those keys work in `place_property` too. The command `place_list_property` (`id`, `key`, optional `parts` and `distance` in mm, 5 when not given) places the texts of all entries beside a symbol, one row per entry and one column per part; it answers `added`, the keys of the new texts, and `placed`. A text placed already stays where it is. `eval_format` gives a list as lines of key and value. The additions are backwards compatible; `API_VERSION` is unchanged.

Property gallery: `list_property_gallery` (optional `filter` and `object`) lists the premade properties that ship with the program: `entry`, `name`, `description`, `class`, `format` and `preview` (`object` and `text`: what it gives at the object, or at the first one of the project it gives a text at; `null` for none). They are in no list of the project and are never computed there until `add_gallery_property` (`entry`, optional `key`) adds one as a user defined property, which it answers like `define_property`. A plugin adds entries of its own with `reg.gallery_property(Entry { … })`, an external one lists them under `gallery` of `describe` as data only: `key` (snake_case, unique), `name`, `description`, `class` (`device`, `function`, …) and `format`; a format that does not parse refuses the plugin. The additions are backwards compatible; `API_VERSION` is unchanged.

Automatic function text: the property `function.automatic_text` is the function text entered, else what the format `function.automatic_text_format` gives at the function; without a format it is the path function text of the column. The format is an ordinary value: `set_project_defaults` sets it for the project, `defaults` of `define_function` for a function definition, `set_properties` for one function; a text that is no format is refused. The relation `signal_target` of a connection point leads to the first functions that break its signal, through terminals, plugs and interruption points and on other pages. `enter_automatic_function_texts` (optional `ids`) enters the automatic text of the functions that have none of their own as one undo step and answers `changed`, their ids; without `ids` it leaves released pages as they are, one of `ids` on a released page is refused. The additions are backwards compatible; `API_VERSION` is unchanged.

Local overrides of placement schemes: a text changed at a symbol that uses a scheme (`place_property`, or moved or formatted in the text mode of the editor) is marked as user defined, and placing the scheme again (`apply_property_scheme` without `ids`, `edit_property_schemes`) keeps it. `apply_property_scheme` with `ids` replaces every text. The command `reset_placed_property` (`id`, `key`) takes the scheme's text of the key again; a key the scheme does not place is removed as by `remove_placed_property`. It answers `scheme`, `placed` and `user_defined`. `get_page` gives every symbol of a scheme its `scheme` and `user_defined`, and every entry of `placed_properties` its `user_defined`. A project with such a text is written in format 2026.12.27. The additions are backwards compatible; `API_VERSION` is unchanged.

Further placements: a symbol that shows a function drawn elsewhere (roadmap 2.19) has `placement_of`, the item id of the symbol of that function, in `get_page`; its `label` and `function_text` are those of the function. `update_symbol` with `label` or `function_text` and the property commands change the function, and are refused where it is drawn on a released page.

Placement operations (roadmap 2.19): the built-in plugin `drawing` has five commands for the symbols of a device. `id` is the item id of a symbol; `list_placements` gives for each symbol also `function`, the id of the symbol that holds its function, and `main`, whether that function is the main function of the device or could be it. `place_function` (`id`, `page`, `symbol`, `x`, `y`, optional `rotation`, `mirror` and `exact`) draws the function of `id`, a function or one of its placements, once more. `x` and `y` are rounded to 4 mm; with `exact` they stay as given. The new symbol is a further placement and has to be a single-line or overview symbol; on an overview page any symbol but a P&ID one will do. A function drawn only in single-line takes its multi-line symbol on a schematic page: the new symbol is the function then and the old one its placement, and the answer says so in `function_moved` (`from`, `to`). It refuses this where another symbol has the main function of the device (an auxiliary function stays auxiliary beside it), where the only main function would become a contact, and for a P&ID symbol. `move_placement` (`id`, `x`, `y`, optional `page`) moves a symbol, also to another page; it keeps its id, its tag and its links, and the wires of the page it leaves stay there. Both refuse a graphics page, a representation type that is not active and a second placement of a type other than `overview`; `move_placement` also keeps the function itself off an overview page, unless its symbol is an overview symbol, and the only main function of a device, drawn in single-line. `replace_symbol` (`id`, `symbol`) exchanges the symbol for one with the same number of connection points and refuses another number, which `update_symbol` takes; a further placement stays one with both. An exchange that changes the representation type is checked like a move and refused where it would leave the device without a main function. These three answer with the symbol, its `page` and its representation type (`type`), the first two also with `wires_cut` when the symbol was put into wires. `remove_placement` (`id`) removes a symbol and answers with `removed`, `tag` and `function`, the symbol that holds the function now, or `null` when the function is gone with its only symbol. It refuses the only placement of the main function; an overview or an item of the panel layout does not count as another one. `set_main_function` (`id`) makes the function the main function of its device: its other symbols of a main function become auxiliary functions. It answers with `tag`, `main` and `auxiliary` (their ids), and refuses a function that is in no representation that can hold the main function and, beside other functions, a symbol that draws no main function, such as a contact. A device left with auxiliary functions alone (its main function deleted or given another tag, a copy) gets the first of them as its main function. All five refuse a symbol that belongs to no device, a rail, a duct or another panel item that is no device and a change on a released page. The representation type follows from the page and the symbol. The project setting `project.active_representation_types` lists the active types, their keys separated by commas (`multi_line`, `single_line`, `overview`, `pid`, `fluid`, …; empty: all), and refuses an unknown key; the check `representation_types` warns of symbols of devices drawn in another type. When a function passes to another symbol, by `remove_placement`, `place_function` or the deletion of its symbol, that symbol with its own item id is the function from then on: read the id from the answer or from `list_placements` again. The additions are backwards compatible; `API_VERSION` is unchanged. `link_placement` (`id`, `function`) makes the symbol `id` a further placement of the function `function` of its device drawn elsewhere: a single-line or overview symbol, or a drawing in multi-line on a schematic page with the same kind of function and the same connection point designations, which becomes its pair cross-reference (type `pair_cross_reference`, as in EPLAN). A pair cross-reference has no wires: `link_placement` refuses a drawing with wires and names its wired connection points. The wired function and its pair cross-reference refer to each other, and the main function of the device no longer lists that function. With `function` 0 the symbol is a function of its own again. It answers with `id`, `function` and the representation type (`type`). The project check reports connection point designations of a device used by two of its functions drawn the same way and offers `link_placement` as the quick fix. A terminal drawn once more with `place_function` on a schematic page is a piece of it: wired there and joined to the terminal, with the next free connection points of its part. `distribute_terminal` (`id`, `page`, `x`, `y`, optional `dx`, `dy` and `count`) draws pieces in a row until all connection points of the part are drawn, or `count` of them, and answers with `terminal`, `pieces` and `wires_cut`; `get_strip` lists the `pieces` of each terminal. `optimize_terminals` (`strip`, optional `ids`, `part`, `part_n`, `part_pe`, `part_shield`, `points`, `keep_designations`, `keep_point_designations`, `sort_connected`, `sort_pe` and `scheme`) collects connected pieces into complete terminals; it answers like `get_strip` with `optimized` (for each terminal `id`, `key`, `was`, `drawings`, `points`, `part` and `changed`), `jumpers_made`, `order_changed` and `left_out` (`id`, `key`, `reason`). With `dry_run` it only lists these and changes nothing.

Placements in the panel layout (roadmap 2.19): a panel item of a whole device is the placement `panel_2d` of the main function of its device. `list_placements` gives `function` and `main` for it too; `function` is `null` for one terminal or one article placed by itself and for a device without a main function. Nothing is stored for this: after `set_main_function` the item belongs to the new main function, and `rename_device` renames the item with the device. `place_function` with `enclosure` (optional `face`) instead of `page` and `symbol` places the device of the main function `id` there (`id` may also be a panel item of a whole device: it stands for its function), with the article and the size from its parts, and answers with the item, its `enclosure`, `type` and `function`. It refuses a function that is not the main one, a device already in the panel layout (also with its device group or its valve), a room, and `page`, `symbol`, `rotation`, `mirror` or `exact` beside `enclosure`. `remove_placement` takes the item `id` of a device out of the panel layout; what is mounted on it stays. Its `function` is the function the item showed, which stays in the schematic, or `null` where `list_placements` gives `null`. `move_placement`, `set_main_function` and `replace_symbol` refuse a panel item: `set_panel_item` moves it. The additions are backwards compatible; `API_VERSION` is unchanged.

Plug counterparts (roadmap 2.21): a row of `project.plugs` may have `mate`, the hidden id of the device of its counterpart plug (its tag is the key of that id in `device_ids`); the pins of a plug and its counterpart of the same designation mate when both rows name each other. The built-in plugin `plugs` has the commands `couple_plugs` (`plug`, `counterpart`; a plug coupled before is uncoupled from its former counterpart, a tag that is no plug is refused) and `uncouple_plugs` (`plug`), each one undo step for both plugs, and `get_plug` shows `counterpart` (`id` and `plug`, `null` without one). The plug rows changed, so `API_VERSION` is 2; a plugin written for 1 still runs, and a project it answers with keeps `mate` as it got it.

Plug definitions (roadmap F08.15): a row of `project.plugs` may have `definition` with `kind` (`plug`, `coupling`, `receptacle`), `side` (`Pair`, `Male`, `Female`), `function_text` and `pins`, a map of the designations with the side of each; the plug then exists without a placed pin. A row of the parts of a device may have `pins`, the designations of the plug pins it is on: it is counted once for each. The plugin `plugs` has the commands `define_plug` (`plug`, optional `kind`, `side`, `function_text`, `part`), `add_plug_pins` (`plug`, optional `pins`, `side`; without `pins` those of the housings), `remove_plug_pins` (`plug`, `pins`), `rename_plug_pin` (`plug`, `pin`, `new`) and `set_plug_contacts` (`plug`, `pins`, optional `parts`, optional `side`: `male` or `female`, whose contacts are replaced while those of the other side stay; `list_devices` shows it as the `side` of the part). For a defined plug `get_plug` also shows `definition` and for its pins `defined`, `not_placed` and `contacts`; `list_plugs` shows `definition` and `pins_defined`, `list_devices` the `pins` of a part. The additions are backwards compatible; `API_VERSION` is unchanged.

### Ordered standards

Hosts advertising `library_standards` keep `standards` in the project: `order` (the standards in front of General, the first that has a key wins), `kinds` (lists of single kinds), `pins` (by kind and key, the standard an item stays with) and `libraries` (by standard, its `plot_frame`, `macro`, `page_template`, `plot_style_table`, `title_block`, `report_form` (an object by the name of the report), `report_scheme`, `report_definition`, `table`, `labeling_scheme`, `import_scheme`, `export_profile`, `numbering_scheme`, `property_scheme`, `check_scheme`, `revision_style`, `revision_index_scheme`, `comparison_scheme`, `workflow_bundle`, `symbol` and `component_class` (window and page macros)). A plot frame, 3D macro, page template, title block, report form (key: the name of the report), report scheme (key: `<report>/<name>`), report definition, global replacement table (`table`), labeling scheme, import scheme, export profile, numbering scheme (key: the kind it numbers), comparison scheme, window or page macro or the plot style table is looked up by its key in the standards of the list down to General, the project's own items. A project whose standards held items was written in file format 9, one without in format 8; since format 2026.12.27 every project is written in the newest format. A plugin that answers with a project keeps `standards` as it got it; fields and kinds the host does not know are kept too.

Property arrangements, check schemes, revision styles and the numbering schemes of the revision index are referred to by the library ID of an item: `scheme` of a symbol, `scheme_id` of `check_settings`, `style` and `index_scheme` of `revision_marking`. Such a reference stands for the key of the item that has the ID, in General or in any other standard, and the key is looked up in the list, so a change of the list changes the item and leaves the reference as it is. An item renamed by a sync keeps its ID, so the reference follows it. When a change takes the item away and another standard has one of its name, the reference gets the ID of that one; when symbols of a released page would have to change for it, the change is refused, naming the page. When an item file is deleted by hand, nothing can refuse it: the check `standards` then warns of the choice whose item no standard has any more. When an arrangement comes from another standard after `set_standards`, `pin_library_item`, `copy_library_item`, `remove_library_item` or `sync_library`, its symbols are placed by it again on the pages that can change. A change after which no standard would have an arrangement symbols use, or the check scheme, the revision style or the numbering scheme of the revision index chosen, is refused. While a standard shadows them, the commands that change these items refuse it, also `set_check`, `set_message_level`, `set_message_type` and `import_check_scheme`, which change the check scheme in use. `list_property_schemes` and `list_check_schemes` give `standard`.

A standard of the project can hold symbols too: under their own `user:` key, or under the key of a shipped symbol, which they are then drawn in place of. `copy_library_item` with `kind` `symbol` copies a symbol of the project into a standard, with `as` (`coil`) under the key of the shipped symbol. When a symbol drawn in place of a shipped one differs from it in more than the drawing, the answers of `set_standards`, `copy_library_item`, `remove_library_item` and `pin_library_item` have `symbol_differences`, a list of `key`, `standard` and `differs` (`points`, `function`, `connections`: bridges, internal points, fluid ports and directions), and the check `standards` says it: the nets of the pages may differ then. In calculations and the simulation it stays what the shipped key is. The symbols the project holds for a standard are asked for before the shipped ones of the same name, so a project's `nfpa` comes before the shipped `nfpa`. No placed symbol changes: every page that places the key draws the symbol found first, and exports do the same. A change after which a symbol would have other connection points (designation and position) than before is refused and names them, because wires end there; so is one after which no standard would have a symbol that pages place. The shipped symbols cannot be copied into a standard or removed from one.

`adopt_us_conventions` (plugin `standards`) takes up the US conventions in one step: the project property `project.units` becomes `in` (lengths, coordinates and new dimensions in inches), `nfpa` goes in front of the standards and `Tabloid ladder (NFPA)` becomes the default frame of the pages that choose none; it answers with `units`, `default_frame` and `standards`.

The built-in plugin `standards` has the commands `list_standards`, `set_standards` (`order`, `kind`), `copy_library_item`, `remove_library_item`, `pin_library_item` (an empty `standard` takes the pin back; refused when there is none) and `resolve_library_item` (`kind`, `key`). `set_library_master` (`folder`; empty takes it back) sets the master library of General, a folder of the company that `sync_library` takes as its `source` when none is named and the editor compares with when the project is opened (`masters` of `list_standards`). `set_library_follow` (`mode`: `offer` or `apply`; `followed` of `list_standards`) sets how the project follows that master: with `apply` the editor takes the items newer in the master without asking, as one undo step, when the project is opened and on *Synchronize library…*, and offers only the rest (never a new item, one changed on both sides, a newer project copy or a pinned item); refused without a master library, and taking the master back takes the mode with it. `list_standards` names the kinds a standard can hold in `can_hold` and those that stay General's in `general_only` (`kinds` and `reason`). `set_standards`, `pin_library_item`, `copy_library_item` and `remove_library_item` answer with `changed`: the plot frames, title blocks, report forms, report schemes and report definitions, the global replacement tables the formats name, the labeling scheme chosen and the numbering schemes of the kinds whose items keep a number that differ after the change (`kind`, `key`, `from` and `to`: the standards, null for a built-in item), their `pages`, which of these are `released` and their `report_blocks`; released pages change too. For a property arrangement `pages` are the pages whose symbols are placed by it, and the `released` ones keep the texts they have. `set_standards` and `remove_library_item` are refused, naming the pages, when a plot frame, a title block, a report scheme or a report definition the pages (or report blocks) use would no longer be found (a title block with the name of a built-in one falls back to that; a report without a form of its own shows all its columns), and when a format would lose its replacement table or the marking the labeling scheme chosen. Editing or deleting an item a standard shadows is refused by `set_frame`, `delete_frame`, `set_title_block`, `title_block_from_dxf`, `add_title_block_image`, `rename_title_block`, `delete_title_block`, `set_report_scheme`, `move_report_column`, `define_report`, `delete_report`, `save_page_template`, `delete_page_template`, `save_panel_macro`, `import_plot_styles`, `define_replacement_table` and `remove_replacement_table` (level `global`), `set_marking_scheme` (choosing it is not refused), `move_marking_column`, `set_import_scheme`, `remove_import_scheme`, `set_export_profile`, `remove_export_profile` and `set_numbering_scheme`; `list_page_templates` and `list_title_blocks` give `standard` (the standard an item comes from, null for a built-in one) and count an item as `builtin` only while no standard has it; `list_report_schemes`, `list_report_definitions`, `marking_schemes`, `list_import_schemes`, `list_export_profiles` and `list_numbering_schemes` give `standard` too; a property library that is loaded leaves out the replacement tables a standard shadows; `parts_company_forms` leaves out the plot frames, title blocks, report schemes and report definitions a standard shadows and lists them in `shadowed`. The check `standards` lists the plot frames, title blocks, report forms, report schemes and report definitions of the pages, the replacement tables of the formats, the labeling scheme chosen and the numbering schemes of the kinds whose items keep a number taken from a standard further down the list than the first that has their kind. Names of standards are lower-cased and hold letters, digits, `_`, `-` and `.` only; names in a project file are normalised the same way when it is read (`general` is General: its items in `libraries` are left out). `copy_library_item` copies only into a standard of the kind's list. A shared project goes to format 9 on the project server only while no other session has it open (the save is refused until they close), since sessions of older builds would not notice the change. The additions are backwards compatible; `API_VERSION` is unchanged.

### Item numbers of the project

The symbols and function definitions of the project keep an item number of their own (roadmap 3.7), by the numbering scheme of their kind (`list_numbering_schemes`): `number` of a symbol and of a function definition in the project file, left out when empty (a project that holds one is written in format 2026.12.27). `set_item_number` (plugin `numbering`; `kind` `symbol` or `function_definition`, `key`, `number`, empty takes it back) gives it in one undo step and refuses a number that does not fit the scheme, that another item of the kind has (for a function definition also a shipped one), or whose connection points segment (the fifth; `n` for any number) differs from the item's connection points; `set_numbering_scheme` (`kind`, `segments`: objects with `key`, `name` and `step`, or `remove`) gives the project a scheme of its own for one of the two kinds (`numbering_schemes` in the project file, left out when empty; the library kind `numbering_scheme`, which a standard can hold too), changes no number and answers with the items whose number does not fit (`misfits`), and the segment `points` of such a scheme is the one compared; `list_numbering_schemes` gives the schemes that apply in the open project with the standard they come from (`standard`; `null`: shipped); `list_item_numbers` (`kind`, optional) lists the items with their `number` (`null`: none). `list_function_definitions` and `define_function` show `number` (a shipped definition its derived one); a copy under another key (`from`) does not take the number of its base. The check `item_numbers` reports such numbers written into the files by hand. The additions are backwards compatible; `API_VERSION` is unchanged.

Hosts advertising `item_numbers` in `project_features` keep these numbers, the schemes and the order below in the project. The order of the symbol tree of the Insert center (roadmap 3.7) is `order` of the project's numbering scheme of the kind `symbol`: the number of a symbol, or the one a group stands for, and its sort key; left out when empty, and a scheme without `segments` has the shipped ones. `move_symbol_tree_entry` (plugin `numbering`; `number`, and `before`, `after` or `reset`) moves an entry among those of its group in one undo step, changes only sort keys and answers with the numbers of the group in their `order`. The additions are backwards compatible; `API_VERSION` is unchanged.

The command `edit_routing_path` (plugin `routing`; `enclosure`, `id`, and optionally `points`, `height`, `width`, `kind`, `classes`, `reserve`, `name`, `closed`, `length`) changes a routing path in one undo step (roadmap 2.27); what is not given stays, empty `classes` allow all. `closed` and `length` are new fields of a path in the project file, left out when they say nothing (they need format 2026.12.27, in which every project is written). The additions are backwards compatible; `API_VERSION` is unchanged.

`preferred` of `edit_routing_path` and `closed` and `preferred` of `set_panel_item` (cable ducts only) set the ways the routing keeps off or takes a detour for; `add_routing_path` and `edit_routing_path` take a `face` (such as `door`, `left` or `plane1a`) on which `points` and `height` are given, the mounting plate by default. The three fields `RoutingPath::preferred`, `PanelItem::closed` and `PanelItem::preferred` are left out of the project file when false (format 2026.12.27).

The commands `add_route_rule` (plugin `routing`; `wire` as `from|to`, `through` and `avoid` with IDs of cable ducts, routing paths and door crossings, optionally `position`), `edit_route_rule` (`id`), `move_route_rule` (`id`, `position`) and `remove_route_rule` (`id`) change the ordered list of routing rules, one undo step each; `list_route_rules` gives the rules with their steps and problems (roadmap 2.27). The first rule has the highest priority. The check `route_rules` reports each step that is skipped. `route_rules` is a new field of the layout in the project file, left out when empty (it needs format 2026.12.27, in which every project is written): `{"id": 7, "applies_to": {"Route": "-K1:2|-X1:1"}, "steps": [{"take": "Through", "object": 12}]}`. Instead of `wire` a general rule has `potential` (a name), `class` (`power`, `control` or `signal`) or `all` (`cables` or `wires`), exactly one of them; `list_route_rules` gives the same key back, and the project file has `{"Potential": "24V"}`, `{"Class": "Signal"}`, `"Cables"` or `"Wires"` in `applies_to`. Since format 2026.12.27 the list also holds how a route is laid by hand: a rule with the target `{"Route": "<route>"}` (which `{"Wire": …}` is still read as) whose steps are `{"point": {…}}` and `{"beside": {"route": …, "from": {…}, "to": {…}}}`. The layout field `controls` keeps only the layer and the stripped ends of a route; its older `points`, `slant_end` and `follow` are read and become such rules. The commands for routes keep their names, parameters and answers; `list_route_rules` gives these rules under the key `route`, and `edit_route_rule` refuses them. Such a rule may hold several `beside` steps, in order: the route runs beside each between its `from` and `to`, and the automatic routing lays the way between two of them; `follow_route` takes `stretch` (from 1) for a further one and answers the routes it follows further on under `further`. The additions are backwards compatible; `API_VERSION` is unchanged. `through` and `avoid` also take segments of a harness with a stored topology, as `-WH1:S1` (roadmap 2.42): the step is `{"take": "Through", "segment": 31}` and leads the wires that run in the harness; `closed` of `set_harness_segment` keeps all wires out of a segment (format 2026.12.28).

The commands `add_door_crossing` (plugin `routing`; `enclosure`, `y`, and optionally `leaf`, `width`, `length`, `kind`, `classes`, `name`), `edit_door_crossing` (`enclosure`, `id` and what changes) and `remove_door_crossing` (`enclosure`, `id`) change the crossings of the door leaves, one undo step each; `list_door_crossings` gives them with their problems, which the check `door_crossings` reports too (roadmap 2.27). Wires, cables and the calculated length of hoses go through them: first through one for their kind or class, then the nearest. `leaf` counts from 1 in the commands. `door_crossings` is a new field of an enclosure in the project file, left out when empty (it needs format 2026.12.27, in which every project is written), where `leaf` counts from 0: `{"id": 7, "name": "C1", "leaf": 0, "y": 700, "width": 50, "kind": "Wires"}`. The additions are backwards compatible; `API_VERSION` is unchanged.

The command `field_edit_segment` (plugin `field`; `segment`, and optionally `a`, `b`, `kind`, `width`, `height`, `classes`, `divider`, `reserve`, `part`, `length`, `bend_radius`, `closed`, `name`) changes a segment of the route network of the plant in one undo step (roadmap 2.27); what is not given stays, empty `classes` allow all. No cable is laid in a segment that is `closed`; `field_add_segment` takes `closed` too, and `field_plan` shows it. `closed` is a new field of a segment in the project file, left out when it is not set (it needs format 2026.12.27, in which every project is written). The additions are backwards compatible; `API_VERSION` is unchanged.

### Library item hashes

`list_library_items` (plugin `library`, read only) lists the library items of the project
(parts, symbols, title blocks, plot frames, macros, report schemes and the other kinds a
project folder writes as files of `library/`), each with `standard` (`general`, or the
standard of the project that holds it), `kind`, `key`, `id` and `hash`.
`kind` lists the items of one kind only: `part`, `symbol`, `title_block`, `plot_frame`, `macro`, `report_scheme`, `property_scheme`, `function_definition`, `property`, `table`, `page_template`, `layer`, `report_form`, `rule_set`, `plot_style_table`, `dictionary`, `labeling_scheme`, `page_type`, `report_definition`, `check_scheme`, `view_definition`, `revision_style`, `revision_index_scheme`, `segment_definition`, `script`, `numbering_scheme`, `comparison_scheme`, `component_class`, `workflow_bundle`, `macro_update_scheme`, `member_numbering`, `designation_scheme`, `parts_import_scheme`; another name is an error that
lists these.

`pin_library_revision` (`kind`, `key`; `unpin` takes it back) pins a library item at the
project's revision: `sync_library` and the *Synchronize library* dialog list it with the case
`pinned` and neither replace nor remove it, also when the source is newer, and a `take` of it is
refused. The pins are kept in `standards.revision_pins` (by kind, the IDs of the items, so that a
pin follows a rename); `list_library_items` gives them as `revision_pins`. `unpin` also takes such an ID as `key`: the
pin of an item that is gone is found by no key.

A sync takes an item newer in the source unasked only when the histories show that the source's state was made from the
project's. When the project went back to its state from one the source went on to (an undone sync, an edit back), the item is
`both_changed` and the project's side is proposed, also with an older date. When the project's state is not that of its last
revision, or the source went past it and back, it stays `source_newer` but is not taken. Both rows have `uncertain` (the date
and author of the project's state), a note says so, and `take` with the name takes the item. An edit of its own that the
project took back does not count, nor does an item without revisions. While the history of the project cannot be read whole,
every item is taken only by its name; the notes say what is wrong. No command repairs damaged lines: restore the files in
`history/` from git or a backup.

`publish_library` (command line, MCP and the editor's assistant) sends items the other way, to the master library or
the folder `target`. It lists what would be sent unless `dry_run` is `false`, since undo does not reach that folder.
Sent are the items newer in the project (`newer`); one the master does not have (`new`) only with `items`
(`<kind>:<key>`, separated by commas: only these) or `new`. One marked `uncertain` (the date and author of
the master's state) goes only when named: the histories do not show that the project's state was made from the one the master
has now, such as after an undone sync, also with an edit after it, or when the master has no history of the item. Sending it
overwrites that state for everyone, and the answer warns of it. The others are listed with their case and never written, also when named:
`newer_in_master`, `both_changed`, `no_history`, `removed_in_master` and `removed_in_project`. To send an item
changed on both sides, take the master's with `sync_library`, then change the item again, or undo that step and name the item: the project's item then
follows the master's. The revisions go into the master's `history/`, with an entry `publish_library` in the
name of the sender. The send holds the lock file `journal/library.lock` in the master's folder and compares again under it, so of
two people who send at once the second is judged by what the first sent. Nothing is sent while the master's history or
library cannot be read whole, or when the master is a project of another file format: open it with this version and save it
first. An item with no place in the master is listed with the reason and does not keep the others back. A locked folder, one that cannot be written and a file changed
meanwhile are errors, and nothing is written. In the editor an agent sends only to the master library the project names.

A standard other than General has a master library of its own: `set_library_master`, `set_library_follow`,
`sync_library`, `publish_library` and `pin_library_revision` take `standard` (one the project names; General when left out). A sync
is of one standard: it reads the files in `library/<standard>/` of its master, takes the same cases as General's,
and changes neither the list, the pins nor the items of another standard. Its rows carry `standard` and are named
`<standard>:<kind>:<key>` (`acme:title_block:Client`), also in `take`; General's names stay as they are. A new or
renamed item after which the project would find an item it uses in another standard is not taken by default: its
row has `moves` (`from`, `to`: the standards, null for a built-in item; `used_by`: the pages and report blocks,
empty when the project as a whole uses it), and `take` with its name takes it. The answer has `changed`, as that
of `set_standards`, and a take after which a page would no longer find its item is refused, naming the pages.

The hash is the BLAKE3 hash, in 64 hex digits, of the item's content in a normal form: the
`item` of its file as JSON without blanks, the keys of every object sorted by their UTF-8
bytes. In strings only `"` and `\` are escaped (`\"`, `\\`) and the control characters,
U+0000 to U+001F, as `\b`, `\f`, `\n`, `\r`, `\t` or else `\u00xx` with lower-case hex
digits; every other character stays UTF-8. An integer of 64 bits (a number written without
`.` and exponent, from -2^63 to 2^64-1) is written exactly as its digits, also above 2^53. A
whole float within 2^53 is written as an integer (`60.0` as `60`), except -0.0, which keeps
its sign and is written `-0.0`. Every other float is written in the shortest form that reads
back as the same value, as serde_json 1.0.154 writes it (with zmij): with a decimal point when
its leading digit is from 10^-5 to 10^15 (`0.00001`, `123.456`), otherwise with an exponent
that has its sign and no leading zeros (`1e-7`, `1e+21`, `1.5e+300`).

The ID, the key and the name of the envelope are not hashed. Where the item holds its name
(`key` of a symbol, `number` of a part, `name` of a title block), a rename changes that field
and so the hash; the form of a report kind (`report_form`) does not hold the report it is for,
so renaming it keeps the hash. The ID says that two items are the same. The hash equals that
of the item in its file, and a save that changes nothing keeps it.

An entry is not listed when its key is empty, when another entry of its kind has the same key,
or when its key gives the file name of another entry; each such entry is named under `skipped`
with `kind`, `key` and `reason` (`empty_key`, `repeated_key`, `same_file`), so a repeated key
gives one entry for every entry that shares it. A repeated key or a shared file name keeps the
whole kind in its data file instead of one file per item, and so does an empty key in the
kinds kept in one data file; parts and symbols write an entry with an empty key to a file of
its own. The other entries of a kind kept in its data file are still listed, with the hash
their own file would have. The addition is backwards compatible; `API_VERSION` is unchanged.

```json
{"items": [{"standard": "general", "kind": "symbol", "key": "user:x", "id": "0193a4c2-…", "hash": "9f2c…"}], "skipped": [{"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}, {"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}]}
```

### Stored scripts

A project keeps scripts: sequences of commands that run as one change with one undo step. `define_script` (`definition`) stores one after checking it, `list_scripts` lists them and `delete_script` (`name`) removes one. Each script is a command of its own, `script_<name>`, with the parameters it declares: the command line, the MCP server and `batch` offer it like any other command, and `batch` with `dry_run` shows what it would change. The editor lists them with the commands of the plugins (Plugins tab, command search), under Stored scripts; its assistant and AI agents call them as tools, and allowing a script allows the commands it calls, not its name. A script that changed since it was chosen does not run: a `batch` cannot define a script anew and call it.

```json
{
  "name": "describe_pages",
  "help": "Describes the pages of a list",
  "params": [{ "name": "prefix", "kind": "str", "help": "Text before the page name" }],
  "steps": [
    { "command": "list_pages", "result": "pages" },
    {
      "command": "set_page",
      "for_each": "pages",
      "as": "page",
      "if": "page.symbols > 0",
      "args": { "page": { "=": "page.name" }, "description": { "=": "prefix & \" \" & page.name" } }
    }
  ]
}
```

- An argument is a literal or an expression of the format language, written as `{"=": "…"}`. Expressions read the parameters, the element of a `for_each` (`item`, or the name in `as`) and the answers kept by `result`; lists count from 1, and an object in a list is named by its position (`pages[1].name`), not by a filter. A field an answer does not have is empty.
- A parameter with a `default` can be left out of a call.
- `for_each` names a list of a parameter or an earlier answer, `if` leaves out a run whose expression is not true. A run of a script calls at most 10,000 commands, goes through at most 100,000 elements of its lists and keeps at most 32 MB of answers.
- A step that fails takes the whole script back. Every command is checked as if it were called alone: the rights of the user, and the folder and the tools an MCP server is limited to.
- A script calls commands of plugins only: no other script, no tool of the session such as `save_project`, not `machine_translate`, and no `simulate` with a PLC outside the simulation.
- With `on` a script runs by itself after a change of the project: `"on": {"kinds": ["created"], "objects": ["symbol"]}`, the `areas`, `kinds` and `objects` of an `events` entry, `{}` for every change. Its parameters get what changed by their names: `created`, `changed`, `moved`, `deleted`, `objects` (all four), `pages` and `enclosures` the ids, `areas` the names, `everything` whether anything may have changed; any other needs a default. With an `on` that is not empty `pages`, `enclosures` and `areas` hold only what its `areas` name (`pages`, `layout`, …). It runs like the edit of an event handler: as an undo step of its own, not after an undo or the change of another user, not after its own change, and at most eight scripts and plugins after one another.
- A script comes with the project, maybe from someone else. It runs by itself only where the user allows it: the command line and the MCP server take the names from the environment variable `OPENECRAFT_SCRIPT_TRIGGERS` (separated by commas, `*` for all). The editor asks the first time a script is to run, and remembers on this computer the script as it is: one that was changed is asked for again. Where it is not allowed, a message on the command line says once that it did not run. Called by its name it runs as before.

### Records of plugins

A plugin can keep data of its own in the project: records of a kind it declares, in Rust with `reg.record_kind(name, kind)`, as an external plugin under `record_kinds` of `describe` (data only, no request follows). The key of a kind in the project is `<plugin>.<name>`.

```json
{"record_kinds": [{"name": "point", "title": "Measuring point", "version": 1, "fields": {
  "name": {"title": "Name"},
  "limit": {"title": "Limit", "type": "number", "merge": "max"},
  "tags": {"title": "Tags", "type": "list", "merge": "union"},
  "device": {"title": "Device", "type": "object"}}}]}
```

The `type` of a field is `text` (default), `number`, `flag`, `list` (of texts) or `object` (the ID of an object of the project). `merge` says what a merge of two branches, or the replay of changes, takes where both sides changed the field differently: `conflict` (default: it is reported), `ours`, `max`, `min` or `union` (a list with what either side added). Raise `version` with every change of the fields: a project keeps the definition of the highest version it has seen.

`list_record_kinds` lists the kinds, `list_records` (`kind`) the records, `set_record` (`id` or `kind`, `fields`) creates one or changes the fields given, and `delete_record` (`id`) deletes one. A command of the plugin may also change `records` of the project it answers. Each change is an undo step, and an undo takes back only the fields it set. The definition is stored in the project with the first record, so undo, comparison and merging work without the plugin; only editing needs it. The addition is backwards compatible; `API_VERSION` is unchanged.

### Operations of plugins

A plugin can name what it does to the project: an operation of a kind it declares is a command whose steps carry the kind (`<plugin>.<name>`) and the parameters, in the log, in the lines of the journal and the history (`operation`) and in the `steps` of an event. In Rust it is `reg.operation_kind(name, (title, help), params, changes, run)`, as an external plugin an entry of `operations` in `describe`, answered by the request `apply`. The front ends offer it like any command of the plugin.

`changes` lists what the operation may change: record kinds of the plugin by their name, and parts of the project by the name of their field (`pages`, `layout`, `devices`, …). An operation that changes something else fails and changes nothing. The steps hold what was changed, so undo, redo, a merge and the replay of a journal do not ask the plugin again and work without it.

In the answer `records` creates records (`kind`, `fields`) or changes them (`id`, `fields`), like `set_record`, and `deleted_records` deletes them by their ids. A `kind` without a dot is one of the plugin itself. A changed `project` is taken first. The addition is backwards compatible; `API_VERSION` is unchanged.

### Before a deletion

A plugin can look at a deletion before it is made and refuse it: in Rust with `reg.before_removal(name, title, kinds, |prj, removed| …)`, as an external plugin under `before_removal` of `describe`, answered by the request `before_removal`. `kinds` names the kinds of object it is asked about (as in `objects` of an event, empty: all).

The check is asked once per step, with the ids of everything the step deletes by kind and the project before it. A command, the editor and the tools of the command line take a refused step back and show the message. An external program has 2 seconds, because the user waits; one that fails or takes longer refuses nothing, and its error is shown (`removal_checks_failed` in the answer of a command). Undo, redo and merges do not ask. The addition is backwards compatible; `API_VERSION` is unchanged.

### Property editors

A plugin can help to fill in a property: with a list of values to choose from, or with a dialog of its own. In Rust: `reg.property_choices(name, title, &["device.mounting_site"], |ask| …)` answers a list of `PropertyChoice` (`value`, `title`), and `reg.property_dialog(name, title, keys, form, value)` answers a `PropertyForm` (`title` and `fields`, as the parameters of a command) and then turns the filled-in fields into the value. `ask` holds the project, the `objects`, the `key` and the `value` they have. An external plugin lists its editors under `property_editors` of `describe` and answers `property_choices`, or with `"dialog": true` the requests `property_form` and `property_value`. `objects` names them as `set_properties` does (`device:-K1`).

The Properties pane, the values in the property database and the shared properties of several symbols show a button beside the field: an arrow for a list, three dots for a dialog. So do the cells of *Edit in table* whose column shows the property, except on a released page or where a working section keeps them. Free typing stays as it is. The editor is asked once when the user opens it, beside the window; an external program has 30 seconds, and its error is shown in the list or the dialog. An editor never writes: the value goes the way of a typed one, as one undo step, and is refused like one.

`list_property_editors` (optional `key`) lists the editors: `name`, `title`, `keys` and `dialog`. `get_property_editor` (`editor`, `object`, `key`, optional `fields`) asks one and answers `choices`, or `title` and `fields` of its dialog, or with `fields` the `value`; `set_properties` writes it. The built-in editor `used_mounting_sites` offers the mounting sites the project already uses. The additions are backwards compatible; `API_VERSION` is unchanged.

### Page types

Every page has a page type, a library item (kind `page_type`) that decides how the page behaves: `list_page_types` lists the built-in types (one per page kind: `schematic`, `cover`, `report`, `mounting`, `drilling`, `overview`, `graphic`, `document`, `installation_plan`, `model_view`) and those of the project with `key`, `name`, `base`, `flags` (`analysed`, `autoconnect`, `report`, `graphic`, `planning`, `topology`), `origin` and `document_kind`. `define_page_type` (`key`, `name`, `base`, `flags`, `remove`) adds or changes a type of the project based on a built-in one (a new type starts with the flags of its base; a type with the key of a built-in one takes its place; a change that the pages of the type could not take is refused); `set_page_type` (`page`, `type`) gives a page a type based on the built-in type of its kind and refuses a graphic type for a page with functions. `set_page_template_type` (`name`, `type`) does the same for a page template of the project, whose pages then get the type; `list_page_templates` and `list_pages` give the `type`, `list_pages` also `analysed` (whether the page is analysed). `set_page_tree` takes `page_type` as a level. The netlist, the device index, the cross references and the numbering take only the pages of an `analysed` type; on other schematic and overview pages only the single-line and overview symbols belong to their devices. The additions are backwards compatible; `API_VERSION` is unchanged.

### Connections and nets in requests

Hosts advertising `analysis_reads` know two more names in `reads`: `connections` and `nets`. The requests `check`,
`report` and `report_step` of such an entry carry the results of the analysis in `analysis`, so that a plugin does not
derive them from the pages:

```json
{ "method": "check", "name": "loose_ends", "project": { },
  "analysis": {
    "connections": [{
      "key": "12:0-34:1",
      "from": { "page": 0, "symbol": 12, "pin": 0, "device": "-K1", "designation": "-K1:A1" },
      "to": { "page": 0, "symbol": 34, "pin": 1, "device": "-X1", "designation": "-X1:3" },
      "net": "L1", "potential": "L1", "number": "17", "color": "BK", "cross_section": "1.5", "wire_type": "", "part": "", "length": 0.0, "description": "",
      "cable": "", "core": "", "harness": "", "joint": "", "route_traced": true,
      "wires": [{ "page": 0, "id": 56 }] }],
    "nets": [{
      "name": "L1", "named": true, "fluid": false, "mixed": false,
      "points": [{ "page": 0, "symbol": 12, "pin": 0, "device": "-K1", "designation": "-K1:A1" }],
      "wires": [{ "page": 0, "id": 56 }] }] } }
```

`connections` are the point-to-point connections, `nets` the nets with terminals bridged. A `page` is the index of the
page, as in the answers of a plugin (`list_connections` gives the ID instead), and `symbol` serves as their `item`: an entry
that reads no pages can point there too. `joint` is the code of the jumper that joins the ends, empty for a wire. A net
that is not `named` has a generated name (`N14`), which changes with the nets before it. Hoses and pipes are not in
`connections`; `nets` has them with `fluid`.

The result is kept until one of the rows sent changes: renaming a device or deleting a wire asks the plugin again,
moving a symbol without a change of the wiring does not. A page inserted before others changes the indices and asks
again. `analysis` has only what the entry names and is missing without it. It is missing too when `reads` has another
name the host does not know: the entry then gets the whole project, so a missing `analysis` does not mean that there are
no connections. A host without
`analysis_reads` sends such a plugin the whole project and no `analysis`, and refuses a WASM plugin with these names.

### Source and target of connections

Hosts advertising `connection_source_target` give each connection of `list_connections` its
source as `from` and its target as `to`. The first rule that decides wins: an exchange of
the ends (`layout.connection_sources`, pairs of `source` and `target` connection points such
as `-K1:13`), a preset on a connection point of a placed function (`pin_ends` of the symbol,
pin index to `Source` or `Target`; two ends with the same preset decide nothing), the source
a drawing states (directed T-junctions, drawn wire targets, the cables of a page with a
cable per connection), then the project option `wire_settings.source_by`: `Placement`
(default, the end placed first: page, then left to right, top to bottom) or `TagOrder` (the
end whose device tag with its structure identifiers comes first, then the connection point;
ends without a tag keep the placement). `wire_settings` takes `source_by` (`placement` or
`tag_order`). `exchange_connection_ends` (plugin `wiring`, `from`, `to`) exchanges the ends
of one connection as one step; terminations and the other data of each end are stored by
connection point, so they change roles with it. `set_connection_point_end` (`id`, `pin`,
`end`: `source`, `target` or `none`) sets the preset. Old files load unchanged; the
additions are backwards compatible and `API_VERSION` is unchanged.

```json
{"source": "-K2:A1", "target": "-K1:A1"}
```

### PLC gateways

A plugin can link the simulation to a PLC outside it: TwinCAT, PLCSIM Advanced, a soft PLC on another computer. It
lists **PLC gateways** under `plc_gateways` of `describe`: `name`, `title`, `run` (the program, started in the folder of
the plugin like its `run`) and `params` (its settings, such as an AMS Net ID). The host makes each one a PLC backend
beside the built-in program (`list_plc_backends`; a Rust plugin adds one with `reg.plc_backend(PlcBackend { … })` and
`PlcKind::Link`) and starts its program once per simulation run, with the environment variable
`OPENECRAFT_PLC_GATEWAY` set to the name of the gateway. Program and host then exchange one JSON object per line on its
stdin and stdout; lines of stdout that are no JSON object are left out, and the end of what it writes to stderr comes
with the error that stops the run.

```jsonc
// host -> gateway, once
{"hello": {"api": 1, "cycle": 0.01, "mode": "lockstep", "args": {"ams_net_id": "5.1.2.3.1.1"},
           "points": [{"name": "Start", "address": "%I0.0", "type": "BOOL", "input": true},
                      {"name": "Valve", "address": "%Q0.0", "type": "BOOL", "input": false}],
           "program": "Valve := Start;"}}
// gateway -> host, within 10 s
{"ready": {"modes": ["lockstep", "free"], "missing": []}}
// each cycle of the PLC, answered within 2 s
{"scan": {"time": 1.23, "inputs": {"Start": true}}}
{"outputs": {"Valve": true}}
// at the end; a program still running shortly after is stopped
{"stop": {}}
// instead of an answer: stops the run with the message
{"error": "ADS error 1861"}
```

- Values: `BOOL` as `true` / `false`, `INT` as the raw number (analog 0 to 27648), `REAL` as a number (volts). The
  names are those of the points; the gateway qualifies them as its PLC needs (`GVL_IO.Start`, like the export
  `plc_twincat`). An output the answer leaves out keeps its value.
- `program` is the PLC program of the project in Structured Text, for a gateway that runs it (a soft PLC); one that
  links a PLC with a program of its own leaves it aside.
- `mode`: `lockstep` (the default) is one cycle of the PLC per `scan`: the gateway writes the inputs, lets the PLC run
  one cycle and reads the outputs (TwinCAT with TC1701 External Control, PLCSIM Advanced). `free`: the PLC runs on its
  own clock, the gateway writes the inputs and reads the outputs, and the simulation follows the clock of the computer
  at speed 1. `ready.modes` says what the gateway can do; the host refuses a run in a mode it does not list.
- `ready.missing`: names the PLC does not know; the run starts without them and lists them.
- The editor talks to the gateway on a thread beside its window, so a PLC that answers slowly or not at all never holds
  it up; the command line waits for it. `simulate` takes `plc`, `plc_args`, `plc_mode` and `all_scenarios`; the MCP
  server starts a gateway only when it was started with `--allow-plc <names>`. The project check plays the scenarios
  with the built-in program. Gateways are not available in the browser. The addition is backwards compatible;
  `API_VERSION` is unchanged.
