# Schema evolution and versions

How the model changes without breaking files: forward-only upgrades, support window and the baseline format.

**In short:** files and versions only move forward. Old files always open after the user agrees to upgrade them; an
older app never opens a newer file ([D-R5](../roadmap/decisions.md#d-r5), as in EPLAN).

| Change | How it is done |
| --- | --- |
| Add a property or kind | A registry entry and a new version; values of a shipped property are moved into it by the upgrade step |
| Rename | A forward upgrade step |
| Remove | Move the data first |

Old operations are upgraded when read, never rewritten. Every line of the operation journal and of `history/` names
the version of its operation format (`"v"`), so a reader knows which upgrade steps to apply.

- **Forward only:** files are upgraded on open. This also fixes silent data loss: today's model drops unknown fields
  on save.
- **Old files always open:** upgrade steps are kept, plus a standalone converter for very old formats, because machine
  documentation must stay readable for years.
- **Baseline:** the format of the first release with this architecture is the start (`arch/next` writes format 4
  today). From then on every version
  only moves forward from the one before, and every later release can upgrade every file written since the
  baseline. Files from before the baseline are converted once, by the converter, on the way in.
- **Upgrade before opening:** a project in an older format asks the user to upgrade it to the current format. Yes
  makes a backup and upgrades it; no leaves it closed and the open project as it was. A backup that cannot be made
  does not open the project. The editor keeps a file or folder on the computer as `<file>.format<N>.bak` (a
  project folder or split project as a copy of its folder; `<file>.format<N>.<k>.bak` when that name holds another original); an archive, a file of the vault and a file the browser
  cannot write back stay as they are, and the question says that saving writes over a file or folder the browser
  writes back to. The editor's own recovery copy is exempt; when it is attached to a file or folder of an older
  format at start-up, the editor asks before it is written there, and no detaches it (Save asks for a new place).
  Share links, the projects of a server, compared projects, templates and the files importers read are not written
  over and are not asked about. The command line and MCP tools read one without asking
  and ask only before writing it over: `open_project` with `upgrade` agrees, `--project` refuses to write
  it without `--upgrade` (`convert_project` upgrades it) and batches of project properties skip it. A project in a newer format than the app is not opened at
  all, locally or on a server: the message names the file format of the project, the version of this app and the
  newest format it opens, and tells the user to update OpenECraft (the table below gives the release that first
  opens a format). The editor, the command line and MCP tools, the project server
  and the merge driver refuse it; a recovery copy of a newer format is not restored at start-up. Unknown fields of
  a newer file therefore never need to be kept.
- **Upgrade before saving:** up to format 2026.12.21 a project was written in the oldest format that held it, and one
  in format 8 to 11 that came to hold what only format 2026.12.20 keeps was asked about before the file or folder was
  first written in format 2026.12.20 (`store::raised_from`), with the same backup
  (`store::keep_original`). Since format 2026.12.22 every project is written in the newest format (`Project::file_format`),
  so an older one is upgraded when it is opened and `store::raises` holds for no project; the rest of this point
  describes the question as it was asked until then. No writes nothing: the project stays unsaved, and a project folder takes no changes
  (`Session::hold_raise`) until the user agrees, at the next Save, or undoes what needs the format. A file the browser
  writes back to and a folder kept in the browser are asked about without a backup. The command line and MCP tools
  refuse to write it without `upgrade`. A project the running session saved first is not asked about, nor are the
  projects of a server, which have no original on the computer.
- **Git:** the upgrade is a commit of its own ("Upgrade project to format N"), so the diffs of real work stay small.
  Everyone on the team then needs an app that reads format N; the merge driver refuses a file in a format newer
  than its own and tells the user to update the app (it checks `project.format` of the index, `*.oecp` of a split
  project and `project.json` of a project folder; git runs the driver only on files both sides changed, so an
  upgrade on one side alone merges without it and is refused when the project is opened), and the merge analysis ([3.31](../roadmap/phase-3-project-file.md#3-31))
  warns before a pull that brings a newer format.
- **Same version on a server:** a server, and the host of a shared session, accept only clients of their own
  version, and upgrade every project to their format before anyone opens it. Updating a team means updating server
  and clients together. Built so far: the project server upgrades a project at the first save that changes it, while no
  other session has it open, and keeps the state before in `.backups/<name>/format<N>/` of its data directory
  (`project-server/src/backup.rs`); it asks nobody.
- **Support window:** each release is supported for a fixed period. Local installations get a warning when theirs
  ends, not a lock. Usage counts are anonymous and opt-in.

## File formats and releases

Files name no writer version, so this table tells which release a format needs.

The formats 0 to 11 were counted. Every later format is named after the date of the release that introduces it
(`2026.12.18`, [#1152](https://github.com/nilres/OpenECraft/issues/1152)), so the name tells a user how old a
build must be to open the file. Dated formats order after every counted one and among themselves by date
(`FileFormat` in `crates/openecraft-model/src/model/file_format.rs`); upgrade steps stay keyed by the format they
upgrade from. A file holds a dated format as the number `20261218`: the builds of the counted formats read it as
a format far newer than theirs and refuse the file with their message to update (a text would be read as format 0
by their merge driver and by their check before a file is written over). The text form `"2026.12.18"` is read
too, and the command line, the MCP tools, the messages and the backup names (`<file>.format2026.12.18.bak`) show
the dated form.

**Unreleased work:** `NEWEST_FORMAT` in `crates/openecraft-model/src/model.rs` is the one place that names the
format of the work since the last release. Until a change needs a new one it is the format of the last release
(2026.12.20, written by 0.1.7, which named 11, the last counted format, after its date; [releasing](../releasing.md));
it is 2026.12.28 now, after 2026.12.27, written by 0.1.8. A format raised after a
release is named after the date of the change that raises it and renamed to its release's date at that release.
A development build therefore writes a format that every later release reads, as an older format upgraded with
a backup, and that no earlier release reads. The test `newest_format_is_named_where_the_release_names_it`
(`model/file_format/tests.rs`) checks this table, the step of the release and, for a release tag, that the
newest format is a released one.

| File format | First release that opens it |
| --- | --- |
| 0, 1 | 0.1.0 (written by development builds before it) |
| 2 | 0.1.0, which writes it up to 0.1.5 for projects without the data of format 3 |
| 3 | 0.1.5 writes its (upstream) format 3 for projects with designations, further aspects, letter codes or mounting planes; the format 3 with hidden object ids is opened from 0.1.6 |
| 4 to 7 | 0.1.6 (written by its development builds only) |
| 8 | 0.1.6, which writes it |
| 9 | 0.1.6: ordered standards (roadmap 3.6); only a project whose standards other than General hold items, and no regions, is written in it |
| 10 | 0.1.6: regions (roadmap 2.37), whose structure identifiers are written by row; only a project that holds regions is written in it, every other stays in format 8 or 9 |
| 11 | development builds before 0.1.7 only; 0.1.7 opens it as an older format and keeps the original before it writes the file in 2026.12.20 |
| 2026.12.20 | 0.1.7, which writes it: connection numbers on points placed for them and planned connections (roadmap 2.20), further placements and auxiliary functions (roadmap 2.19), messages accepted by a key that names the objects of the finding (roadmap 2.34), settings of device tags of its own, whose formats are expressions of the format language ([#1062](https://github.com/nilres/OpenECraft/issues/1062); 0.1.6 reads only the `{letter}{n}` syntax, which is converted when read), plugs coupled to a counterpart, the order of terminals and plug pins as keys on their symbols, multi-level terminal blocks by the ID of their bottom terminal and jumpers as links between terminals (roadmap 2.21), PLC stations and bus connections that refer to their bus system by ID (roadmap 2.30), part references with ids and roles (roadmap 2.22), the values of built-in properties as property rows, numbers with a unit in SI ([#1211](https://github.com/nilres/OpenECraft/issues/1211); 0.1.6 reads no rows of built-in properties; the values the model reads without the project, `properties::MODEL_KEYS`, stay in the maps); only a project that holds one of them is written in it. Opening an older project moves its wire numbers onto such points, its accepted messages onto such keys the order of its strips and plugs into keys, the levels of its strips into blocks, its jumpers by number into links and the names of its bus systems into IDs and gives its part references ids and roles, and moves the values of built-in properties into rows, numbers with a unit in SI, so its next save is in format 2026.12.20 |
| 2026.12.21 | development builds: the IDs of properties written as `"client.counter"` (`PropId`, [#1211](https://github.com/nilres/OpenECraft/issues/1211) step b), where 2026.12.20 wrote numbers; part variants (`Part::variant_of` and `Part::variant`, which 0.1.7 shows without the data of their base or drops); PLC cards, remote I/O and bus connections that refer to their station by ID (roadmap 2.30 PR 2), which 0.1.7 would read as unassigned; only a project that holds a property ID (a value row, a property of its own), a part variant, a check scheme with trades (`CheckScheme::trades`, which 0.1.7 would drop on a save), a dictionary entry with placeholders (`Motor %0`, F22.1, which 0.1.7 takes as a literal text and leaves the texts it fits untranslated; an older entry that has `%0` to `%99` as plain text counts too), an item number of a symbol or function definition of the project (roadmap 3.7, dropped on a save too), a symbol with inputs or conditions (roadmap 2.48, which 0.1.7 cannot read), a panel item mounted by a pair of points (`PanelItem::pair`) or a constraint between panel items (`Enclosure::constraints`, roadmap 2.26, both dropped on a save too), a property text changed at a symbol of a placement scheme (`PlacedProp::local`, roadmap 2.8, dropped on a save too) or a PLC station was written in it, every other stayed in 2026.12.20 or older. Opening an older file reads its numbers as the same IDs: a built-in property keeps its number, a custom one of client `c` numbered `(c + 1) × 65536 + k` becomes `"c.(65536 + k)"`; it gives its stations IDs and moves the names its cards, remote I/O and connections refer to them by into IDs, so its next save is in format 2026.12.21 |
| 2026.12.22 | development builds: every project; the device or cable of a holder (symbol, wire, connection and cable definition, enclosure, panel item, harness end and connection, cable accessory, side table) is written by its ID (`{"id": 17}`, a connection point `{"id": 17, "pin": "A1"}`) (roadmap 2.2b PR 5c), and the rows of the tables by device, the layings of routes and the fluid links are keyed by IDs (`~17`, `~17:A1\|~23:B2`; split layout 9, folder layout 26, PR 5d), and older layouts are read as they are; since split layout 10 (folder layout 27, plan 3.25 PR 5) without a new format the rows of the tables by device are in group files of 16 by the ID of the device, refused by older builds by their layout. It also holds a closed routing path or one with a set length (`RoutingPath::closed`, `RoutingPath::length`, roadmap 2.27), the routing rules of the panel layout for a wire, a potential, a class, all cables or all wires (`Layout::route_rules`, `RuleTarget`, roadmap 2.27), a closed segment of the plant network (`Segment::closed`, roadmap 2.27) and the crossings of a door leaf (`Enclosure::door_crossings`, `DoorCrossing`, roadmap 2.27), which 0.1.7 would drop on a save. A merge keeps the name row of a device or cable that only one side still has, marked `removed`, so that what names it by ID shows its tag; the next save leaves the row out. The texts that are not translated (`Languages::keep`, F22.1) came with it. The core of a cable a wire is on is kept on the core row of the cable that carries its connection (roadmap 2.29), not on the wire, where the rows read the same; opening a project moves it there. Opening a file of an older format converts it and keeps the original before it is written. The shield of a cable is kept as its shield row (roadmap 2.29 PR 3c: the row over all cores or of extent `none`, with the ends it is connected at), not in `shielded` and `shield_ends`; opening a project moves them there. A line other than a cable keeps its medium (`Cable::media`: `conduit`, `pipe`, `hose` or `busbar`, roadmap 2.29 PR 4; left out for a cable, so a project of cables writes nothing new). |
| 2026.12.24 | development builds: every project; the points of a route laid by hand and the route it runs beside are steps of a routing rule for that route (`RouteStep::Point`, `RouteStep::Beside`, `RuleTarget::Route`, roadmap 2.27), where 2026.12.22 held them beside the rules (`Layout::controls`, which keeps the layer and the stripped ends only). Opening an older file puts these rules at the head of the list, the rules a wire has of its own before them; opening alone writes nothing. A merge with a side of the older form converts that side and gives the rules for one route one ID. Such a rule may hold several `beside` steps, in order with its points. Also a frozen report block (roadmap 2.33), whose state a build without it would drop on a save; the hash of the report a block was generated from needs no newer format: without it a block is only told out of date by its pages. Also working sections (`ViewDef::working_section`, roadmap 2.39), which a build without them reads as plain views and saves so. Also the ID of a report block and of the block of a page (`ReportBlock::id`, `ReportPart::block_id`, roadmap 2.33): opening an older file links the pages by the names they hold and derives the IDs from the names, so that two branches that open it apart agree; the names stay in the file, by which a build without the IDs finds the pages (it drops the IDs and the least rows of a group on a save). It also holds the configuration projects of the PLC stations, which a station refers to by ID (`Hardware::configurations`, `Station::configuration`), and the structure data of a PLC card: CPU and CPU name, roles, placed on the head station, its key in the manual order of its rack and its subdevices (`PlcCard::cpu`, `cpu_name`, `bus_coupler`, `power_supply`, `bus_distributor`, `on_head`, `sort_key`, `subdevices`, F10.1), the function definition group and the subdevice of a PLC point, the drives of a function and their device type as rows of the built-in properties 527 to 530 (`plc.function_group`, `plc.subdevice`, `function.drive`, `function.drive_device_type`) and the device type of a drive part (`Part::drive_device_type`, F10.1 PR 2) and the width factor of a text of a symbol (`Prim::Text::width_factor`, left out when it is 1, roadmap 1.22), the points a PLC card keeps without a placed symbol (`PlcCard::points`), the channel designation of a PLC point as built-in property 539 (`plc.channel_designation`) and the channel data of a function template (`FunctionTemplate::channel`, `signal_type`, `signal_range`, `data_type`, F10.2 PR 1); older files have none, so opening one changes nothing. A line left by a move also names the connection point it was at, by the ID of its symbol and the number of the point (`MovedLine::symbol`, `point`, roadmap 1.25); both are left out where there is none, and an entry of an older file is found by its position as before. A development build from before these fields drops them on a save. It can also hold files collected from its links (`Project::collected_files`, roadmap 3.23), which the builds before would drop; they show a link to one (`document:<name>`) as text and do not open it. The format also holds a closed or preferred cable duct and a preferred path (`PanelItem::closed`, `PanelItem::preferred`, `RoutingPath::preferred`, roadmap 2.27), which a development build from before them drops on a save |
| 2026.12.27 | 0.1.8, which writes it for every project: what the development formats 2026.12.21, 2026.12.22 and 2026.12.24 hold (the rows above), the last of them named after the release. 0.1.8 opens files of these three as older formats and keeps the original before it writes them in 2026.12.27; 0.1.7 refuses it |
| 2026.12.28 | development builds: every project; the line types of symbol graphics by name (`Dash`, [#1594](https://github.com/nilres/OpenECraft/issues/1594)), which 0.1.8 cannot read, the outline of a device box that is no rectangle and its texts in the scale of the page (`SymbolInst::outline`, `scale_texts`, F04.5), what AI agents may change of the checks with their changes and suggestions, the seals of inspection reports (`sealed`), the macros with parameters a project keeps (`Project::component_classes`, roadmap 2.49), the children of a macro box (`MacroBox::children`, roadmap 2.49), the texts of a part per language, its prices per currency and the rule of a variant (`Part::descriptions`, `notes`, `prices`, `variant_rule`, roadmap 4.4), the definition of a plug and the plug pins a part of a device is on (`PlugData::definition`, `PartRef::pins`, F08.15), the side of those pins (`PartRef::side`, F08.17), the mounting points and the macro of a part (`MountingData::points`, `Part::native_macro`, roadmap 4.5), the display languages of a project and the languages a free text shows (`Languages::display`, `separator`, `TextItem::languages`, roadmap F22.3), what generated a page and its macro box (`Page::made_by`, `MacroBox::made_by`, roadmap 2.24), the configurations of the project (`Configuration::instances`) and the components of a macro (`Macro::components`), both roadmap 2.24, a retired symbol (`UserSymbol::retired`, F05.4), which 0.1.8 would drop on a save; older files have none, so opening one changes nothing |
