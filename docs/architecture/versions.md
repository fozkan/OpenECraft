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
| 2026.12.28 | development builds: every project; what it holds beyond 2026.12.27 is listed [below](#what-format-20261228-holds) |

### What format 2026.12.28 holds

One entry per line, not wrapped, under the area it belongs to: pull requests that each add one then seldom change the
same lines. Put a new entry where it fits in its area, not always at the end. Each of these is left out of a file that
has none, and 0.1.8 would drop it on a save, unless its entry says otherwise; older files have none of them.

**Pages and graphics**

- The structure aspects and the document kind that only describe a page (`Structures::describing`, [#1957](https://github.com/nilres/OpenECraft/issues/1957), F03.1); 0.1.8 shows them in the full names of the pages again.
- The line types of symbol graphics by name (`Dash`, [#1594](https://github.com/nilres/OpenECraft/issues/1594)); 0.1.8 cannot read them.
- The layer the connections of a potential or of a connection definition point are drawn as (`PotentialDef::layer`, `ConnDef::layer`, F06.6).
- The views of a 3D model view page placed by hand and what they take from the page (`ModelView::placed`, `defaults`, [#3171](https://github.com/nilres/OpENECraft/issues/3171)).
- The inside of the door as a view: of a model view page (`ViewDir::DoorInside`), which 0.1.8 cannot read, and of a mounting layout page (`FaceView::door_inside`), and the background of the device tags (`tag_background`).
- What new dimensions take (built-in properties 553 to 555, `project.dimension_ends`, `project.dimension_decimals`, `project.dimension_spacing`, F02.11).
- A dimension of a page can be of a radius, a diameter or an angle (`DimKind`), which 0.1.8 cannot read, with the second leg of an angle (`Dimension::leg`), and have a prefix, a suffix and line ends.
- A page can have break points (`JunctionKind::Break`, F06.1), a kind of connection symbol; 0.1.8 cannot read it.
- The rules of path function texts (built-in properties 556 to 560, `project.path_text` and those of the kinds of functions, F02.13).
- The width of the row strip of a plot frame (`PlotFrame::row_strip`, [#2766](https://github.com/nilres/OpenECraft/issues/2766)).
- The rungs a free text numbers as a ladder (`TextItem::rungs`, [#2766](https://github.com/nilres/OpenECraft/issues/2766)).
- The display languages of a project and the languages a free text shows (`Languages::display`, `separator`, `TextItem::languages`, roadmap F22.3).
- The page type of a page template (`PageTemplate::type_key`, [#3149](https://github.com/nilres/OPENECraft/issues/3149), F02.2) and the page type as a level of the page tree (`page_type` in `Structures::page_tree`), which 0.1.8 keeps and leaves out of the tree.
- The kinds of texts and the types of pages that are not translated (`Languages::skip_texts`, `skip_pages`, F22.4); 0.1.8 translates them.
- The supplementary field of a structure identifier and what it was called before its first rename (`StructureSegment::supplement`, `original`, [#2019](https://github.com/nilres/OpenECraft/issues/2019), F03.4).
- The supplementary field of a code of a page aspect, such as a document kind (`Code::supplement`, [#2019](https://github.com/nilres/OpenECraft/issues/2019), F03.4).

**Devices and symbols**

- The outline of a device box that is no rectangle and its texts in the scale of the page (`SymbolInst::outline`, `scale_texts`, F04.5).
- The mark of a symbol whose tag was adopted from its neighbour (`SymbolInst::adopted`, F04.4); without it the tag counts as typed.
- Where a function looks for the tag it adopts (built-in property 568, `function.tag_search_direction`, F04.4); 0.1.8 keeps the value and does not read it.
- A retired symbol (`UserSymbol::retired`, F05.4).
- The tags a newly placed symbol and a pasted device get (`DeviceTags::insertion`, `paste`) and the groups of devices that get no number (`not_numbered`), whether copies count the number before the letters (`paste_prefix`, F25.8), left out at their default.
- The functions a project keeps unplaced with their data (`ModelOptions::unplaced`, F04.12).
- Whether a conductor runs through a current transformer in one piece (built-in property 569, `function.conductor_passes`, F06.10); 0.1.8 draws two connections.
- Splices and line connectors, a function of a symbol of their own (`Func::Splice`, F06.10), which 0.1.8 cannot read, and the pairs of their connection points a conductor runs through uncut (built-in property 574, `function.continuous_points`).

**Parts**

- The texts of a part per language, its prices per currency and the rule of a variant (`Part::descriptions`, `notes`, `prices`, `variant_rule`, roadmap 4.4).
- The mounting points and the macro of a part (`MountingData::points`, `Part::native_macro`, roadmap 4.5).
- The monitored parts of the project (`Project::monitored_parts`, F04.13).
- The default and the removed symbol variants of a part (`Part::eplan_choices`).
- The symbol of a function of a part and the mark of its default function (`FunctionTemplate::symbol`, `default`).
- The copies of symbols a part carries (`Part::symbols`).
- The class of a part in a classification system (`Part::class`, built-in properties 575 and 576, `part.class`, `part.class_name`, F13.14).
- The import schemes of parts (`Project::parts_import_schemes`, F13.14), a library kind of their own (folder layout 36, archive version 27).

**Interruption points**

- The further settings of how a cross reference is written and the prefixes by kind of target page (`CrossRefs::format`, F07.4).
- The representation types that do not refer to each other (`CrossRefs::unreferred`, F07.1).
- The text of interruption points on fluid lines (`CrossRefs::fluid_interruption_text`, F17.10).
- The rows and the limit of the references of an interruption point (`CrossRefs::interruption_columns`, `interruption_limit`, F07.3).
- An interruption point can be the source of a star (`function.star_source`, F07.3); 0.1.8 keeps the value and does not read it.
- The place of an interruption point among those of its name (`SymbolInst::sort_key`, which terminals and plug pins have too, F06.11); 0.1.8 keeps the key and does not read it.

**Terminals and plugs**

- The definition of a plug and the plug pins a part of a device is on (`PlugData::definition`, `PartRef::pins`, F08.15).
- The reports a terminal strip is left out of (`StripData::left_out`, F08.1).
- The side of those pins (`PartRef::side`, F08.17).
- The terminal types *Switching* and *Diode* (`terminal.type`, F08.2); 0.1.8 keeps the value and does not offer it.
- The PLC address and the type of a terminal in a report definition (`plc_address`, F08.14; `type`, F08.2) and as columns a report form names; 0.1.8 keeps the names, shows an error in such a column of a definition and leaves those of a form out.
- The terminals drawn open (`SymbolInst::opened`, F08.8).
- The terminals with swapped sides (`SymbolInst::sides_swapped`, F08.3).
- A further placement that is a piece of a distributed terminal (`SymbolInst::piece`, F08.9); 0.1.8 would also take the wires at a piece for open.
- The numbering schemes of terminals and pins (`Project::member_numberings`, F08.13), a library kind of their own (folder layout 34, archive version 25).
- The numbering schemes of wires and devices (`Project::designation_schemes`, F25.3), a library kind of their own (folder layout 35, archive version 26), and the filter and the hidden numbers of the wire numbering (`WireNumbering::filter`, whose lists `trades`, `functions` and `conductors` are stored beside `skip_kinds`, and `WireNumbering::hidden`); 0.1.8 drops them, numbers every connection of the other kinds and shows the numbers.
- The groups of the wire numbering (`WireNumbering::groups`, F25.4), in the project and in its schemes; 0.1.8 drops them and numbers all connections by the settings alone, in the next run.
- The main terminals of a strip with the parts of their areas (`SymbolInst::area_start`, `area_part`, `StripData::no_main_terminals`, F08.5).
- The designation a function template of a part gives the terminal that fills it (`FunctionTemplate::designation`, F08.13).
- The stripping length and the tightening torque of a connection point (`ConnectionPoint::strip`, `min_torque`, `max_torque`, F06.15).

**Connections and potentials**

- The wire type, the part and the length a connection definition point gives (`ConnDef::wire_type`, `part`, `length`, F06.6).
- A connection definition point can be for the wire number only (`ConnDef::number_only`, F06.5).
- The grouping a connection definition point gives its connection (`ConnDef::group`, F25.4).
- The wire type and the part of a potential and of the wire defaults, and the part of a connection class (`PotentialDef::wire_type`, `part`, `WireDefaults::wire_type`, `part`, `ConnectionClass::part`, F06.4).
- Whether the wire defaults pass on through the potentials (`WireDefaults::through_potentials`, F06.4).
- The wiring order of a net at a definition point on it (`ConnDef::order`, `star`, F06.13).
- The rules for the wiring order of the nets (`WireSettings::wiring_rules`, F06.13) and whether an order was worked out by them (`ConnDef::worked_out`, F06.13).
- The wiring order of every net a release keeps (`Revision::wiring`, F06.13).
- The frequency of a potential and its counter potentials (`PotentialDef::frequency`, `counters`, F06.12).
- The core pair a connection definition point asks for (`ConnDef::pair`, F06.6).

**Cables and routes**

- The place of the texts of a cable definition line and the properties it shows (`CableDef::text_offset`, `shown`, [#2762](https://github.com/nilres/OpenECraft/issues/2762)).
- The place of its shield (`CableDef::shield_offset`, [#2749](https://github.com/nilres/OpenECraft/issues/2749)).
- The name of a drawn shield (`CableDef::shield_name`, F09.2).
- The shield a cable shield symbol connects (`SymbolInst::shield`, [#2749](https://github.com/nilres/OpenECraft/issues/2749)).
- The function text of a cable and its cores with cross-section (built-in properties 551 and 552, `cable.function_text`, `cable.size`, [#2762](https://github.com/nilres/OpenECraft/issues/2762)).
- The unit the lengths of cables are shown in (`WireSettings::cable_length_unit`, F09.10).
- The colour cable cores are drawn in (`WireSettings::core_colors`, F09.1).
- Which cores of a cable are twisted with each other (built-in property 573, `cable.core_pairs`, `Cable::core_pairs`, F06.6).
- The standard cable whose cores a definition line drawn by hand gives (`WireSettings::standard_cable`, F09.10).
- How the routes laid by hand lie (`RouteRule::way`).
- Which cables the cable generation made (`Cable::generated`, F09.7).
- Which cable definition lines it made (`CableDef::generated`, F09.7).
- The preselection list of cable parts with its spare cores (`WireSettings::cables`, F09.9).
- The cables whose part is chosen by hand only (`Cable::manual_part`, F09.9).
- The rules for the source and target of cables (`WireSettings::cable_ends`, F09.6).
- The cables with their ends exchanged (`Cable::exchange_ends`, F09.6).
- The extra length a device gives the field cables that end at it (built-in property 565, `device.field_cable_extra_length`, F09.13).

**PLC**

- The active point of a safety channel pair (built-in property 545, `plc.active_channel`, F10.2 PR 2).
- A point without sensor / actuator search and the settings of target tracking of symbolic addresses (built-in properties 546 to 548, `plc.no_target_search`, `project.plc_symbolic_automatic`, `project.plc_symbolic_fallback`, F10.6 PR 1).
- What target tracking takes as a target and the address scheme of new PLC stations (built-in properties 563 and 564, `project.plc_targets_alike`, `project.plc_scheme`, F10.9 PR 2).
- The user-defined data type a symbolic address is in (built-in properties 566 and 567, `plc.udt_name`, `plc.udt_type`, F10.6 PR 2).
- The free symbolic addresses of a PLC card (`PlcCard::free_addresses`, F10.6 PR 3).

**Macros, options and generated pages**

- The macros with parameters a project keeps (`Project::component_classes`, roadmap 2.49).
- The children of a macro box (`MacroBox::children`, roadmap 2.49).
- What generated a page and its macro box (`Page::made_by`, `MacroBox::made_by`, roadmap 2.24).
- The structure identifiers a configuration gave a page it generated (`MacroBox::structure`, roadmap 2.24).
- The fingerprints that show what was changed by hand on a generated page (`MacroBox::drawn`, `rows`, `prints`, roadmap 2.24).
- What a user took out of the generated set (`MacroBox::detached`, roadmap 2.24).
- The configurations of the project (`Configuration::instances`) and the components of a macro (`Macro::components`), both roadmap 2.24.
- A macro can have a version, a source project and a source (`Macro::data`), and a macro box holds them with the description of its macro and the names of what was entered at the box (`MacroBox::data`, `description`, `data_typed`, F12.4).
- A macro keeps the layers its graphics are on (`Clip::layers`, F12.1), left out when empty. 0.1.8 ignores them: the graphics keep the names of their layers, which are then new layers with default settings where it inserts the macro.
- A macro can hold several pages (`Macro::pages`, `MacroVariant::pages`, F12.1), and its kind is then `Pages` (`MacroKind`), which a build without them does not read: it refuses the file, also a macro library file, instead of dropping the further pages. The editor stores such macros apart from the others of its library (`macro_pages` beside `macros`), so that 0.1.8 still reads those and keeps these.
- A project option can be a choice of a group (`ModelOption::group`, F12.6) and have sections (`ModelOption::sections`, F12.6).
- The update schemes of macros (`Project::macro_update_schemes`, F12.5), a library kind of their own (folder layout 33, archive version 24).

**Reports and schemes**

- The workflow bundles and the comparison and import scheme a project uses (`Project::scheme_bundles`, roadmap 2.53).
- The description and the structure of the pages of a report block and how they are numbered (`ReportBlock::description`, `own_structure`, `numbering`, F14.3, F14.4).
- The condition of the project that says whether a report block applies (`ReportBlock::condition`, F14.6).
- A filter of a report form can be negated or switched off (`RowFilter::negated`, `inactive`, F14.4); 0.1.8 would apply such a filter the plain way round and drop them on a save.
- The columns of a report form that start a new page when their value changes (`ReportForm::new_page`, F14.4).
- The headings of a report form, the subtotals below their rows and the sums carried to the next page (`ReportForm::headings`, `subtotals`, `carry`, F14.5), and the rows of a fixed page that are headings or sums (`PageTable::marks`).
- What an import of a project left out (the record `import_report` of `Project::import_sources`, roadmap 4.1); 0.1.8 keeps the record and does not show it.
- A page can show the report *Cutout legend* (`ReportKind::CutoutLegend`, F26.7); 0.1.8 cannot read it.
- A page can show the report *Terminal diagram by connection point* (`ReportKind::TerminalPoints`, F08.14); 0.1.8 cannot read it.
- A page can show the reports *Assembly overview* and *PLC card overview* (`ReportKind::AssemblyOverview`, `PlcCardOverview`, F14.1); 0.1.8 cannot read it.
- A page can show the report *Title page* (`ReportKind::TitlePage`, F14.1); 0.1.8 cannot read it.
- A page can show the report *Placed macros* (`ReportKind::PlacedMacros`, F14.1); 0.1.8 cannot read it.
- A page can show the report *Connection tracking* (`ReportKind::ConnectionTracking`, F14.2); 0.1.8 cannot read it.
- The report scheme a device or a cable names for itself (built-in properties 570 and 571, `device.report_scheme`, `cable.report_scheme`, F14.4); 0.1.8 keeps the value and does not read it.
- A page can show the reports *Parts list (per device)*, *Plug overview*, *Manufacturers and suppliers*, *Symbol overview*, *Forms documentation*, *Plot frame documentation* and *Project options overview* (`ReportKind::DevicePartsList`, `PlugOverview`, `PartCompanies`, `SymbolOverview`, `FormsOverview`, `FrameOverview`, `OptionsOverview`, F14.1); 0.1.8 cannot read them.
- The position numbers of the bill of materials (`Project::bill_numbers`, F13.13).
- A labeling scheme can have the columns for the part of what is marked (`Column::PartNumber`, `TypeNumber`, `OrderNumber`, `Manufacturer`, `Description`, F14.12); 0.1.8 cannot read it.

**Exports**

- An export profile can name exports and parameters that came after 0.1.8 (`ExportProfile::exporter`, `options`); 0.1.8 keeps them on a save, but refuses to run such a profile, as it does not know them: the export `pdf_zip`, the parameter `file_name` of the exports with a file per page, the parameters `text_from`, `text_to` and `text_middle` of the lists for wire machines (F14.12), and `folders` where it is new (F21.7).
- The parameter `read_only` of the PDF exports in an export profile (F21.7); 0.1.8 treats it in the same way.
- The options `page`, `since` and `style` of an export profile can be empty (F21.7); 0.1.8 keeps them until the profile is changed there.
- The parameter `fast_web_view` of the PDF export in an export profile (F21.7); 0.1.8 treats it in the same way.
- The parameters `zoom` and `bookmarks` of the PDF export in an export profile (F21.7); 0.1.8 treats them in the same way.
- The parameter `bookmark_text` of the PDF export in an export profile (F21.7); 0.1.8 treats it in the same way.
- The export `pdf_documents` with its parameter `skip_missing` in an export profile (F21.7); 0.1.8 treats them in the same way.
- The parameter `languages` of the PDF exports in an export profile (F21.8); 0.1.8 treats it in the same way.
- The parameter `device_pages` of the PDF exports in an export profile (F21.8); 0.1.8 treats it in the same way.
- The parameter `device_filter` of the PDF exports in an export profile (F21.8); 0.1.8 treats it in the same way.
- The parameter `jump_chain` of the PDF exports in an export profile (F21.8); 0.1.8 treats it in the same way.
- The parameters `device_areas`, `device_properties` and `part_properties` of the PDF exports in an export profile (F21.8); 0.1.8 treats them in the same way.

**Checks, safety and sizing**

- What AI agents may change of the checks, with their changes and suggestions.
- The seals of inspection reports (`sealed`).
- The earth resistance of the supply (`Supply::earth_resistance`).
- The sizing tables of the project, with the conditions those of the NFPA ask for (`Conditions::nfpa`).
- Whether the motors behind a protective device run together (built-in properties 549 and 550, `device.motors_together`, `project.motors_together`).
- The statement that the second channel of a safety subsystem is identical (`Subsystem::identical`).
- A safety subsystem may be without a category (`Subsystem::category`), which 0.1.8 would read as category 3.

**Harnesses**

- The nodes, segments, protections and fixings of a harness have a number as their ID, one of the IDs of the project, and a name (`Node::name` and the like), and the ends of a segment, a protection, a fixing and a further part refer to a node or a segment by its ID (roadmap 2.42), where the formats before held one text as both. Reading an older file keeps the text as the name and derives the ID from it and the harness, so that two branches that open the file apart agree; a reference to a node or segment that is not stored keeps its text, works by name as before and is reported. The harness interface (JSON), KBL and the commands name them by name as before.
- A segment can be closed (`Segment::closed`) and a step of a routing rule can name a segment (`RouteStep::Segment`).
- A harness can be laid out in an enclosure (`Harness::space`, its ID), and its nodes and curves are then coordinates of that enclosure; a node can be mounted on an item of the panel layout (`Node::item`, its ID, with the place the item had then, `Node::mounted`).
- A segment template can hold the values of new segments (`SegmentTemplate::presets`).
- What the bill of materials has of a harness (built-in property 562, `project.harness_material`, roadmap 2.42).
- A view definition can list the harnesses (root `harness_item` of `ViewDef`, roadmap 2.42); 0.1.8 keeps the definition as it was read, as one of a kind it does not know.

**Panel layout**

- The dimensions on the faces of an enclosure (`Enclosure::face_dimensions`) and the units the panel layout is shown in (`Layout::units`, left out for mm).
- The saved views of the 3D view (`Layout::views`).
- A saved view can name the setting that leaves the harnesses out (`layout_hide_harnesses` in `LayoutView::shown`, roadmap 2.42), which a build that does not know it passes over.
- A saved view can name the setting that shows the connection preview (`layout_connection_preview` in `LayoutView::shown`, F16.2), which a build that does not know it passes over.
- A cutout can be a slotted hole, a hexagon or an octagon, have a corner radius and be turned (`PanelItem::cutout`, F16.10), left out for a rectangle along the axes and a round one, or have the outline of its own corners (`PanelItem::outline`), left out for every other shape; 0.1.8 would cut a rectangle and drop it on a save.
- An item whose holes and cutouts the machine does not make (`PanelItem::not_machined`, F26.1); 0.1.8 would make them and drop it on a save. The field is left out while the item has no setting of its own; false says that the machine makes them although the surface is made by hand.
- The clearances of an item given by hand (`PanelItem::clearances`, F16.2), left out without one; 0.1.8 would check those of the part and drop them on a save.

**Manufacturing and wiring**

- The surfaces whose holes and cutouts are made by hand, and the sides from which the holes of horizontal and vertical mounting rails and cable ducts are counted (`Strategy::by_hand`, `holes_from_x`, `holes_from_y`, F26.1), left out at their defaults; 0.1.8 would make all surfaces and space the holes evenly.
- The tool of holes without one of their size with its largest difference (`Strategy::next_tool`, `next_limit`, F26.3) and the diameters a machine makes with a tool of another size (`Machine::exceptions`, F26.3).
- The program format of a machine as a template (`Dialect::Template`, `Machine::template`, F26.5); 0.1.8 cannot read it.
- The names of the programs of a machine (`Machine::program_name`, F26.2).
- The width of the holding tabs of milled cutouts and the edge lengths that get them, the second program that cuts these tabs and the end of its name (`Strategy::tab_width`, `tabs_from`, `rework`, `rework_suffix`, F26.4).
- How the NC data of the sheets is written as DXF and DWG (`Manufacturing::nc_dxf`: layers, colours, limit diameter, circles of tapped holes, file name, F26.6), left out at its default.
- A mark of the wiring assistant can say that a wire is connected at one end only or is locked (`WiringMark::step`, `WiringMark::locked`, F26.11). A wire at one end, and a locked one that is not wired, is stored as a problem, so that a build from before these fields never shows it as wired.
- The wires the wire machines got, as they were then, and the ID of the project they are the record of (`Manufacturing::wire_exports`, `wire_exports_of`, F26.8), left out while nothing is recorded.
