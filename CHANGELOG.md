# Changelog

The notable changes of each OpenECraft release. The section of a version is the text of
its GitHub release ([docs/releasing.md](docs/releasing.md)).

## [0.1.9] - unreleased

## [0.1.8] - 2026-12-27

- **File dialogs:** the dialogs that open or save a file or choose a folder belong to the window of the program and stay in front of it. Before, a click beside such a dialog could send it behind the window, and OpenECraft looked frozen (#2101).
- **Drawing on a branch no longer waits for the disk:** the steps on a branch of a project folder are written beside the
  window, and leaving the branch or closing waits until the last one is stored.
- **Accessories come with a placed device (roadmap F13.4):** placing a part as a device adds the accessories it
  requires in the same undo step and tells how many optional ones can be chosen; the part selection shows both and
  adds what is ticked. The setting that keeps required accessories from being added covers this too.
- **Shared accessory lists:** *New accessory list* in the parts management makes a named list of accessories that
  many parts refer to, so it is edited once. A list can be inserted as a whole, and a required one either brings all
  its accessories or asks for one of them. A part that is an accessory cannot be given accessories of its own.
- **Saves that outlast a crash:** a save over an existing project folder (a command of the command line, *Save as* over a folder, reorganizing) is one step now: after a crash the folder holds the project of before or the next open finishes the save. When another program keeps a file from being replaced, the message says that the save is recorded and when it is finished. The project server writes a save to the disk before it confirms it; a save that is recorded while another program holds a file counts, and is finished later. A project file (`.oec`) or an archive (`.oecz`) is replaced as a whole instead of written over wherever the system allows it, also by the project management; where it does not, a copy of the new content (`<file>.unsaved-copy-<n>`) lies beside the file until it is written, and stays if that fails.
- **Project server starts with a damaged project:** a project whose files cannot be read is skipped, its files are left as they are and the other projects are served. Administrators see the skipped projects and the reasons in the *Overview* of the web page, and the server tries them again by itself. With a damaged `folders.json` all projects are shown at the top level, and the folders cannot be changed until the file is restored or removed; access rights stay as they are.
- **Smoother dragging in large projects:** dragging symbols and wires on a page no longer reads the wires, points and cable cores of all other pages in every step, so that it stays fluent with thousands of pages.
- **Pages drawn by the graphics card:** schematic pages are drawn by the graphics card, as the 3D views were already, so that large pages move and zoom smoothly and a page shown before is back at once. Without OpenGL 3 / WebGL 2, or when the graphics card fails, the processor draws them as before. *Settings › Appearance › Graphics card* now governs both: where drawing with the graphics card was switched off for the 3D view, the pages stay with the processor too. Printing and exports do not change.
- **Every check message explained:** all built-in checks now say what their messages mean and how to fix them, in English, German, French and Spanish: in the Messages pane, in the check settings and in the answers of the tools `check` and `list_checks`.
- **Comparison schemes in the Compare window:** *Pair objects by* compares projects without a common history by a comparison scheme of the project or the shipped one; objects whose matching key is not unique are listed, and nothing can be taken over then (#1796).
- **Notes on motor circuits the check does not test:** the project check notes a motor behind a contactor
  when the project has no simulation scenario, and a motor whose phases arrive in the order of
  anticlockwise rotation without a contactor that exchanges them. New projects from the motor starter
  templates bring scenarios for start and stop, which find a missing self-holding contact and swapped
  phases (#1824).
- **Supply connections in the connection list:** a device that is alone on its potential, such as
  -Q1:3 on L2 of a motor starter, is listed with the potential as the source. These wires were only in
  the potential list before (#1825).
- **External side of a terminal strip:** a setting of the strip (strip window, `set_strip external_side=bottom`)
  makes the lower side of its terminals the external one in the terminal diagram and the terminal
  connections, for a strip drawn between the devices above and the field below (#1826).
- **Batches:** `batch` takes `add_page` and `set_project_info` as steps too, and on the command line and in the MCP server the steps from a JSON file (`script`) (#1851).
- **What joins two potentials:** the new command `find_shorts` names the wires, symbols and jumpers behind a short circuit between potentials, for scripts, the command line and AI agents (#1851).
- **Repair of a damaged project folder in the editor (roadmap 3.17b):** when a project folder does not open because
  files are damaged or half-merged, the editor lists each file and what the repair makes of it from the backup and the
  history. *Repair project folder* copies the files it changes beside the folder, repairs them and opens the project;
  *Cancel* changes nothing. A folder another program has open is not repaired until it is closed there. Of a file with
  both sides of a merge, the repaired one has only that of this folder: the editor and `repair_project` (`half_merged`)
  say so. When the folder of the last session does not open, another project no longer replaces its copy unasked.
- **A placed text follows its arrangement again:** when every arrangement takes the settings of a text changed at a symbol, that text is placed by its arrangement from then on, so later changes of the arrangement reach it. Before, the text kept its mark as changed at the symbol. Texts moved or changed otherwise at a symbol still keep their own settings.
- **PLC rack table and properties (F10.1):** the PLC pane shows the cards of a rack in its
  manual order with slot, type designation, card name and roles; a card moves up or down and the
  slots are numbered from a first slot by an increment, one undo step each. The properties of a
  PLC device have a PLC tab with its PLC box (station, rack, slot, card name), its structure data
  and its subdevices. The new report "PLC racks" lists the cards of every rack in table order,
  and `set_plc_card` takes the card name (`description`).
- **A company's own symbols in a standard:** a standard of the project can hold symbols, also in place of a shipped one: `coil` of the company's standard is then drawn on every page that places a coil, on the screen and in exports, and the wires stay connected. A symbol with other connection points than the one it replaces is refused, and the message names them. One with another function, bridges, internal points, fluid ports or directions is taken, and the answer and the check of the standards say so, since the nets can differ then. Pages copied into another project bring the symbols only a standard holds.
- **Choices without their item are reported:** when the file of a check scheme, revision style, numbering scheme or property arrangement was deleted from a standard by hand and the project still uses it, the check of the standards warns of it.
- **Merging a branch keeps standards and choices together:** when the project changed its standards while a branch chose or placed something by them, the merge moves the choice to the item of the same name that is left and places the symbols by the arrangement that applies now. Before, a check scheme could be left without its item, and the checks it switches off ran again.
- **Texts of another arrangement are reported:** the check of the standards names property arrangements whose symbols show other texts than the arrangement places. The answers of the commands that change standards name the pages, and which of them are released and keep their texts.
- **Standards in more places:** renaming a layer and converting old text heights now include the property arrangements of the standards, and renaming a layer their page templates. A loaded property library leaves out arrangements that a standard replaces. A sync that renames an arrangement works for old projects that name it by its text.
- **Sizes set in the panel stay:** a text changed or added under **Property placement** at a symbol with an arrangement is kept when the arrangement is placed again. Before, it was overwritten.
- **Simulation of large projects:** the voltages and currents of a project whose potentials run over
  thousands of pages are found in a fraction of the time and memory: the reports of the simulation took
  over a minute each on 1,000 pages and now take about a second. The values are the same, to their rounding.
- **Readability check of large projects:** the check reads the cable cores of each page without going
  through the whole project again for every page.
- **Dynamic input at the cursor (roadmap 1.17):** while a wire or a shape is drawn, its length and
  angle, its size, its radius or the angle of an arc stand beside the cursor. Type a number over the
  page and a field opens there: `50` is 50 mm towards the cursor, `50<30` at 30 degrees, `<30` at
  30 degrees as far as the cursor, `40 20` across and down (for a rectangle its width and height).
  Tab goes on to the second value, Enter places the point, Esc closes the field and keeps the shape.
  Switch it off with *Edit › Coordinates › Dynamic input*.
- **Width factor for the texts of symbols (roadmap 1.22):** a text of a symbol, form or plot frame drawing can
  have narrow or wide letters like the texts on a page (*Width factor* in the properties of the symbol editor).
  It looks the same on screen and in SVG, PDF and DXF, and the DXF and DWG import keeps the width factor of a text.
- **Lines left by a move name their connection point (roadmap 1.25):** with the setting that lists a warning per line, the
  warning says which connection point lost its line (`-K1:13`) and stays when the open end is moved elsewhere. It goes
  when the point is connected again, when the line or the symbol is deleted, or when you accept it.
- **Faster drawing of schematic pages in large projects:** a page whose potentials run over many pages is drawn faster, most noticeably while symbols and wires are dragged.
- **DXF and DWG texts on their baseline:** every text and attribute of a DXF or DWG export stands on its baseline, with its horizontal alignment kept, so that CAD programs that measure top, middle and bottom by their own fonts or ignore the vertical alignment of attributes (nanoCAD) place it where OpenECraft draws it; a connection point designation below a coil no longer runs into the coil (#1023).
- **Filled junction dots in DXF and DWG:** the dots of wire junctions (and every other filled circle) are exported as a filled donut over their circle, so CAD programs show them filled and a connected T no longer looks like a crossing; open circles such as the ring of a connection symbol stay plain circles, and the DXF import reads such a dot back as its circle (#1023).
- **Choose the view of a navigator:** *Choose view* in the pane menu (`⋯`) of the Pages, Devices, Connections, Cables, Messages, Review, PLC, Strips / plugs and Unplaced panes offers the built-in views, those of plugins and those of the project, with the groups, filter and order they define; *Copy to project* copies the one shown into the project as one undo step. The choice, also that of the tree button of the Pages pane and the type button of the Devices pane, is kept after a restart; where a view does not exist the pane shows its built-in one (#1043).
- **Foreign keys per system:** project folders and split projects keep the IDs other systems gave the objects in one file per system (`data/foreign_keys/`) instead of the project index, so an import that records the keys of one system rewrites only its file and two branches that record different keys of a system merge without a conflict. An import or an export of many objects finds each object's key through an index instead of a search through all keys of the system (a device list of 100,000 rows is part of the speed benchmark). Folders written this way need this version or a later one.
- **One project ID:** a project folder and its project have one ID, the base of the GUIDs of its objects in exchange files. *Save as…* to another file, *Copy project* and *New project ID* give the project a new ID, so that a copy no longer writes the GUIDs of its original (an export of the copy updated the original's records in the ERP); a clone, a backup or a working copy keeps them. A project folder of an older version keeps the ID of its project, so exchange files written before keep their GUIDs.
- **Shipped symbols as files:** the built-in IEC, NFPA, fluid power and P&ID symbols are now one readable JSON library file each, in the folder of their standard and in the same form a project folder writes its symbols, so a new or corrected symbol is a file that can be reviewed in git. They draw exactly as before.
- **Contribute a symbol without code:** *Export as shipped symbol…* in the symbol editor and the command `export_symbol_file` save a symbol of a project as a shipped symbol file, ready to be put into the folder of its standard in the source code; with its item number and the translations of its name it is a complete contribution of a symbol, no code change needed.
- **Other drawings of shipped symbols:** *Export as shipped symbol…* and `export_symbol_file` now save a key a shipped symbol has in other standards as its drawing in the chosen standard (also `ch`), with the key's connection points and function; a key the chosen standard draws already is still refused. The pages of the symbols on the website show the drawings of a key in the other standards, and the Structure pane no longer works out the letters of a project's standards in every frame.
- **Symbols follow the project's standards:** the list of standards of a project now decides how its symbols are drawn. With `ch` in front, every terminal is drawn square; with `nfpa`, the coils, contacts, push buttons, switches, breakers, fuses, lamps and valves take their NFPA drawings, while the placed symbols stay as they are and every wire stays connected. Symbols the first standard does not draw are named by the check *Items from standards further down the list*. GB, GOST and JIS are now letter-code schemes (GB/T 7159, GOST 2.710, JIS C 0401). The Insert center no longer offers the old national and NFPA keys; projects that place them draw as before, and the command `adopt_standard_keys` rewrites them to the IEC keys.
- **Shipped symbols only from their files:** the Rust tables the shipped symbols were generated from are gone; a shipped symbol is changed in its library file alone. The old keys of the national sets and of NFPA are listed in alias files beside the symbols and still draw as before. The names of the shipped symbols are checked against the translation catalog and the bundled fonts from the files.
- **Attached files beside the part on the parts server:** the parts folders of the parts server now hold the attached files of each part too (`files/<prefix>/<rest>/<name>`, as in every parts folder), so a catalog folder holds whole parts. The database keeps every file as well and serves it by its id. A server of the previous version writes the files beside its parts at its next start, and a file another program puts in the folder of a part is attached when its part file is read again. A new attachment gets a name a folder can hold, and replaces one of the same name in any case.
- **Catalogs as ZIP archives of their parts folder:** the parts server exports a catalog as a ZIP archive of its parts folder (`catalog.json`, a file per part, pictures, 3D models and attached files) and imports such an archive, running the quality gate over it: the parts that fail are listed and the others imported. The parts manager offers both in *Catalogs* (*Export as ZIP…*, *Import ZIP…*). Every import now runs the file checks of the gate, and an approval checks a suggested part again with the licence of its catalog and the file checks. A part file removed while the server was stopped gets a *Deleted* history entry, and a 3D model put beside an unchanged part file is counted on the dashboard.
- **Changes outside the parts server while it runs:** the parts server now notices parts another program changes, adds or removes in its parts folders (an edit, a `git pull`) without a restart, and files put beside a part or replaced there; each change gets a history entry, a replaced file stays in the history and a file removed beside its part stays attached. How often it looks is a setting (`--parts-check-interval`, every 60 seconds by default, 0 only at the start).
- **Licences only for the shared parts:** a parts server of your own no longer asks for a licence when a part is suggested or a catalog archive is imported, and `check_parts` reports a missing one only with `--shared true`. A server that holds the shared parts of OpenECraft keeps the requirement with the new setting `--shared-parts true`.
- **Parts server keeps its parts as files:** the parts and catalogs of the parts server are now parts folders, one JSON file per part as everywhere else (`--parts`, default `<data>.parts` next to the database), and the server only indexes them; the search, the lists and the dashboard answer from the index, which is rebuilt from the files when it is deleted. A part file changed outside the server is read again at the next start and gets a history entry. An existing database is copied into the folders once at startup, every part read back and compared; the database keeps its parts, and a copy that fails leaves the server on the database.
- **Series filter of the data portal:** the series is no longer guessed from Siemens order numbers alone; every type number follows the same rule (#756).
- **Components and the way back in EPLAN parts XML:** EDZ files and EPLAN parts XML now give a part its components from `<assemblyposition>` and `<moduleposition>` (with their `count`). The EPLAN parts XML export writes a part's accessory positions (required ones `necessary`), its components as assembly positions, every part (a part variant whole) as a `<part>` of its own, so that imported parts read back as they were. The EDZ import report counts the required accessories of a part too.
- **Required accessories and part variants in imports:** EDZ files and EPLAN parts XML now give a part its accessories from `<accessoryposition>`, the `necessary` ones as required accessories; an accessory list gives its parts, required when it is inserted complete (also from a list file beside a parts file of a folder). A part with several EPLAN variants no longer gives several parts of the same number: each variant stays a whole part of its own, variant 1 with the part number and each further one without a number of its own numbered `<part number>-V<variant>` (`-V2`, …); accessories that name a variant find that number. A variant with its own part number keeps it, as before. A further variant can be picked from a catalog folder by its new number. The CSV import and export have the columns `Required accessories` and `Variant of`; part numbers with a comma in the lists of accessories are separated by ` | `.
- **Variants in the part file:** all variants of a part are in the part's one file, each with its variant ID, its part number and only the fields that differ. A variant can now set a field of its base back to empty or zero. Every variant is a whole part under its own number in the tree, the search, the CSV and JSON exports and on the parts server, and follows its base where it has the same values. The parts editor shows the *Variant ID*, the CSV file has a column `Variant`. Parts folders with variants need this version or a later one; variants in files of their own are still read and move into the file of their base when they are saved.
- **Undo in shared projects:** undo and redo are also refused over a later change of another user after the project was
  synchronized with the project server or with the program that has the folder open, and the notice names the user and
  the time. *Home › Edit › Undo the rest* takes back what nobody else changed. Your steps on pages you saved and released
  can now be undone.
- **Update placed 3D macros:** saving a 3D macro again under its name, a library sync
  that changes it or the command `update_panel_macro` gives every assembly inserted
  from it the macro's new items in one undo step; each assembly keeps its place and its
  placed devices, and the enclosures are listed.
- **Bus ports on any device (roadmap 2.30):** a drive, valve terminal or converter that is no PLC station joins a bus
  system through ports of its own, with designation, kind and address. The PLC pane lists them and shows the devices in
  the topology; the commands `set_bus_port` and `remove_bus_port` edit them, and `connect_ports` takes `device:port`.
  The PLC hardware check covers these devices as it does stations.
- **PLC address areas and symbolic addresses:** a PLC card can store its address areas (inputs or outputs, start byte, size in bits) with `set_plc_card`; without them they are derived from its start bytes and description as before. The hardware check compares the areas of an address space bit by bit, and the PLC address check reports a symbolic address used by two points of one address space.
- **PLC racks (roadmap 2.30):** racks are now rows of their PLC station, with number, slot
  count and part number, and a PLC card refers to its rack by a hidden ID. The PLC pane shows
  the racks under their station and picks a card's rack from them; the commands `set_rack` and
  `remove_rack` edit them, and `set_plc_card` with `rack` makes the rack of that number when
  the station lacks it. Older projects get a rack for every number their cards use. The PLC
  hardware check reports a card on a rack that does not exist and a slot beyond the rack's
  slot count.
- **PLC stations by ID (roadmap 2.30):** PLC cards, remote I/O and bus connections now refer
  to their station by a hidden ID instead of its name. Renaming a station (PLC pane,
  `set_station` with `new_name`) changes only its name; its cards, remote I/O and
  connections stay on it. Older projects are converted when opened; a name no station has
  stays and is still reported by the PLC hardware check. `set_station` now refuses a
  controller that does not exist. Projects with PLC stations are saved in file format
  2026.12.27, which 0.1.7 does not open.
- **Faster saving of property values:** property rows are now written straight to the file when a project is saved, which saves time in projects with many property values. Project files stay byte for byte the same.
- **Property IDs as client.counter:** the IDs of properties are now written as `"client.counter"` like the IDs of all other objects (`"0.65536"`), so a computer can define any number of properties of its own. A project with property values or properties of its own is saved in file format 2026.12.27, which OpenECraft 0.1.7 cannot open; older files are converted when they are opened, and the original is kept before the first save. `list_property_definitions` also answers the ID in this form (`id_text`), and `rename_property` takes it.
- **Property values beside their objects:** project folders and split projects keep the property values of each object together, as one entry per object in small files grouped by object (`data/property_rows/`), instead of all values in the project index. Saving after a change of a value writes only the file of that object, and two branches that change values of different objects merge without a conflict. Folders written this way need this version or a later one.
- **Tags in the structure notation of the project:** pages, the tag fields of symbols, cross references, cable labels, installation plans, panel layouts and their PDF, SVG and DXF exports, the device navigator and the tags in the properties write tags with the prefixes and level separators set by `set_structure_notation`, and the device field reads a tag typed in them. Tags stay stored in the default notation, so a new prefix changes every page at once and no page file. The characters of the notation can no longer be typed into an identifier or a tag, and the check `structure` lists stored ones that hold them.
- **Structure notation as a project setting:** the commands `structure_notation` and `set_structure_notation` read and set the prefix and the level separator of every aspect, for example `=` between the levels of a function as IEC 81346 writes them (`=A1=B2`). A notation under which a tag would read two ways is refused with the conflict and an example. The editor does not write tags in it yet.
- **Prevent errors by check scheme:** a check scheme sets per kind of message or check when it is looked for (`set_message_type`: `offline`, `online`, `module`, `none` or `prevent`). An edit that makes a new message of a kind set to `prevent` is refused in the editor, on the command line and over MCP, naming the page, device and position (error code `conflict`, exit status 17); messages already there block no other edit, and undo is unchanged.
- **Trade filter of check schemes:** every check names its trade (`electrical`, `fluid`, `process`, `installation`, `mechanical`, or none for checks of the whole project), also checks of external plugins (`"trade"` in `describe`). A check scheme keeps the checks of some trades only (`set_check_scheme_trades`); the checks of other trades do not run under it. `list_checks` shows the trade of each check.
- **Dry run of a batch:** `batch` with `dry_run` runs its commands on a copy and answers with the changes they would make to each object (added, removed, changed with the old and new value); the project, its undo history and its files stay as they were. The AI assistant in the editor runs such a preview without asking for approval, and `run_script --dry_run` lists the changes for each project.
- **Page name errors:** a page name that cannot be used is refused with the reason and an error kind for scripts and agents: a name several pages have names those pages by their full names, a taken name names the page that has it (`name_conflict`), and a subpage without its page number (`.a`), an empty subpage (`3.`) or a name with `/`, a comma, a semicolon or a structure sign at its start is refused too (`out_of_range`). Names already in a project stay as they are.
- **Explained check messages:** a check can explain what its messages mean and how to fix them; the Messages pane shows the explanation with each message and in the check settings, the tools `check` and `list_checks` return it, and plugins can give one for their checks. Seven built-in checks are explained so far.
- **Programs for AI agents:** the new tool `run_code` runs a short JavaScript program that calls the commands of the project (`oec.<command>(args)`), for loops and decisions over many objects without a tool call for each: all its changes are one undo step, and when a command fails or is refused the whole program is taken back. The program cannot reach files, the network or the clock, every call is checked like a call of its own, `dry_run` answers with the changes and takes them back, and in the editor every program waits for approval once, then its commands run without further questions. In the desktop editor it runs beside the window: the status bar shows it with *Pause program* and *Stop program*, and *Undo* takes back all it changed; you can go on working meanwhile, your edits and its changes are merged. `describe_tool` shows the TypeScript signature of each command.
- **Part variants everywhere (roadmap 2.22):** a variant that inherits its function
  templates from its base part now fills the functions of its device; PV modules and
  inverters, PLC cards, the auxiliary contacts of a device definition, electrical
  sizing, terminal strips, plugs, busbar systems, earth electrodes, grid panels, part
  properties, reports, checks and the KBL, KiCad and integration exports read variants
  with the fields of their base. Taking a variant from a bundled catalog (installation
  plans, light distributions) copies it as it is stored together with its base parts
  instead of a merged copy.
- **Part variants keep their bases when copied (roadmap 2.22):** copying pages or objects
  into another project, copy and paste, window or page macros and subprojects bring the
  base parts of a variant along, so the copy keeps what it takes from them; purging unused
  parts no longer removes the base of a variant in use. The terminal points of the panel
  layout, the drilling patterns and 3D models of panel devices, the assembly check, the
  type designation of a device, accessories placed in the panel layout and the choice
  lists of installation plans and light planning read variants with the fields of their base.
- **Block properties kept in the properties and tables panes:** the property grids of the properties pane (device, function and the Values tab of the property definitions) and the property columns of the tables pane read block properties through the session's kept values (`Session::values`), so a value is computed again only when something its format read changed instead of on every frame; changing the language computes them again. The shown values are unchanged. The speed benchmark measures the devices table with a block property column drawn again, as before and through the session, and after an edit of one device.
- **Block properties kept between edits (engine):** a new cache of the values of block properties (`BlockValues`, `Session::block_value`) computes a value again only when something its format read changed: a property, an own value that wins over the format, a property of a connection point, where a relation leads or the name a set shows; a change of the definitions, the replacement tables or the language computes them all. The editor does not use it yet. The speed benchmark measures 10,000 block properties computed, brought up to date after an edit of one of their reads and after an edit that all of them read.
- **Printing through the print dialog of the system:** *File › Print* on the desktop opens the print dialog of Windows, of the Linux desktop (print portal) or of macOS with the pages, and prints the pages chosen there, each fitted to the paper. The browser keeps its own print dialog; a Linux desktop without the print portal uses the browser as before.
- **White sheets in the dark theme:** the pages, forms and the panel layout stay white paper with black lines when the editor uses the dark theme, as in other CAE programs; *File › Settings › Appearance* switches back to dark sheets (#1350).
- **Text fields fit their text:** the single-line fields of the dialogs (among them the new project dialog) grow with the text they hold up to a limit, so long names, paths and descriptions are no longer cut off (#1356).
- **Folders on the project server:** projects are sorted in folders and subfolders shared by all users; folders are made, renamed, moved and deleted in the *Project server* pane, projects are moved by dragging them onto a folder or with *Move to*, the search looks in all folders, and the welcome page and the server's web page show the folders too (#1357).
- **US conventions:** a new project stays metric, and *US: inches, NFPA symbols and ladder rungs* in the new project dialog (command `adopt_us_conventions`) switches it to lengths and dimensions in inches, the NFPA symbols and the 11 x 17 in ladder frame whose rungs are numbered after the page (page 20: 2001 to 2030 on the left, 2031 to 2060 on the right), which cross references and device numbers name; any plot frame can number its rows as rungs (#1362).
- **Editable cover sheets:** *Edit cover sheet layout* (tab *Page templates* of *Forms and frames*, command `edit_cover_layout`) puts the title, the description and the box of a cover sheet on the page as texts and a rectangle to move, change or delete, whose values still follow the project; any page template, the built-in ones too, is copied into the project to be changed (command `copy_page_template`), a copy of the cover sheet with the same items (#1362).
- **Revision markers and revisions:** the *Revisions* pane hides, recolours and resizes the revision triangles (`set_revision_marking` with `marker`, `marker_color`, `marker_size`), and every revision, a released one too, has buttons to correct its date, author and description and to delete it (commands `edit_revision`, `delete_revision`) (#1362).
- **More NFPA symbols:** contacts with timed opening and timed closing, foot, flow, float, pressure, temperature and proximity switches as NC, and the resistor and capacitor in their NFPA drawings, so the NFPA set has 40 symbols (#1362).
- **GUIDs in the files of the enterprise connectors:** the ECAD, MCAD, PDM and PLM exports and the neutral exchange file write the GUID of each device, panel layout place and page, so an import finds a device or page that was renamed since the export.
- **Wire machine exports with profiles and stable wire IDs:** the Komax, Schleuniger and Rittal Wire Terminal lists run from an export profile: they declare the characters their machine takes, write wire names and markings in the characters of the profile and list what they changed. Every row carries a stable wire ID (`WireId`) that renumbering the wire keeps.
- **Import preview from File › Open and drag and drop:** a file of another system that is imported into the open project (a device list `.csv`, AutomationML) opens the import preview when it is dropped on the editor or chosen in File › Open, instead of an error; without an open project the editor says that one is needed. When more than one import reads the file, the preview lets you choose the one to read it with.
- **ERP, PDM, PLM, ECAD and MCAD files through the import into the open project:** the connectors of the enterprise integration (also procurement, wiring machine, KiCad and FreeCAD) are imports like the device list: *File › Import › Import into open project* offers them for a file and `import_into` takes them as `merger` (e.g. `plm`, with `profile` and `date` as options). What the file changes is listed first and applied as one undo step; values changed on both sides since the last export stay, unless `import_into` gets `overwrite` (#1378).
- **Records of a plugin that are no devices:** a part or a document sent by the import of an external plugin is listed as ambiguous; it no longer becomes a device named like it (#1378).
- **Preview of DXF / DWG drawings with device tags:** a drawing whose blocks carry device tags opens in the import preview, which lists the page, the symbols and the devices it would add and the devices the project has already; *Import all* imports it as one undo step with the blocks as symbols. A mapping says which attribute is the tag, the part or a property. Other drawings are imported at once as before. On the command line and for AI agents (MCP), `import_dxf` and `import_dwg` take `dry_run`, which answers with the same list and changes nothing.
- **Text mode:** *Edit › Text mode* (Shift + T) switches text mode on and off; it frames every text of the selected symbol or wire, then of the one clicked, empty ones with their name: a click gives a text a handle to drag it with its baseline on the grid of the page (turned with a text at an angle, so that texts at the same angle line up), turn it, make its box narrower or wider (the text wraps) and format it in the bar below it, turning in steps of 15° (1° with Alt) like the turning handle of a symbol; every frame encloses its text as the exports draw it; Ctrl + click or a frame moves several texts together, Ctrl + click on another symbol or wire shows its texts too, the arrow keys move texts so that their first baseline lands on the grid (Alt + arrow by 0.1 mm), Tab steps through them, a click into an empty text types its value, *Reset* takes a text back to its automatic place; a click beside every object shows no texts, and the mode stays on until Esc or the command ends it.
- **Placed wire labels:** number, colour and cross-section labels of a wire are dragged on their own like the cable core texts; dropped beside another wire of the same connection they move over to it. They can have a box width at which they wrap, bold or italic letters and a layer.
- **Text mode on several texts:** with several texts given a handle, dragging any of them, the arrow keys, the turning handle (as a group, about the middle of the frame around them; the angle in the bar turns each about its own place), the side grips and the format bar act on all of them as one step; a click on one of them keeps the others. The format bar no longer covers texts next to the selected one.
- **Tag block format:** the tag block of a symbol can have its own text height, bold and italic letters, an alignment, an angle and a box width at which it wraps; set in text mode, drawn by every export, cleared by *Reset*.
- **Discard in text mode:** *Discard* takes the selected texts back to how they were when text mode began (or when their object joined it); *Reset* still takes them to their automatic place.
- **Text mode in the panel layout:** in the front view the labels of the selected items (device tags, cross-section and cut length of rails, ducts and busbars, part numbers of accessories) are moved, turned, sized, wrapped and formatted like the texts of the schematic; the pages of the layout draw them so.
- **Text mode in the symbol editor, the title block editor and the plant layout:** a *Text mode* button (or Shift + T over the drawing) frames the texts, fields and attribute blocks of a symbol, the texts of a title block and the names of the outlines, segments and places of the field wiring plant layout, to move, turn and format them like the texts of the schematic; *Discard* takes them back to how they were. The rows of an attribute block turned in text mode keep following each other across its text. The plant layout keeps the place, angle, height (in metres of the plant), bold and italic of each name; the SVG export draws them so.
- **Text mode in the floor plan of a room:** *Edit › Text mode* (Shift + T) frames the numbers and lengths of the walls and inner walls, the names of the cabinets and the tags of the parts on the floor to move, turn and format them; a text given a height keeps it in mm of the room.
- **Texts on the screen stand where they are printed:** the canvas draws every text on the baseline of the exports; it stood about 0.3 mm too low at a text height of 2.5 mm.
- **Pages as pictures:** *File › Export* and the command line write a page as a PNG file (`png`) or the chosen pages as a ZIP archive with a file per page named after it (`png_zip`), 100 to 10000 pixels wide, in colour, grey or black and white.
- **Pages as JPG, BMP, GIF and TIFF:** a page is also exported as a JPG, BMP, GIF or TIFF file (`jpg`, `bmp`, `gif`, `tiff`), and the ZIP archive of the pages (`png_zip`) takes the file type (`type`); the colour depth is 24 bit, 8 bit grey or 1 bit black and white (`depth`), a JPG has a quality (`quality`).
- **A DXF or DWG file per page:** *File › Export* and the command line write the chosen pages as a ZIP archive with a DXF or DWG file per page named after it (`dxf_zip`, `dwg_zip`), on request in a folder per structure identifier of the page tree (`folders`).
- **DWG files open in nanoCAD without repair:** the copy of the file header at the end of an exported DWG drawing now follows the empty page header that ODA-based programs such as nanoCAD expect, so they no longer report the drawing as needing recovery (#1421).
- **PDF on another paper:** the PDF export scales every page to a paper format with a margin (options `paper` and `margin`, e.g. an A3 project on A4), turned as the page is and in the middle; links follow, and comments made on such a PDF are imported at their place in the drawing.
- **Damaged numbers:** a comment of a PDF at a position too large for a number is skipped (the project could not be opened again after its import), and `nan` or `inf` typed for a number parameter is refused instead of taken as left out.
- **Excel tables on the command line and for AI agents:** `table_get` writes a table (devices, connections, terminals, …) as an Excel workbook when the path ends in `.xlsx`, and `table_import` applies the changed workbook as it applies a CSV, wherever the sheet stands in it. In the editor and on the command line, a workbook saved again without a change now changes nothing: `1.50` stays `1.50`, a date typed in a spreadsheet arrives as a date and a percentage as a percentage, a cell emptied at the end of a row is cleared, and a formula without a value is reported instead of emptying the cell.
- **Placeholders in the translation dictionary:** one entry translates all texts that differ
  only in their numbers. `Motor %0` covers "Motor 1" to "Motor 40", and `%0.%1kw` with the
  German `%0,%1 kW` turns "1.3kw" into "1,3 kW". This holds for the project's and the system
  dictionary, the missing words, the check and every export in another language. A translation
  that names a placeholder its text does not have is refused. A project with such
  an entry is saved in the newest file format, which older versions refuse to open: they would
  leave the texts untranslated.
- **Numbered texts are translated once:** texts of the project that differ only in their
  numbers are one line to translate. "Motor 1" to "Motor 40" are `Motor %0` in *Project
  languages…* after *Collect texts from the project*, in `missing_words` with the places of all
  of them, in the CSV for translators and for a machine translation, and count as one open
  text. A text that stands alone, such as "24 V DC", stays as it is.
- **Texts that are not translated:** product names, type numbers and the like can be put on a
  list of the project, in *Project data › Project languages…* or with the commands
  `add_do_not_translate`, `remove_do_not_translate` and `list_do_not_translate`. A listed text
  stays as it is in every language, even if the dictionary has a translation, is no missing
  word and is not sent to a machine translation; `OEC-%0` lists every number of a series.
- **IFC export with lasting IDs:** a BIM program recognises an enclosure and its devices when the panel layout is exported again, also after devices were added, moved or renamed. Projects of old files without a project ID keep the IDs they had.
- **Part data in the IFC export:** who opens the panel layout in a BIM program sees the device tag, part number, manufacturer, type number, description and weight of each device, rail, duct and enclosure.
- **One socket outlet for all combinations:** the installation symbol *Socket outlet, 1 to 4 outlets* draws single to quadruple, with and without USB and IP44. Place it once and change the number of outlets, USB and IP44 later in its properties: tag and cable stay. The socket outlet symbols there were stay as they are.
- **Values of symbol inputs:** `set_symbol_inputs` changes the values of a placed symbol, for example a single socket outlet to a triple one with USB: its tag, its designations and its wires stay, and connection points appear and disappear with their values. One with a wire does not disappear: the change is refused and names the wire. `define_symbol_inputs` gives a symbol of the symbol library its inputs and conditions, and the check *Inputs of symbols* reports missing and wrong values.
- **Inputs in the symbol editor:** the symbol editor lists the inputs of a symbol, takes a condition for the selected elements and shows the symbol with any combination of values; what is not there is faint and can still be selected. In the properties of a placed symbol its inputs are fields: a tick for USB or a choice of the number of outlets changes the drawing at once and keeps tag and wires.
- **Symbols with inputs:** a symbol of the symbol library can declare inputs (yes/no, a number, a text) and give connection points and graphics a condition over them, such as `usb` or `outlets >= 2`. A placed symbol keeps the values, so that one symbol draws every combination, for example a socket outlet from single to quadruple with and without USB. Copying, scaling and exchanging a symbol keep its values. Projects without such symbols are saved as before; those with them need this version or a later one.
- **Options switch structure boxes, macro boxes and reference drawings too:** a structure box or reference drawing of an inactive model option goes with it, where it used to stay on the page, and the box of a placed macro goes when nothing the macro placed is left in effect. An area selected with all it holds is gone after switching, except for its regions. Devices that stay lose the structure identifiers of a box that goes and get them back with it (#1443).
- **Switched-off options are found, copied and split off:** `find` with `switched_off` also searches what inactive model options switch off and names the option of each hit; `list_model_options` lists the pages and objects of every option with their kind and page. `restore_lost_content` puts option content that is kept without a page on a page. Copied and transferred pages and subprojects take their switched-off content along instead of being refused (#1443).
- **Switched-off options keep their content on the page:** the pages and page items of an inactive model option stay with their page in the project file instead of being set aside in the option, so they move and are deleted with the page and come back with it on undo. Netlist, checks, reports and exports leave them out as before. Projects of older versions are converted when they are opened; content whose page was deleted meanwhile, which used to vanish when the option was switched on, is kept and named by `verify`. Renames (layers, connection classes, user properties, arrangements, page codes, sections) reach switched-off content too, and Compress keeps what only that content uses. A project with switched-off content needs this version or a newer one (#1443).
- **Switched-off options stay in sight:** what an inactive model option keeps on a page is drawn faint in the editor, below what is in effect, and the page list shows the pages of the option faint at their place. View › Switched-off options hides both. A click on a faint object names its option and offers to switch it on; a click on a faint page opens it read-only in a window. Prints and exports never hold them (#1443).
- **Switching an option is one operation:** switching a model option on or off is stored in the undo history and in the journal of a project folder as the name of the option and its state, no longer as a copy of every page it touches. An option with objects on 500 pages takes less than 1 kB instead of all 500 pages. Journals of older versions are still replayed (#1443).
- **Self-signed server certificates trusted on first use:** at the first connection to a
  project or parts server with a self-signed certificate, or one of a company's own
  authority, the editor and the parts manager show its code (`AB12-CD34-EF56-7890-1122-3344`) to
  compare with the one the server logged; *Trust* pins the certificate for that address.
  The command line refuses with the code and takes `--trust <code>` or
  `OPENECRAFT_TRUST`. A changed certificate is refused with the old and the new code; pins
  are listed and removed under *Settings › Servers › Advanced › Trusted certificates*.
  Only servers the user enters ask; the updates and the public services built into the
  programs always need a certificate of a public authority. `--trust` counts for the
  servers named beside it, and the programs of a user share the pins.
- **Built-in HTTPS for the servers:** the project server and the parts server serve
  HTTPS themselves with `--tls-cert` / `--tls-key` (or `tls_cert` / `tls_key` in their
  configuration files), or with a self-signed certificate they make once and keep
  (`--tls-self-signed`), whose fingerprint they log at every start. Plain HTTP behind a
  reverse proxy stays as before.
- **Require encryption:** the editor, the parts manager and the command line send plain
  `http://` only to this computer and refuse it to other servers with a message; it is
  on by default and switched off in *Settings › Servers › Advanced* (parts manager:
  *Advanced*; command line: `OPENECRAFT_REQUIRE_ENCRYPTION=false`).
- **Symbols through DXF:** the symbol editor exports the selected symbol as a DXF drawing (Export…) and imports it again (Import…) whole: graphics with their fills, colours and conditions, connection points with their fields, bridges, texts and dynamic texts, attribute blocks, images and part pictures, the inputs and settings, default properties, automatic numbering, PLC data and the origin of the symbol. The DXF drawing of any other program becomes the graphics of a new symbol; a drawing can also be appended to the open symbol. An import with more than one symbol definition, an undefined block reference, or more than 5 MB or 50,000 objects is refused with a message; unsupported objects are skipped and their total is reported (#1471).
- **DXF import:** a turned text of a block no longer turns the other way when the block becomes a symbol.
- **Automatic tags:** pasted devices and cables, devices pasted into a structure box, devices and cables of duplicated or copied pages, tags that clash when the letter codes are converted and new harnesses now count as numbered automatically, like newly placed devices. With *reuse* off, a number given this way is not given again after its device is deleted (#1476).
- **Power loss of terminal strips:** every terminal of a strip now counts once in the climate calculation, the heat map and the temperature-rise verification, whether the strip is placed as a whole, terminals are placed separately, or both; before, a strip counted as one terminal (#1477).
- **Command line and MCP:** `place_panel_device` refuses a device or terminal that is already placed in the panel layout (#1477).
- **Merge two devices in the editor:** a tag another device already has can be typed in the Rename device dialog and in Properties; the dialog says what happens to both devices before it merges them (#1481).
- **Merge two devices:** the command `rename_device` with `merge` joins a device with the one that has the new tag, in one undo step: functions, parts, panel items and references go to it, and its own description and values stay. Without `merge` a rename onto a tag that exists is refused as before (#1481).
- **Text style of layers:** placed property texts of symbols, wire labels, connection point designations and contact images on a layer are drawn with its text height, bold, italic and transparency, as free texts are (#1485). Drawings with such texts on a layer that has these settings look different.
- **Layer of the device tag:** the tag block of a symbol can be put on a layer in the text mode and is drawn with its colour, text style, transparency and visibility (#1485). Texts of symbols on a hidden or locked layer are no longer picked in the drawing; the text mode still reaches them.
- **Renaming and removing layers** now also reaches the texts of symbols and wires on the layer and the property arrangements; before, they kept the old name and lost the look of the layer. Pages copied to another project bring the layers of all these texts (#1485).
- **EPLAN part variants:** the import of EDZ archives and EPLAN parts XML groups the variants of a part under it instead of making unrelated parts of them, and the EPLAN export writes them as the variants of one part again. The part numbers stay as they were (#1489).
- **Sharp prints on Windows:** *File › Print* sends lines, fills and texts to the printer as vectors instead of a picture of the page, so they are as sharp as the printer allows. Pictures on a page stay pictures.
- **Servers stop cleanly in containers:** the parts server and the project server now
  finish their running requests and exit on SIGTERM as on Ctrl+C, so `docker stop`,
  `podman stop` and systemd no longer wait 10 seconds and then kill them.
- **Connection point designations moved for the whole project:** *File › Settings › Further project settings › Connection point designations* puts the automatically placed designations to the left or right of the leads and shifts them in X and Y; a page can have values of its own among its properties, and designations placed by hand or shifted at their symbol stay (settings `project.pin_label_side`, `project.pin_label_offset_x`, `project.pin_label_offset_y`) (#1544).
- **White sheets in the dark theme:** the symbol previews of the Insert center and the other lists of symbols are drawn light on the dark panes again, and so are the timing diagram of the simulation, the site plan, the lighting in 3D and the notes at the edge of a view; the panel layout, the floor plan and the lighting plan lie on a white sheet, so that nothing of them is black on the dark canvas (#1536, #1539).
- **Panes on a second monitor:** a pane's tab dragged out of the window, *View › Pane in new window* and a button in the *Properties* window of a double click put it into a window of its own; a double click then uses the *Properties* there instead of opening them over the page (#1525).
- **Macros with parameters:** a macro can have parameters that are chosen when it is inserted, the combinations of their values that exist, each with its part, and bindings that write properties of its symbols and texts: one socket outlet macro inserts as a single one or as a triple one with USB, and a combination that does not exist is refused. The fields of the macros pane, the configurator and `insert_macro` (`values`, `preset`) take them; the command `define_macro` gives them to a macro. OpenECraft 0.1.7 drops them when it saves such a macro library (#1556).
- **Saving a macro box keeps the variants:** saving a macro box of the first variant back to the library no longer removes the other variants of the macro (#1556).
- **Model view pages without spikes:** faces of a 3D model seen edge-on no longer shoot lines across the page on screen; the same holds for every other filled area with a very sharp corner (#1566).
- **AI agents reach the open project again:** `openecraft-cli mcp --attach` sent two headers twice, so
  the editor of 0.1.7 refused every message with "duplicate header" and the agent got no tools (#1580).
- Plugins can check a deletion before it is made and refuse it with a message (`before_removal`), in the editor, on the
  command line and for AI agents. A check that fails or takes longer than 2 seconds refuses nothing and is named.
- Plugins can declare kinds of operations (`operations`, answered by `apply`): commands whose steps name the kind and its
  parameters in the history, the journal and the events, and which can change only what they declare.
- Plugins can keep records in the project: data of a kind the plugin declares (`record_kinds`), written with `set_record`
  and `delete_record`, stored in files of its own, undone field by field, compared, and merged by the rule the kind names
  for each field. Without the plugin the records stay and are merged all the same; only editing them needs it.
- The pane Plugin panes shows the records of plugins as tables, one per kind, to add, edit and delete them. The example
  plugin `examples/plugins/measuring_points` keeps records, adds an operation and refuses to delete pages in use.
- **Symbols through DXF:** a symbol is exported as a DXF drawing of AutoCAD 2004, as pages are; colours, line widths and fills of a symbol are plain DXF objects other CAD programs show: a filled circle or polygon is a hatch, a filled triangle or rectangle a solid. Dynamic texts and the rows of attribute blocks are texts such as `<LABEL>`; an attribute block comes back as one graphic per row. The colours, line widths and hatches of a drawing from another program come into the symbol; an outline with a hatch drawn over it is one filled graphic in the colour of the hatch. An object without a colour or line width of its own takes those of its layer. The settings of the symbol are hidden fields without a visible marker (#1594).
- **Pictures of symbols in DXF:** PNG and JPEG pictures, also those of part pictures, are standard image objects that CAD programs show and can move. A dialog asks whether their files are written beside the drawing (`symbol_1.png`) or the drawing is one file with placeholders, and remembers the choice. The drawing alone gives the whole symbol back. A picture placed or replaced in the CAD program is read from its file in the folder of the drawing (#1594).
- **DXF import of pages:** shapes and texts keep their own colour, shapes their line width, and solid hatches come in as filled shapes, also with round corners; a hatch with a pattern or with holes comes in as its boundaries. A closed polyline with arcs is one polygon instead of single lines and arcs (#1594).
- **Texts in DXF:** characters beyond the 16 bit range, such as emoji, are kept instead of written as `?`, and so are the blanks at the ends of a text (#1594).
- **Hatches in DXF:** a boundary with arcs drawn clockwise is read in the right direction (#1594).
- **Page tabs dragged to another monitor:** a page tab dragged out of its window, or with `Ctrl` held, opens its page in a window of its own where it is let go; let go over another window of the project, the page opens beside the page shown there. The tab stays where it was (#1609).
- **Contactor main contacts as in IEC 60617 (#1617):** the half circle of the contactor function stands on the left of the fixed contact in the 1-, 3- and 4-pole main contacts, their NC, tripping and semiconductor variants and the single-line contactor.
- **Polylines, arcs and semicircles in the symbol editor (#1618):** three new tools; an arc is changed at its ends and its middle.
- **DXF, DWG and SVG drawings into the symbol editor at any size (#1619):** *From drawing or image…* reads DXF, DWG and SVG drawings and pictures, asks for the scale, width or height, and makes a new symbol or appends to the open one.
- **Checklist follows the selection:** a wire clicked in the 2D or 3D view of the panel layout is scrolled into view in the wiring checklist, and a component in the mounting checklist. Settings › Appearance › *Scroll to the selected wire or component* turns this off.
- **MCP: texts called like files arrive as sent:** the MCP server no longer turns `target` of the property commands, `base` of the lightning protection, page type and property placement commands, `path` of `query_property`, `folder` of `plugin_install` and the names of page, segment and structure templates into paths. Files stay inside `OPENECRAFT_MCP_ROOT` as before, and an external plugin can declare with `file` whether a parameter names one.
- **MCP: the system dictionary and linked drawings stay in the folder of the server:** `file` of `system_dictionary`, `import_system_dictionary`, `insert_reference_drawing` and `update_reference_drawing` was not held to `OPENECRAFT_MCP_ROOT`, so an agent could read or write a dictionary file elsewhere; it is refused now.
- **Automatic tags:** devices and cables of installation circuits, devices added in the pre-planning and fluid device groups added in the process engineering pane now count as numbered automatically, like placed devices; tags typed by hand do not. Installation circuits and fluid groups follow the project's settings for new tags (start, step, reuse), so with *reuse* off a number is not given again after its device is deleted. A device added in the pre-planning gets the first tag that nothing in the project has, not only nothing in its segment, and the command `plan_device` does the same when no tag is given (#1676).
- **Reorganise in the editor:** Project maintenance has a new button *Reorganise project folder*. It keeps a copy of the folder beside it, writes every file again in the current layout, removes files the project no longer needs and checks the data, while you go on working. It tells how many files changed and where the copy is; the undo steps stay (#1677).
- **Wires with a rule and control points:** a wire that its own routing rule leads is no longer said to run to the
  door because it has control points too; the check of the rules says that the points are not used.
- **Copper bar cutting list:** the bars of busbar systems are listed, and written to the program of the busbar machine, with the profile of their part. Sizes written with spaces (`Cu 20 x 5 mm`) were not read and every such bar was listed as 12 x 5 mm. Several bars per pole (`2 x 12 x 5 mm`) are all cut, and a part without a readable size is shown as unknown with a warning in the checks.
- **The MCP server keeps the paths of a project in its folder:** with `OPENECRAFT_MCP_ROOT`, `reload_reference_drawings` no longer reads a linked file outside the folder: that drawing gets an error with the `code` `refused`, the same whether the file exists or not, and the others are reloaded. The master library of a project outside the folder is refused the same way in `sync_library`, `import_into` and `export`, and so is a library folder with a link that leads outside. A link to a missing folder, `..` after a link and network shares other than that of the folder no longer pass as being inside it. The command line reads them as before (#1685).
- **Links in a project folder:** archives and copies of a project folder no longer take along what a symbolic link or a
  junction in `models/`, `library/` or `history/` brings from outside the project folder: a folder from somebody else
  could put a private file of yours into an archive you pass on that way. An embedded document that is a link is read
  only when it holds the content its name stands for; otherwise the project does not open and the message names the
  file. The editor's message and the answers of
  `archive_project`, `copy_project` and `convert_project` (`left_out`) name the links left out. A link to a file the
  archive holds anyway is still taken. The daily backup and the snapshots of revisions leave such links out too; the
  comment of the backup names them.
- **Links to project files:** a project folder or split project is no longer opened or saved when one of the files it is
  read from, or `pages`, `data` or `library` itself, is a symbolic link or a junction that leads out of the folder. A
  project from somebody else could bring a private file of yours into the archives, copies and exports you pass on that
  way. The message names the link and says what to do: put the file or folder itself in its place, or, to keep the project
  on another drive, move the whole project folder there and link that. Links to files in the folder still work.
- **Outline and fill of symbol graphics:** in the symbol editor a rectangle, polyline or circle has an outline (on or off, colour, line width, dashed) and a fill with a colour of its own; a line has a colour and a line width too. They are also set for what a drawing tool draws next, and a selection of several elements shows every property that all of them have, such as the size and colour of texts. DXF files of symbols keep both colours (#1741).
- **Polygon tool:** the symbol editor draws polygons: click the corners, and a double click, Enter or a right click closes the shape (#1741).
- **Centring in the symbol editor:** the commands are named after the axis the centres come to lie on, "Centre on vertical axis" and "Centre on horizontal axis" (#1741).
- **PLC points and drives (F10.1):** a PLC point belongs to a function definition group (I/O,
  power supply, card supply or variable) and may name the subdevice of its card
  (`set_plc_point`). Card and power supply points get no address and are listed apart (`CS`,
  `PS`) in the PLC overview and the assignment list; several may share one description. The
  points of a subdevice are addressed from its start bytes. A function joins up to 64 drives by
  name with a device type, which a function without one takes from its part (`set_drive`,
  `get_drives`); the PLC pane lists the functions by drive. The PLC hardware check reports a
  point that names a subdevice its card lacks.
- **PLC structure (F10.1):** configuration projects group PLC stations for an exchange
  (`set_configuration_project`, `set_station configuration`). A PLC card carries its structure
  data: CPU with its CPU name, bus coupler, power supply, bus distribution device and placed on
  the head station of its rack (`set_plc_card`), and up to 12 subdevices with name, position,
  start bytes, data lengths, safety addresses and their identification (`set_plc_subdevice`).
  The cards of a rack keep a manual order (`move_plc_card`) in which `number_rack` numbers their
  slots. `set_plc_card` refuses a device that is no PLC device. The PLC hardware check reports a
  configuration project without a CPU on a main rack, CPU names missing or used twice, a card on
  a head station its rack lacks and incomplete or clashing subdevices.
- **Toolbar of the symbol editor:** the tools are icon buttons in groups; name and hint show on hover (#1748).
- **Colour field:** the colour of texts, shapes, structure boxes and symbol graphics is one button: its menu has "Default" with the colour that is drawn, a small palette and the colour picker. For the outline and the fill of a symbol graphic it also has "None" (#1748).
- **Line width field:** the line width of shapes and symbol graphics is one button too: its menu has "Default", the usual widths of ISO 128 and a field for any other (#1748).
- **Right-click menu of the symbol editor:** the drawing order of graphics can be changed (to the front, forward, backward, to the back), Align and Distribute are submenus, and Distribute also gives the centres equal distances (#1748).
- **Property panel of the symbol editor:** it shows the selected elements in cards (geometry, text, fill and stroke, connection point) like the Properties pane, and the symbol itself while nothing is selected (#1748).
- **Selection in the symbol editor:** a selected graphic has a frame and keeps its colour and its place in the drawing order; it was drawn over the others in the colour of the selection (#1748).
- **Title blocks as DXF and DWG:** Forms and frames exports the title block shown as a DXF or DWG drawing and imports such a drawing after it was changed in a CAD program, also with a title block of your own placed in it. Placeholders are shown as `<page.description>`; what a drawing cannot hold is kept in the file, so that an unchanged title block comes back as it was. PNG and JPEG pictures placed in the CAD program are read from the files beside the drawing. The export adds references of the open page when they are ticked: the sheet, its frame with the columns and rows, the title block area and a list of the placeholders on the layer `OEC_HELP`, the grid as points on `OEC_GRID`. Both layers are locked, not plotted and not read back. The DXF drawing of a symbol can have the grid too, to align its connection points. A QR code is a square with the text `QR: <page.document>` in it, also a new one. The export asks for the pictures as the one of symbols does: as files beside the drawing, or in one file with a box and `IMAGE: logo.png` in place of each. Solid hatches become filled areas, a new kind of element with an outline, holes and a colour; versions before this one cannot read a title block that has one. The import replaces the title block shown or adds a new one. On the command line, `title_block_to_file` writes a title block as such a drawing and `title_block_from_file` reads it (#1754).
- **Automatic page numbers:** the history now marks the page numbers the program gives, as it does device tags: those of new, copied and generated pages, of a renumbering and of a page whose number is taken where it moves. A name typed for a page is not marked, and typing over a given number ends the mark. Renumbering, undo and the project files work as before (#1781).
- **PLC channels (F10.2):** a PLC point has a channel designation, a signal type, a signal
  range and a data type (`set_plc_point`); a point without its own values shows those of the
  function template of its card's part, whose templates now carry them. A point of two
  functions (signal type `DI/DO`) is listed with both. A card keeps points without a placed
  symbol (`set_plc_card_point`): they are listed in `get_plc_points`, in the unplaced functions
  of the navigator and in a tab of the PLC pane until a point with their designation is placed.
  The open PLC functions of a card's part are offered there with their channel and signal range.
  The PLC tag exports write the data type chosen for an analog point.
- **Comparison schemes of the project:** `set_comparison_scheme` defines how the objects of two projects without a common history pair and which properties are compared, `list_comparison_schemes` lists the schemes. They are library items: files of the project folder, also held by a standard. Projects saved with this version need this version or a newer one (folder layout 30) (#1796).
- **Comparing projects without a common history:** `compare_projects` and `verify_incoming` take a comparison `scheme`. With `standard`, pages, devices, symbols, cables and parts pair by name, tag, designation and number instead of by their ids, after the IDs another system gave both. Objects that cannot be told apart are listed as ambiguous instead of added or removed (#1796).
- **Automatic function text:** the new property *Automatic function text* shows the function text entered, else what a
  format gives, without a format the path function text of the column. The format can be set for the project, for a
  function definition and for a single function, so that a PLC input can show the text of the sensor it is wired to.
  The command `enter_automatic_function_texts` enters the texts where none is entered, to keep them.
- **Formats follow the signal:** `connection_points.signal_target` leads through terminals, plugs and interruption
  points, also to other pages, to the first device that breaks the signal.
- **I/O points in the symbol of a PLC card:** the symbol of a card or its overview can show the address, the description and the location of each I/O point of the device as dynamic texts (**I/O point address [n]**, **I/O point description [n]**, **I/O point location [n]**), sorted by address and without a format to write. The location links to the point in the editor and in the PDF. A symbol with all channels of a card on it shows the values of its channels. In the symbol editor **Add I/O point texts** places the texts of a point and **Repeat** copies them for the following points at a chosen distance.
- **List properties:** one property definition can count something, such as the I/O points of a PLC card, the
  connection points of a device or their targets, and gives each entry its own texts (`user.io[2].address`). Its
  format says what is counted (`each point in connection_points`, up to four steps inside each other) and what each
  part of an entry shows; a `key` names the entries, so that a text stays with connection point 14. The property
  grid shows a list in one line that opens to its entries, *Place all* puts its texts at a symbol in rows, and the
  new command `place_list_property` does the same.
- **PLC modules with all channels on one symbol:** the formats read their channels with `channels`
  (`channels[address <> ""]`), with `name`, `number`, `kind`, `address`, `symbol`, `comment` and `data_type`.
- **Several targets of a connection point** come in the order they are read on the page, from left to right and then
  from top to bottom, instead of the order they were drawn in.
- **Lists in the symbol editor:** the texts of a list property, such as the I/O points of a card, can be picked for the
  attribute blocks of a symbol, and *Repeat* copies the selection for the following entries.
- **Short locations in formats:** the new property *Position as a cross reference* (`function.short_position`) shows a
  location as short as a cross reference on the page it is drawn on, `/4.2`. The lists of the property gallery use it.
- **Links, formats and columns inside a property text:** the format of a property can style a part of its text
  (`style(address, bold: true, bigger: 0.2, color: "#c00000")`, the size relative to that of the property), let each
  part lead to its own page, device or function or to a web address (`link(address, connection_points.target)`), and
  line up columns over all lines (`address & tab(5) & text`). The page, the SVG and the PDF show it. The
  columns of a report can use links and formats too, so each word of a cell can lead to its own place. Filters,
  sorting and CSV keep to the plain text.
- **Property gallery:** premade properties ship with the program, such as a PLC I/O table, a PLC I/O list, the channels
  of a PLC module, the wiring of a device and the text of a connected device. The new tab *Gallery* of the property
  database lists them with a preview; one is part of the project only after *Add to project*, and its format can then
  be changed like that of any other. The commands `list_property_gallery` and `add_gallery_property` do the same.
  Plugins can add entries of their own (`gallery` of `describe`).
- Formats and list properties reach the cards of a PLC station: `station_cards` at the CPU or bus coupler gives each card with `rack`, `slot` and `description`, in the order of the rack tables, and at a card the head of its station; the property gallery has the list ready as PLC card list, with the linked location of each card, and the way back as CPU of the card (#1813)
- **Short circuits between potentials:** a wire between interruption points of two potentials (`+24V` and `0V`), or between a potential symbol and such a point, is now an error of the project check, and the potential list names both. N, PE and DC - on one net (a PEN conductor, 0V on PE) and two names of one phase or direct voltage are no short circuit any more; N joined with PE (without a PEN conductor) or with DC -, two neutral conductors and two DC supplies are a warning. The simulation tells a short circuit that wires alone make, with both potentials. The wires of a short circuit no longer add cross-section errors from the project default.
- **Report pages:** inserting a report page before other pages no longer closes the editor. While the project is analysed again, the page shows the table it had, or that the report is being generated.
- **T-junctions without a source device:** a T-junction whose source is a wire end keeps the connections between its other arms. They were missing from the connection list and from every report made from it.
- **Main part of a protective device:** a circuit breaker whose auxiliary contact is listed first is no longer left out of the short-circuit calculation. The part with the role main counts, whatever its place in the list.
- Command line and MCP server: `delete_cable` deletes a cable and leaves its wires; `set_cable` with fewer cores removes the data of the cores taken away and names those still in use; `add_cable` no longer makes up cores and a cross-section nobody gave (#1843)
- Command line and MCP server: `place_profile` places rails, ducts and busbar systems, `delete_panel_items` deletes items of the panel layout, `rename_enclosure` renames an enclosure with what refers to it; a quarter turn with `set_panel_item --rotation` turns the area an item covers too, so that collisions are found (#1844)
- Command line and MCP server: `place_symbol --untagged` places a symbol without a tag, `delete_page` deletes the continuation pages of a report with its first page, and `merge_symbol_definitions` names added symbols whose name is already in use (#1845)
- Exchanging a symbol keeps its wires square, and at the connection points of the same designation when both symbols have the same ones in another order (#1847)
- Command line and MCP server: `list_unplaced_devices` lists the devices that have data but no symbol and no place in the panel layout, such as those left after their page was deleted (#1848)
- `continue_report_page` gives the added pages the frame, the title block and the description of the first page (#1849)
- Command line and MCP server: `export --page` also chooses the pages of a PDF and of the other exports of several pages, e.g. `1-3, 5` (#1849)
- The cutout of an accessory follows its size when it differs from that of its part, and legend plates are as wide as their text (#1849)
- Command line and MCP server: `sync_library --source` also reads a project in one file (`.oec`), and `copy_pages_from_project` gives the copied devices new tags with `--tag_map` and leaves their parts behind with `--without_parts` (#1850)
- **Connection points inside a wire:** on pages with explicit wire junctions, an interruption arrow in the middle of a wire keeps its connection when the net has a T-junction. It was missing from the connection list and from every report made from it.
- **Who deleted what:** the command line and MCP tool `list_deletions` lists the objects deleted since a revision, a checkpoint or an earlier copy of a project in a project folder, each with the time, author and command of its deletion from the history of the folder; the editor's MCP endpoint offers it too (#1892).
- **Faster checks of large projects:** the check for texts that cannot be read and the cable sizing check read each
  potential and each device once instead of once per page, so the checks of a project of 2,000 pages take a quarter to two
  thirds of the time after a change. The results of the simulation checks are kept in the project folder
  too, unless a plugin adds device models.
- **Faster reopening of large project folders:** the findings of the built-in checks and what the netlists read of each
  page are kept in the project folder (`.cache/results/`). A project unchanged since it was closed shows its check
  results without running the checks again, when they were done before the close, and only changed pages are read again
  for the netlists.
- **Plugins read connections and nets:** a check, report or report step of a plugin can name `connections` and `nets` in `reads`; it gets them from the analysis, with device and connection point names, and is asked again only when one of them changes. Programs and WASM plugins alike (2.13, #1598).
- **The question about plugins in all languages:** the window that asks whether a plugin may start, and the texts of WASM plugins loaded from a file, are translated into the 16 further languages too.
- **Plugins in a sandbox:** a plugin can be a WebAssembly module (`wasm` in `plugin.json`) in the desktop editor, on the command line and in MCP. It reaches no files and no network, `plugin.json` says whether it may read or change the project, and its checks and reports are computed again only when a part of the project they read changes. An example is in `examples/plugins/wasm_sample`.
- **Plugins in the web editor:** Manage plugins loads a WASM plugin from a ZIP file with its `plugin.json` and its module, in the browser and on the desktop, and keeps it for the next sessions. Before a plugin that is unsigned or signed with an unknown key loads, the editor names its author, its signature and what it may do, and asks; a file whose signature does not match is refused. In the browser its checks run beside the page.
- **Property values at levels no longer allowed:** the check "Property values at levels no longer allowed" lists, per property and level, the values a user property keeps at a level its definition no longer allows; its quick fix and the command `remove_disallowed_values` remove them in one undo step.
- **Property values for the whole project from the panel:** right-click the name of a property in the properties panel to set the value shown for the whole project or to clear the project value, one undo step each; offered where the definition allows the project level. The marker of an overridden value names the level it overrides.
- **Function definitions that do not fit are refused:** `assign_function_definition` no longer accepts a definition for another kind of function than the symbol, or one with more connection points than it has.
- **Place in another representation:** the right-click menu of a selected symbol of a device and
  the ribbon (next to *Replace symbol…*) draw its function once more: the next click places the
  single-line symbol of a multi-line one (or the other way round), on an overview page the
  function's own symbol; the new symbol shows the function's data (roadmap 2.19).
- **Part variants in the panel layout (roadmap 2.22):** the panel layout reads part
  variants with the fields of their base part filled in, so a variant that inherits its
  dimensions is placed at its base part's size instead of the default size; climate,
  copper, terminal strips and installation plans read variants the same way.
- **Part variants (roadmap 2.22):** a part can be a variant of another (*Variant of* in the
  parts editor's Data portal tab, `variant_of` in the part data). It stores only what
  differs: every field it leaves empty takes the base part's value when the part is read,
  along a chain of variants. Selecting a variant brings its base into the project, and the
  check `variant_cycle` reports a part that is a variant of itself.
- **Function templates kept by function (roadmap 2.22):** a function keeps the function
  template of its device's parts it was paired with (`template` of its symbol), so moving
  it or clearing its designations no longer pairs it with another template. The commands
  `open_templates` and `unpaired_functions` list the open templates and the functions
  without one, and `place_open_template` places a function from an open template.
- **Closed and preferred ways (roadmap 2.27):** a cable duct can be closed like a routing
  path: nothing is routed along it, on the mounting plate, on the door and in 3D. A duct or
  a path can be preferred: the routing takes a longer way along it, and the wire keeps its
  real length. Routing paths can be drawn on the inside of the door, on the side walls and
  on the mounting planes; they join the ducts there. The set length of a path now counts for
  cables routed in 3D too. Commands: `closed` and `preferred` of `set_panel_item`,
  `preferred` and `face` of `edit_routing_path`, `face` of `add_routing_path`. Versions up
  to 0.1.7 refuse a project that uses one of these.
- **Crossings of a door leaf (roadmap 2.27):** a door leaf can hold crossings, the places
  where wires, cables and tubes are to cross its hinge: each with its height, its width, the
  length of its loop, what it is for and the classes it admits. The commands are
  `add_door_crossing`, `edit_door_crossing`, `remove_door_crossing` and
  `list_door_crossings`; the new check *Door crossings* reports one that reaches beyond its
  leaf, overlaps another one or whose leaf is gone. They are stored and checked only: nothing
  is routed through them yet. Versions up to 0.1.7 refuse a project with a crossing.
- **General routing rules (roadmap 2.27):** a routing rule can apply to a potential, a class,
  all cables or all wires instead of one wire, for example "potential 24V avoids duct A" or
  "all cables through the path at the cable entry". It also holds for what is added later. The
  order of the list still decides: where two rules disagree, the higher one wins, general or
  not. Cables follow such rules in the 3D routing. Wires and cables with control points, or
  that follow another route, are left as they are, and so are frozen routes. The check
  *Routing rules* names what a rule could not be followed for, once for each reason.
  `add_route_rule` and `edit_route_rule` take `potential`, `class` or `all`.
- **Closed segments in the plant network (roadmap 2.27):** a cable tray, conduit or other
  segment of the plant network can be closed, in the network table of the field wiring or
  with the new command `field_edit_segment`, which changes a segment. No cable is laid in it;
  the cables take another way, and lengths and fill follow. An edit in one hall no longer
  plans the cables of the others again. Where two ways are equally long, the IDs of their
  segments now decide instead of the order in the project, so cables on such ways, and the
  fill there, can change once. All other routes, lengths and fill stay as they were: the
  demo and the example projects have no plant network, and with one laid under each of them
  for the comparison the results are the same as before. Wires, hoses and duct fill in
  cabinets are the same in all of them too. Versions up to 0.1.7 refuse a
  project with a closed segment.
- **One list decides how routes run (roadmap 2.27):** the control points of a route laid by hand, and the
  route it runs beside, are now a rule in the list of routing rules, with a place you can change. The
  highest rule that can be followed leads: a rule for ducts above the one that lays a wire by hand wins, and
  so does a general one; the check *Routing rules* names the points that are not used then. New points go to
  the head of the list, below the rules the wire has of its own. Projects with control points are converted
  when they are opened, and their routes stay as they are, with one exception: for a wire with control
  points and a rule of its own, the general rules now hold beside its own rule. The project file has the
  new format 2026.12.27.
- **Merging routes laid by hand:** two branches that change different routes merge without a conflict, also
  when only one of them was opened by the new version.
- **A route beside several others (roadmap 2.27):** one routing rule can lay a route beside several routes, one
  after the other: for example out of a full duct beside one wire, then by the automatic routing, and further on
  beside another one. In the command line `follow_route` adds such a stretch with `stretch`.
- **Routing paths join cable ducts (roadmap 2.27):** a routing path drawn over the
  mounting plate now joins the cable ducts it lies in or comes within 5 mm of, and other
  paths it meets. Wires and hoses that run in ducts take it from duct to duct, and wire
  lengths and duct fill follow every change of it. A path can be closed and can have a set
  length; the new command `edit_routing_path` changes a path. In a project in which a path
  already links ducts, wires, lengths and duct fill can change: close the path, or limit
  its kind or classes, to keep them out. Versions up to 0.1.7 refuse a project with a closed
  path or a set length.
- **Routing rules for a wire (roadmap 2.27):** a rule leads a wire through chosen cable
  ducts and routing paths, or round them, and the duct fill and the wire length follow. The
  rules are one ordered list in the project: where two disagree, the higher one wins. A step
  whose duct is deleted or cannot be reached is skipped, and the new check *Routing rules*
  reports it. The commands are `add_route_rule`, `edit_route_rule`, `move_route_rule`,
  `remove_route_rule` and `list_route_rules`. Versions up to 0.1.7 refuse a project with a
  routing rule.
- **The routing network in the editor (roadmap 2.27):** Layout space › Show › *Routing
  network* draws the cable ducts and routing paths of the mounting plate as a network, in the
  front view and in 3D: each stretch in the colour of its load, the junctions, and closed paths
  in red. The way of the selected wire is marked in the front view.
- **Routing rules in the editor (roadmap 2.27):** the properties of a wire say which rule
  decided its way, and *Lead through* and *Keep out of* put it on another one by choosing a duct
  or path in a menu or on the mounting plate. The enclosure properties list the routing rules in
  their order, to add, move, extend and remove them, with what could not be followed.
- **Planning objects with a level of detail (roadmap 2.28):** besides segments, the
  pre-planning holds functions, loops, containers and connection plans, created with the
  command `create_planning_object` in a segment or in a container of it (a function is
  refused as parent). Segments and planning objects have a level of detail
  (`set_planning_level`), shown in the pre-planning pane; the check `preplanning` reports a
  level above the setting `project.max_planning_level` (3 without a value). Older versions
  refuse a project that uses them.
- **Segment definitions and the refinement diff (roadmap 2.28):** segment definitions are
  library items (kind `segment_definition`) with the kind of planning object, default values
  and nested children; `create_planning_object` makes an object from one with its children.
  The command `refinement_diff` lists the planning values changed since a planned device was
  refined, with a conflict where the device's value was changed by hand;
  `apply_refinement_update` applies the others in one step. A device that is gone is reported
  by the check `preplanning` and no longer generated again. Older versions refuse a project
  that uses them.
- **A page for an empty report:** a report block with pages for every group can keep one page without rows while no group has any (*A page without rows while no group has any* in the *Report blocks* pane, `set_report_block empty_page=true`); the page keeps its name and place when rows come.
- **Report blocks after a batch:** with the new setting *Generate report blocks that are out of date again after a batch* (`project.regenerate_report_blocks`, off by default), a batch of commands, a stored script, a program or an unattended run generates the report blocks that are out of date again, in its own undo step; frozen blocks and blocks with locked or protected pages stay as they are.
- **Out-of-date report blocks:** a report block whose report has changed since its pages were generated is marked *Out of date* in the *Report blocks* pane and by `list_report_blocks` and `list_report_tree`, until it is generated again; generating a report that has not changed makes no undo step.
- **Frozen report blocks:** a report block can be frozen (*Frozen* in the pane, `set_report_block frozen=true`): its pages keep what they show now and are not generated again until it is unfrozen.
- **Pages of a removed report block:** they are pages of their own now; a new block of the same name no longer takes them over. A block changed to another report shows it on the pages it keeps.
- **Report pages output or copied into another project:** the output of a project without a name adds its pages instead of replacing pages of unknown origin, and the rows of a frozen page copied into another project no longer lead to unrelated pages there.
- **Report blocks linked by ID:** the pages of a report block belong to it by a hidden ID instead of its name: they stay with it when it is renamed, when another block takes its old name and when git merges two branches. Report blocks taken over from another project in the comparison keep the pages this project has for them, and a page that two merged branches both generated is there once after the next generation. Older projects are linked by the names when they are opened; blocks that share a name get names of their own. A page output from another project no longer counts as one of a block that has the same name here. A page with shortened device tags and a group filter that was typed in the short form shows no rows any more: type the full tags.
- **Least rows of a group in a report block:** with several groups on one page, *Least rows of a group* (`group_rows`: a group does not start at the bottom of a page with fewer rows).
- **Stale report blocks in a batch:** `generate_report_blocks out_of_date=true` generates only the blocks that are out of date, as the last step of a batch in its undo step; blocks with a locked page are named and left.
- **Detach frozen report pages:** *Detach pages* (`detach_report_pages`) makes the pages of a frozen report block pages of their own that keep their content.
- **Lists show what a working section keeps:** *Devices*, *Cables*, *Edit in table*, the parts of the project and the panel layout mark with 🔒 and the reason what a branch, a held section or the rights on the project server keep, and turn off what would be refused. *Fill*, *Replace* and a replacement of all symbols of a type leave out what is kept, say how many and why before, and stay one undo step (#1588).
- **Pages outside a working section are shown read only:** on a branch limited to a working section, in the project while a branch holds one, and on the project server with rights on a section only, the pages that may not be edited have 🔒 on their tab and in the page list and say which section and branch keeps them, before an edit is refused. What may still change there, such as the texts of the section's own devices, stays editable in *Properties* (#1588).
- **Rights per working section:** a grant of the project server on `project/section` gives the edit rights of its role on the objects of that working section only. A save that touches an object outside it, moves one in or out, or changes data of the whole project or the sections themselves is refused with the reason (#1588).
- **Working sections in the editor:** *Project data › Reports › Working sections* lists the working sections with the number of their objects and their overlaps, and makes, changes and deletes one with a preview of the objects its filter selects (#1588).
- **Branches of a working section:** a project branch can be limited to a working section (*Project branches*, `branch_create --section`): it changes only the objects of that section, the project leaves them as they are until the branch is merged, and the merge refuses anything outside. *Release section* (`release_working_section`) gives the section back without a merge, and the table of the working sections names the branch that holds each (#1588).
- **Project changes into a branch:** *Take project changes* in *Project branches* (`branch_update`) takes what the project changed since a branch was made into it, also into a branch of a working section, as one undo step of the branch. Where both changed a value you choose a side, and what was taken or decided does not come back with the next update or the merge (#1588).
- **Working sections:** a named part of the project as a saved filter over its pages, devices or cables (`define_working_section`, `list_working_sections` with the overlaps, `delete_working_section`). The page exports (PDF, HTML, SVG, pictures, DXF, DWG, Visio), the `report` tool and the CSV and Excel files of the *Reports* window can be limited to one (#1588).
- **Pages as SVG images:** *File › Export* and the command line write the chosen pages as a ZIP archive with an SVG file per page (`svg_zip`).
- **Project statistics follow the checks:** the errors and warnings counted by the report "Project statistics" are those of the checks that ended last, also when the report was opened while they were still running.
- **Large projects take less memory and copy faster:** the undo history, the checks and the reports share the pages of the project instead of keeping copies of their own.
- **Memory over a long session:** values of block properties, 3D routes and panel results that nothing
  has shown for some hundred edits are let go, also those of deleted objects. They are computed again
  when they are shown.
- **Projects with a panel layout copy faster:** the undo history, the checks and the reports share the enclosures instead of keeping copies of their own.
- **Large projects copy faster:** the undo history, the checks and the reports share the data of the devices of a project instead of keeping copies of their own.
- **Plugins that react with an edit (roadmap 2.44):** a plugin whose `events` entry says `"edits": true` can answer a
  change of the project with commands. They run as one undo step of their own, which names what caused it, in the editor,
  on the command line and in the MCP server. Undone steps and changes of other users are not answered, and plugins that
  answer one another are stopped after eight rounds.
- **Question before a script runs by itself:** the window takes no click in its first second, so that a click meant for the
  drawing under it does not allow the script.
- **Scripts that run after a change (roadmap 2.44):** a stored script with `on` runs by itself after the changes it names,
  for example after every symbol placed, and gets the ids of what changed. Because scripts come with the project, none does
  so unless allowed: the command line and the MCP server read the allowed names from `OPENECRAFT_SCRIPT_TRIGGERS`; the
  editor asks the first time and remembers the script as it is.
- **Stored scripts (roadmap 2.44):** a project keeps sequences of commands as library items (kind `script`):
  `define_script` checks and stores one with its parameters, conditions and loops, and it runs as the command
  `script_<name>` on the command line, in the MCP server and in `batch`, as one undo step. Every command in it is held to
  the rights of the user and the limits of the MCP server. The editor lists them with the commands of the plugins,
  and its assistant asks for the commands a script calls. Older versions refuse a project that has scripts.
- **Install plugins in the editor:** the Plugins pane installs a plugin from a Git repository, a folder or a ZIP archive, looks for newer versions, updates and uninstalls the installed ones. A plugin just installed starts only with Load plugin or at the next start.
- **Install plugins:** `openecraft-cli plugin install <repository>[/folder]` installs an external plugin from a Git repository, a folder or a ZIP archive, `plugin list --check true` shows which have a newer version, `plugin update` installs it and `plugin uninstall` removes a plugin. The editor and the command line load the installed plugins at every start; installing itself starts nothing of the plugin.
- **API range of a plugin:** `api_max` in `plugin.json` names the highest API version a plugin supports, beside the lowest (`api`). Outside the range the plugin is refused when it is installed, updated or loaded, with a message that names the range.
- **Plugins of a company:** `plugins.json` beside the settings file of the company names plugins and signing keys for all its computers. The editor and the command line install the plugins named there and start them without a question; another version of them is refused, also as a ZIP file. A WASM plugin kept from an earlier session is checked at every start: when its key was withdrawn it asks before it runs. When the file cannot be read, nothing in it is trusted. AI agents (MCP) cannot name the file.
- **Signed plugins:** `openecraft-cli plugin key` makes a key and `plugin sign` signs an external plugin with it. A plugin whose files were changed after it was signed is refused, and `author` in `plugin.json` names who made it.
- **Programs of external plugins:** a program given by a relative path in `run` must now be a file in the folder of the plugin, also for a PLC gateway. A plugin that started one beside its folder (`../tool`) or from the current folder of OpENECraft is no longer loaded; a bare name such as `python3` and an absolute path still work.
- **Trust in external plugins on the command line:** `openecraft-cli` no longer starts an external plugin before you said that you trust it. `plugin trust <id>` shows who it says made it, what it starts and what it may do; with `--digest` it keeps your answer for exactly these files, so an update asks again. This also applies to plugins already installed and to the folders of `OPENECRAFT_PLUGINS`; a folder given with `--plugins` counts as trusted for that command. An AI agent (MCP) can neither answer nor touch the plugin folders and the answers.
- **Trust in external plugins in the editor:** the editor no longer starts an external plugin before you said that you trust it. A window shows who it says made it, where it came from, what it starts and what it may do; the answer holds for exactly these files and for the command line too. The Plugins pane lists the plugins not started and takes trust back. Plugins already installed and the folders you added are asked about once.
- **What a WASM plugin may do:** the Plugins pane, the help of `plugin_install` and the documentation now tell the two kinds of external plugins apart: a program runs with your rights, a WASM plugin in a sandbox without files and network. The question before one is loaded shows whether it may read or change the open project.
- **Main functions that are not placed:** the new check `main_functions` lists, as an information, each device whose main function is drawn nowhere: a contactor or a circuit breaker that is in the device list or the panel layout only, or whose symbol is drawn only on an overview page. Terminal strips, plugs, PLC cards, cables and parts without a main function are not listed. A device drawn in single-line on a page type that is not analysed keeps that symbol as its main function, so `list_placements`, `set_main_function` and the panel layout find it (#1508).
- **Constraints in the panel layout:** `add_constraint` states how points of two items of an enclosure lie to each other (on each other, aligned, at a distance, offset or angle) or that an item stays where it is; `list_constraints` shows what is measured and whether it holds, and the check `layout_constraints` warns when a move breaks one. Nothing moves by itself. A project with constraints is written in the newest file format, which 0.1.7 does not open.
- **Mounting by handle and mounting point:** the command `mount_panel_item` mounts a device on a rail by a pair of points, e.g. its left edge on the left end of the rail or its middle 120 mm from the start; `list_mounting_points` lists the points of rails and devices. The pair is kept in the project while the rail is moved. A project with such a pair is written in the newest file format, which 0.1.7 does not open.
- **Handles and mounting points in the panel layout editor:** an item dragged or placed in the front view and the 3D view is held by its handle, `A` takes the next one, the mounting points in reach are marked, and dropping it on one mounts it there, e.g. a device by its left edge on the end of a rail. The selected item is now dragged in the 3D view too, and devices are placed there. The properties show and change *Handle* and *Mounting point*. What is mounted on an item moves along with it.
- **Poses of panel items:** `list_placements` gives a device in the panel layout as `layout_3d` too, beside `panel_2d` for the same item, with its pose in 3D (place and quaternion) in the enclosure, on the rail or plate it is mounted on and in the room the enclosure stands in.
- **Mounting on points of plates, faces and devices:** `mount_panel_item` also puts a rail, duct, device, accessory or mounting plate by a corner, an edge middle, the middle or a drill hole onto a corner, an edge middle, the middle or a drill hole of a mounting plate, a face, a mounting plane, a device or an accessory, e.g. a rail by its left end on the corner of a plate. `list_mounting_points` lists these points. The choice "Mounted on" in the editor no longer offers the sides of a barrier.
- **Project branches in the editor:** the pane *Project branches* makes, shows, reviews, merges and discards branches
  of a project folder; a merge with conflicts asks for a side per file.
- **Merging a project branch:** a renumbering of devices on one side no longer refuses the merge, and a branch that was
  merged before is merged again only when you confirm it (`branch_merge --again`), because that brings back what the
  project changed or removed since.
- **The branch shown is named** in the window title, the project tab, the ribbon, the status bar and *File*; it can no
  longer be checked in to Vault as the next version of the project.
- **Safer branches:** the files of a branch are flushed to the disk before they replace the old ones, and the steps for a
  branch discarded and made again under its name by another program are not written to the new one.
- **An AI agent kept on a branch** (`OPENECRAFT_MCP_BRANCH`) can no longer replace an existing file with
  `extract_subproject` or `archive_project`, and a branch name that is not valid text no longer leaves it on the project.
- **Branches of a project folder:** `branch_create`, `branch_switch`, `branch_changes`, `branch_merge` and
  `branch_discard` on the command line and MCP keep changes apart until they are reviewed and merged by the rules of
  the merge driver; `OPENECRAFT_MCP_BRANCH` keeps an AI agent on its own branch.
- **`setup_git`:** the command line registers the merge driver of project folders (and long paths) in their git
  repository, which had to be set up by hand.
- **Shorter pauses when a project folder is written:** the editor writes the changed files of a project
  folder beside the window, so that drawing and typing go on meanwhile. Closing the project and
  Save as wait until the files are written.
- **Save as a new project folder no longer stops the window:** the status bar shows "Saving…" while the folder is
  written; then the project goes on there. What you draw meanwhile goes into the new folder too.
- **Save of a project folder no longer stops the window:** the status bar shows "Saving…" while the files are
  written, and the message "Saved" follows once they are. What you draw meanwhile is kept and counts as a new
  change. The regular store of the state of the program no longer waits for the files either.
- **Clean up the history (roadmap 3.15):** `clean_history --before <day>` lists the operations of the days before that one
  in the history of a project folder and with `--dry_run false` removes them. The history keeps the hashes of what went, so
  `check` accepts it. An undo that reaches the removed steps says so.
- **Archives without history (roadmap 3.15):** an archive of a project folder can leave out its history, who changed
  what and when, for example before it goes to a customer: a check box in the archive settings and
  `archive_project --no_history`. By default it is kept.
- **Undo after a git merge or pull (roadmap 3.15):** a change of yours is no longer undone over a colleague's change of the
  same property that came with a merge or pull; undo names who changed it and when. Other properties are undone as before.
- **Undo the rest (roadmap 3.15):** when another user changed a part of your last step since, undo is refused with the
  reason as before, and *Home › Edit › Undo the rest* now takes back the part nobody else changed. AI agents do the same
  with `undo` and `rest`.
- **Drag objects into another project (roadmap 3.16):** objects of a page moved with the mouse and released over
  the window of another open project are copied there, to the place under the pointer, as *Copy to project* does.
  They stay where they were in their own project.
- **Pull requests of a project on GitHub:** `setup_git --workflow` writes a GitHub workflow into the repository of a
  project folder. On every pull request it fails for a damaged or half-merged file and for errors of the project check,
  and lists the pages that look different with a link to their pictures.
- **`changed_pages`:** the command line lists the pages that look different since a git revision, with a picture of each.
- **Pictures of pages:** a text with a control character, such as the line break of a text pasted from Word, no longer makes
  the SVG file unreadable and the PNG picture fail.
- **`repair_project`:** the command line repairs a project folder that does not open because of damaged or half-merged
  files, from the daily backup and the history, and keeps the damaged files beside the folder.
- **The calculations and diagrams of the built-in reports as code steps:** every built-in report runs
  from a report definition now (roadmap 3.20). The reports that formats do not give (short circuit,
  cable diagram, climate and others) are code steps by their names, listed by `list_report_steps`,
  which a definition of the project can name: `{"name": "our_climate", "code": "climate"}`. A
  definition with a code step and no columns lists no objects and is computed again only when what
  its step reads changes.
- **Report definitions over the inspection, the loads and the assemblies:** a report definition can
  have the circuits, the sources or the summary items of the inspection and test report
  (`"root": "inspection_circuit"`, `"inspection_source"`, `"inspection_item"`), the loads of the
  mains (`"load"`), the loads of the power supplies (`"power_supply_load"`) or the switchgear
  assemblies (`"assembly"`) as its rows; they give the rows of the inspection reports, the load
  calculation, the load budget of the power supplies and the assembly ratings, which run from
  shipped definitions now (roadmap 3.20).
- **Report definitions over safety functions and rule checks:** a report definition can have the
  subsystems of the safety functions, each function closing with a row of its own
  (`"root": "safety"`), or the rules of the active rule sets (`"rule_check"`) as its rows; they give
  the rows of the safety functions and the verification, which run from shipped definitions now
  (roadmap 3.20). Both reports are computed again only when what they read changes.
- **Import conversions in the format language:** the conversion of a column of an import scheme is an expression of the format language over `value`, the text of the column (`upper(trim(value))`, `"-" & value`, `regex_replace(value, "^=A1", "")`); the scheme editor of the import preview shows a wrong expression with its error, and the preview marks a column whose conversion fails and leaves it out. Schemes with the conversion steps of earlier versions (`trim|upper|prefix:-`) are converted into the expression that gives the same values when they are read.
- **Import schemes and export profiles as library items:** import schemes and export profiles are library items of their own (`library/general/import_scheme/`, `export_profile/`), so a library sync takes them from the company's master library, and on the command line `import_into` and `export` also use one of the master library that the project does not have (the project's own of the same name wins). A project folder of an older version keeps them in its index until it is saved, which moves them; a folder saved now needs this version (folder layout 20, archive version 15).
- **Collect referenced files:** `collect_referenced_files` (command line and AI agents) finds the files that links of
  texts, properties and parts name by a path, lists them with their size and takes them into the project, so that
  archives, backups and copies hold them. A file outside the project folder or larger than 20 MB is only taken
  when it is named. The links change in one undo step, the originals stay.
- **Remove unused library items:** Project maintenance finds the symbols, title blocks, plot frames, layers,
  schemes, definitions and other library items of the project that nothing in it refers to, lists them by kind and
  removes the ticked kinds in one undo step. Whatever a page, a format, a setting, a script or a revision
  mentions stays; items used by hand, such as page templates and scripts, stay and are named. On the command
  line and for AI agents: `remove_unused_library_items`, which only lists unless `--dry_run false` is given.
- **A journal that cannot be written is shown:** when the operation journal of a project folder cannot be
  written (a full disk, a lost network share), a message says so once, and the status bar shows *Journal not
  written* with the reason until it works again. Meanwhile each change goes into the project files at once,
  as before.
- **Drawings of project folders in the web editor load when a page is shown:** a page of a
  project folder kept in the browser is drawn at once and its drawing follows a moment later,
  instead of the page waiting for it; a folder opened again from its open cache reads no page
  and no drawing.
- **Git branches in the editor:** the Git pane creates a branch, switches to one, also to one only the remote has, and deletes
  merged ones. A switch shows the project as the other branch has it. With changes not committed it is refused and offers the
  commit; edits made while git works are kept.
- **Clone a git repository in the editor:** *File › Open project › Clone git repository…* clones into a new folder and opens the
  project in it, also one in a subfolder, or lets you choose among several. An address with a password is refused, nothing the
  repository brings is run, and a clone that is cancelled or fails leaves nothing behind.
- **Pull requests from the editor:** the Git pane shows the pull request of the branch at GitHub with its checks and the list of
  changed pages of the project workflow, or makes one with a title, a text and the branch to merge into. It uses GitHub's own
  program `gh`; without it the pane pushes the branch and opens the page of GitHub.
- **Commit from the editor:** the Git pane commits the changes of a project with a message proposed from them, and other
  files with a tick. The last changes of the editor are written first and the files are checked, so that a broken project is
  not committed. What was staged elsewhere stays staged, a hook that refuses the commit shows its message, and one that does
  not end can be cancelled.
- **Merge conflicts in the editor:** the Git pane shows each value both sides of a merge changed, with its object and property,
  and you take a side for each. *Finish the merge* checks the project and commits it. Tags and wire numbers both sides gave are
  shown before they change. A project opened during a merge keeps its edits until the merge is finished or taken back.
- **The first push without a terminal:** where a repository has no remote yet, the Git pane takes the address of an empty
  repository, for example one made at GitHub, and adds it. An address with a password is refused, and a wrong one can be
  changed there until something was pushed or fetched.
- **Commit to git right after an edit:** the command lists that edit at once and puts the cursor into the message.
- **Git commands with the history or the page pictures open:** *Commit to git*, *Pull and push*, *Git branches* and *Pull
  request* show their part of the Git pane instead of leaving it covered.
- **No change of its own after a pull:** a project that git merged into no longer shows `data/next_id.json` as deleted.
- **History of a page or device in the Git pane:** *History* lists when a page or device of a project folder was changed, by
  whom and what of it, under the git commit that brought each change, also across merges, renames and pages deleted since. A
  click on a commit shows the pages it changed, before and after.
- **Git pane:** *Project data › Git* shows the git repository of a project folder in the desktop editor: its branch, how
  far it is ahead of and behind its upstream branch, a merge or rebase under way, and the changes not committed by page
  and object. A click goes to the object or shows its old and new values in the Compare pane. Reading changes nothing in
  the repository.
- **Set up git from the editor:** the Git pane makes a git repository for a project folder and registers the merge driver
  and the hooks in it, among them one that writes the last changes into the files before a commit, and writes the GitHub
  workflow on request. A hook that is there already is kept. Programs that a repository names itself (hooks, filters and
  other settings) are listed and run only after you allowed them.
- **State of the git repository:** `git_status` (command line and MCP) shows the branch of a project folder, how far it is
  ahead of and behind its upstream branch, a merge or rebase under way, and the changes not committed as pages and
  objects by name instead of files. It changes nothing.
- **Fetch, pull and push from the editor:** the Git pane gets the commits of others and sends yours. Before a pull that merges it
  shows what both sides changed and offers another client number where two working copies use one. A pull with changes not
  committed is refused, edits made during it are kept, and a merge with conflicts can be taken back. A push never replaces
  commits of others: it offers the pull. A pull that brings other hooks asks before one of them runs.
- **Work trees for agents:** the Git pane creates a branch in a folder of its own beside the repository, for an AI agent to work in
  while your project stays open as it is, shows the folder for `OPENECRAFT_MCP_ROOT` and removes it when nothing in it would be lost.
- **Client numbers per git work tree:** two linked work trees of one repository no longer create objects with the same ids.
- **Page pictures between two commits:** *Page pictures* in the Git pane lists the pages that look different between two
  commits or branches of a project folder, with the new and the removed ones, and shows the page chosen before and after,
  side by side.
- **Check before a git merge:** `merge_check` (command line and MCP) lists what both sides of a merge touched since
  their common base: the same property or object edited on both, edits of what the other side deleted, clashes of client
  numbers, and tags, wire numbers and page numbers given to different objects, with whether a tag or wire number was
  given automatically or typed. It changes nothing.
- **Check after a git merge:** `setup_git` registers a git hook that lists after every merge what both sides touched
  (`check_merged`), and the editor shows the same list as a message when it opens a project folder whose last commit is a
  merge. A `post-merge` hook that is there already is kept.
- **Automatic values given again after a git merge:** `merge_renumber` (command line and MCP) gives the tags and wire
  numbers that both sides of a merge gave to different objects again on the incoming side, where they were given
  automatically: `-K5` on both branches becomes `-K5` and `-K6`. `dry_run` lists the new values first, and the change is
  one undo step. Typed values and page numbers are listed and stay.
- **Property arrangements, check schemes and revision styles in a standard:** a standard of the project can hold property arrangements, check schemes, revision styles and the numbering schemes of the revision index too. The ones a project has chosen follow the list of standards, and symbols are placed again as the arrangement of the first standard says. While an item comes from a standard, the project's own of that name cannot be changed by mistake; the message names the standard. When a chosen item is taken out of its standard, the choice goes to the item of the same name in the next standard; when a synchronization renames it, the choice follows. A settings file is taken without its checks while a standard sets them, and the message says so.
- **Renaming a property reaches the standards:** the property arrangements, title blocks, plot frames and page templates of the project and of its standards name the new key after a rename, so their texts no longer stay empty.
- **Kinds chosen by name from a standard:** a standard of the project can now hold global replacement tables, labeling schemes, import schemes and export profiles. With the client's standard in front, `export` finds a profile only that standard has, without a master library, a format reads the client's replacement table (the project's own level still wins) and the marking files take the client's columns. The marking pane, the import preview and File › Export show such items with their standard; `marking_schemes`, `list_import_schemes` and `list_export_profiles` give it as `standard`. A replacement table named by a report or view definition can no longer be removed as if nobody used it.
- **Renaming a property reaches texts, report forms and rules:** free texts on pages with their translations, the stamp, the texts of report forms and the conditions of the rules of a project name the new key after a rename. Before, the texts stayed empty and the rules no longer found the property. When a protected page names the property in a text, the rename is refused and the message names the page.
- **Report forms of a standard:** a standard of the project can now hold report forms, report schemes and report definitions. With the client's standard in front, a parts list shows the client's columns without a change of the page, a scheme such as `Compact` is found for each report on its own (`device_list/Compact`), and a report definition only the standard has is a report in the editor, on the command line and over MCP. Report blocks that follow the project get the pages the form needs. The *Forms* and *Report designer* panes show such items with their standard, read only; `list_report_schemes` and `list_report_definitions` give it as `standard`. Renaming a property changes the formats of the definitions in the standards too.
- **Items of a client's standard as files:** the title blocks, plot frames, report forms and other items of a standard other than General are files of their own in the project folder, `library/<standard>/<kind>/`, each with an ID that follows a rename. Two people can change different items of a standard in git without a conflict, and a file edited by another program is read back as one undo step. A folder of a standard the project does not name is reported and left as it is; *Check library files* takes it. The first save of an older project folder writes the files; older versions then refuse the folder.
- **A master library per standard:** each standard of a project, not only General, can have a master library of the company. Its folder is chosen in the pane *Standards*, where *follow* takes its newer items without asking when the project is opened. *Synchronize library* compares one standard after the other; a new item that would replace one your pages use is not ticked and names the pages. On the command line and in MCP, `set_library_master`, `set_library_follow`, `sync_library` and `pin_library_revision` take `standard`.
- **Standards pane:** *Master data › Standards* shows the ordered list of standards the project's library items are looked up in: drag a standard to reorder it, give a single kind a list of its own, and see for every plot frame, title block, form, macro and symbol which standard it comes from; its menu pins it to another one and takes the pin back. Every change is one undo step and names the pages it draws otherwise. The title bar shows the list once a standard stands in front of General, and the choosers of title blocks, plot frames, page templates, report schemes and 3D macros name the standard of each item.
- **Title blocks of a standard:** a standard of the project can now hold title blocks. With the client's standard in front (`set_standards --order acme`), every page that names the title block `Client` is drawn and printed with the client's; without it, the project's own comes back, and `pin_library_item` keeps one where it is. *Forms › Title blocks* shows the standard of each and lets you copy one to change it, `list_title_blocks` gives it as `standard`, and the check *Items from standards further down the list* also names title blocks. A change that would leave a page without its title block is refused.
- **What a change of the standards changes:** `set_standards`, `pin_library_item`, `copy_library_item` and `remove_library_item` answer with the plot frames and title blocks that differ, their pages and which of these are released. `list_standards` lists the kinds a standard can hold and those that stay General's, with the reason.
- **Numbering schemes of the project:** a project can have its own numbering scheme for the item numbers of its symbols or function definitions, in place of the shipped one. `set_numbering_scheme` sets its segments, or removes it, on the command line, through MCP and in the editor's Plugins tab, and names the items whose number no longer fits. `set_item_number`, the check `item_numbers` and the Insert center follow it, and `list_numbering_schemes` shows which scheme applies in the open project and where it comes from. The scheme is a library item (`library/general/numbering_scheme/`), so a library sync takes it from the company's master library and a standard of the project can hold one. A project without a scheme of its own keeps its numbers and checks as they were.
- **Item numbers of the project's symbols and function definitions:** a symbol or function definition of the project keeps an item number by the numbering scheme of its kind. `set_item_number` gives it and `list_item_numbers` lists them on the command line, through MCP and in the editor's Plugins tab; a number that does not fit the scheme, that another item already has or that names other connection points than the item has is refused, and the check `item_numbers` reports such numbers edited into the files by hand. The Insert center shows the number of a project symbol and finds it by it. A project that holds such a number is written in format 2026.12.27, which 0.1.7 does not open.
- **Rights per operation:** every command of the editor, the command line and MCP runs under the rights of the user on
  the open project. A change of a page needs *Edit pages*, a change of project data *Edit project data*, and five new
  rights per function (*Edit the library*, *Edit parts*, *Generate*, *Release*, *Export*) guard the commands of their
  area; a refused step leaves the project as it was. Projects opened from a file keep every right (roadmap 4.11).
- **Rights in the editor and on the command line:** the editor takes the rights of a shared project from the project
  server, checks its direct edits as well and greys out the commands whose right is missing, with the reason in their
  tooltip. Everything that leaves a project (exports, prints, copies, share links, uploads) needs *Export*.
  `openecraft-cli --as-role viewer` (also for `mcp`) runs with the rights of a role, and `--project-server` or the MCP
  tool `open_shared_project` opens a shared project with the rights the server grants, without sending changes back.
- **Page macros on overview pages:** a page macro holding a single-line drawing becomes an overview page when it is inserted after an overview page, or when single-line is its own type. The documentation of macros describes the Macros pane.
- **Representation types in the macros pane:** the card of a macro lists the types it holds and takes a further one from the open page (multi-line, single-line on an overview page, the panel layout on a mounting layout) or from the segment selected in the pre-planning pane. A macro inserted while a mounting layout is open is placed by its panel layout in the layout space, and the pre-planning pane's "Insert macro" adds its planned devices to a segment. On the command line `insert_library_macro` takes a `segment`, and `list_macros` names the representation types of every macro.
- **Macros with several representation types:** one macro holds multi-line, single-line, panel layout and pre-planning items; placed on an overview page it draws its single-line items, on a mounting layout its panel items, in a pre-planning segment it adds its planned devices, on every other page its multi-line items (`insert_macro`, `set_macro_representation`). Version 0.1.7 drops the further types when it saves a macro library that has them.
- **Check of the path areas of plot frames (roadmap 4.7):** the new check *Path areas of the plot frames* (`plot_frame_areas`) warns about a column or row area of a plot frame that overlaps another, lies outside the border, or has no width or height. The message is shown on the first page that uses the frame.
- **Docking aids:** while a pane's tab is dragged, a cross of markers over the tabs under the pointer docks it left, right, above, below or as a tab when let go on one; dragged with Ctrl it leaves the dock for a window of its own where it is let go (F23.2, #527).
- **Checks in grid operator profiles:** a grid operator profile can carry rule-set checks (`checks`, as in a customer rule set, for example of scope `Enclosure`) for the rules beyond its fixed fields. The check *Grid operator rules* runs those of the national profile, then those of the operator in effect; `grid_requirements` lists them, and `import_grid_profiles`, `export_grid_profiles` and the parts server library `grid_operators` keep them. A project that brings such a profile along is written in the newest file format, which 0.1.7 does not open (it would drop the checks); earlier versions ignore the checks of a profile file.
- **Rule sets for enclosures:** checks of a customer rule set can look at the enclosures of the panel layout (scope *Enclosures*): their size, part and technical data, the field grid of their panels (meter places, meter mountings, reserve and control places, module spaces, connection point zone, room for additional devices, network systems) and the grid country and operator of the project. The rules a grid operator adds for meter cabinets can so be kept in a rule set file and imported like any other; `examples/rule-sets/grid-operator-meter-cabinets.json` is an example. Earlier versions cannot read a rule set that uses this scope.
- **More loads in a design specification:** besides motors, a design specification takes 230 V socket outlet and lighting circuits and 24 V valves. The motor protection switch of each motor reports to a PLC input card, the valves are switched by a PLC output card. The specification can be a sheet too: CSV (`generate_from_specification --sheet`) or a JSON, CSV or Excel file (`generate_from_specification_file`).
- **Pages from a design specification:** the command `generate_from_specification` (command line, MCP and the Plugins tab) turns a design specification, a list of motors with their tag, starter and power, into a whole project: cover sheet, supply page, the power and control pages of each motor under its own function, sized from its power by the motor starter templates, and the report pages. The project passes the checks.
- **Faster saves of project folders:** after a change to a device, only the files that hold the
  devices that changed are written and compared with the disk, no longer those of every device.
  A small change, such as one symbol moved, is saved faster too.
- **No lost change in a project folder:** a change to a symbol or another object that a second program had just
  moved to another page is now written to the files; it could be missing when the project was opened again.
- **KNX devices with channels:** a function template of a part can name its channel (`Channel A`); a function placed from it takes the name as its function text, also through *Apply designations* and in CSV files. One KNX actuator is one device: its overview with the bus connection on one page, each channel on the page of its circuit with cross references both ways, one line in the bill of materials (#748).
- **Generic KNX parts:** power supplies 320 / 640 / 1280 mA, line coupler, IP router and interface, USB interface, switch actuators with 4, 8, 12, 16 and 24 channels, dimmers, blind, heating and RGBW actuators and binary inputs (`GEN.KNX-…`), with one function template per channel.
- **KNX devices of manufacturers:** power supplies, couplers, IP routers and interfaces, switch, dimming, blind and heating actuators and binary inputs of ABB, Gira, Hager, Schneider Electric and Siemens in their catalogs, and the new catalogs `jung` and `theben`, from the public data sheets.
- **KNX bus check and report:** the check `knx` reports individual addresses (device property *Bus address*) that are none or given twice, lines without a KNX power supply or drawing more bus current than their supplies give, and lines of more than 64 devices; the report *KNX devices* lists the devices by line with their bus current; `list_knx_devices` and `number_knx_addresses` on the command line / MCP. KNX is a choice of the fieldbus property.
- **Compact interruption point:** *Interruption point, compact* (`intr_compact`), a short stem with a small filled arrow and its name beside the tip, behaves as the classic one in chains and cross references (#745).
- **Simulation with an external PLC:** the simulation can run with a PLC outside it instead of the program of the
  project. *Simulation control › PLC* chooses the built-in program or a PLC gateway of a plugin with its settings,
  in step with the simulation or on the PLC's own clock, and shows what the PLC does; the editor stays responsive
  while the PLC connects or answers slowly. Plugins declare gateways as programs that talk JSON lines
  (`plc_gateways`, `docs/plugins.md`); the example plugin `examples/plugins/plc_gateway_twincat` links TwinCAT 3
  over ADS. On the command line `simulate` takes `plc`, `plc_args`, `plc_mode` and `all_scenarios`, and
  `list_plc_backends` lists the PLCs; the MCP server starts a gateway only with `mcp --allow-plc`.
- **ABB catalog:** 5 more parts: the miniature circuit breakers S203M-C10 and S204L-C16 and the 4-pole switch-disconnector
  OT40F4N2 with the selector handle OHBS2AJ and the shaft OXS6X330.
- **Agent skill set:** `skill/` tells an AI agent how the files of a project folder are made (a context file per kind
  of file with its rules and commands) and the steps to follow when editing them by hand; `skill/scripts/validate.sh`
  and `validate.ps1` validate a project with the engine, and CI runs them on the demo and every example project.
  The tool `check` takes `fail_on` (`error` or `warning`) and then fails when such a message is open.
- **Texts changed at a symbol stay:** a property text changed at a symbol that uses a placement scheme (with `place_property`, or moved or formatted in the editor's text mode) is marked as user defined, and editing the scheme and placing it again keeps it. The new command `reset_placed_property` takes the scheme's text again. `get_page` shows which symbols and texts are user defined.
- **Bulk replace symbols:** a pane of its own (ribbon *Master data* › *Symbols*) lists the symbols placed in the project with their numbers of placements; for the one chosen it lists its placements by page to check or leave out (all, none, the current page only) and offers the symbols that fit them, and replaces the checked ones in one undo step, without selecting them on the pages. The command line and MCP list the placed symbols with `list_symbol_types`.
- **Cables to the door:** a cable to a device on the door runs along the door and over its hinge like the wires do, through the cable ducts there, instead of straight through the air of the cabinet. Control points on the door lead it, it can follow another route there or be followed, its sheath can be stripped on the door, and it counts in the fill of the cable ducts on the door. A cable that was led there by control points on the mounting plate, at the depth of the door, needs them on the door instead: it now goes a long way round otherwise.
- **Wires and cables laid by hand on the open door:** in the 3D view control points are set, added, dragged and removed on the open door as in the cabinet; until now wires to the door were led by commands only.
- **Control points on the door:** between two of them a route no longer runs back along the way it came. One in the slot of a cable duct on the door goes along when the device or the duct is moved, and a route that stops following another one keeps its way on the door.
- **Wires between two leaves of a double door:** they run over both hinges and through the cabinet; until now they ran along the door across the joint of the two leaves.
- **A long way round for the bends:** it is also told where every short way to a control point is too tight for the bend radius; until now the route went the long way without a word.
- **Servers behind a reverse proxy:** a client could avoid the slowdown of failed sign-ins
  by sending its own `CF-Connecting-IP` through a proxy of `trusted_proxies`. Both servers
  now read the client from one header, the last address of `X-Forwarded-For`, or from the one
  named by `--client-ip-header` (`client_ip_header`). A Cloudflare Tunnel directly in front
  of a server works as before; with another proxy between cloudflared and the server, set
  `client_ip_header = "CF-Connecting-IP"`.
- **The first control point keeps the way of a route:** a wire, cable or tube laid by the automatic routing no longer leaves its cable ducts, or runs across the devices on the door, when it gets its first control point in the views; only the place clicked changes.
- **Wires to the door stay in the cabinet when it closes:** the 3D view no longer draws them through the side of the enclosure at the hinge.
- **Servers keep secrets out of the log:** a mistake in the configuration file of the parts or project server is reported with its line, column and reason; the line itself, which could hold the access token, is no longer written to the log.
- **Faster connection lists on large projects:** the point-to-point connections of a potential that runs over thousands of pages (+24V, 0V) are found in linear time and share the wire list of their net, instead of copying it for each connection: about 60 times faster and 50 times less memory on a 1,000-page project.
- **Less computed again after an edit of a device:** a change of the description, the values or the parts of a device no longer collects the connections of the whole project again. Only a part that places the device elsewhere in the panel layout does so, for the pages on which the connections of the device start.
- **Cables whose cores go to several devices at one end:** once the cable is stripped there, each core runs to its own device; before, those to the second device were left out without a word. Not stripped, a message names the connection points of the cores that are not laid (#1564).
- **Cores in their own colours where they fan out:** the cores that part at the device of a cable that is not stripped are drawn in the 3D view in their colours, no longer in that of the cable (#1564).
- **CSV of archived part links:** the parts CSV keeps the `Links` column as before and adds an optional `Archive links` column (`address archive` pairs) so import and export keep `archive_url`. Older CSV files without that column still import, with no archived copy.
- **Devices in group files:** project folders and split projects keep the rows of the devices, terminal strips, plugs and PLC cards in group files of 16 by the ID of the device (`data/devices/0.16-31.json`) instead of one file per device, so a large project has far fewer files, renaming a device still changes one line of one file, and two branches that change different devices of one group file merge without a conflict. The first save of an older folder backs it up and writes the new files; folders written this way need this version or a later one.
- **Control points on the door:** a wire led through a control point on the door comes to its push button past the devices beside it, not through them.
- **Following on the door:** a wire between two devices on the door can go over to another wire, and leave it, at a place you choose (Follow from here, Follow up to here); it was refused before.
- **Control points a little off a line on the door:** where points set by hand on the door lie a few millimetres off a line, as where two cable ducts meet, the wire or cable no longer makes a small loop there: as in the cabinet, a stretch leans a little over an offset too small for two bends.
- **Control points on the door:** the front view of the mounting plate no longer shows the control points of a wire or cable that lie on the door, where a drag moved them by mistake. They are shown and moved on the open door in the 3D view.
- **Wires at the rear of door devices:** the wires and cables to push buttons, lamps and other devices on the door whose connection points are on the rear come to them from behind, with their ferrules in the terminals, instead of running through the housing of the device.
- **Operations in the dry run of a batch:** `batch` with `dry_run` also answers with the typed operations the batch would record as its undo step (`ops`, `op_count`). Beyond 1,000 changes or operations it answers with their counts only.
- **Duct covers in the context menu:** the context menu of a cable duct in the 3D view hides the covers of all cable ducts and shows them again (*Hide all duct covers*, *Show all duct covers*), so the wires in them are seen without going to *Open cable ducts* in the ribbon.
- **Fill cable ducts from the floor up:** with this setting of the routing rules (`fill_from_floor` of `routing_rules`, off by default) wires and cables laid by the routing lie on the floor of the cable duct in the 3D view, row on row, also where one lies in it alone; otherwise they lie at the height of the closed rim of its walls, as before. They rise over the rim only where they go through a wall of the duct.
- **Layers in the cable ducts:** *Layer in the cable duct* in the context menu of a wire, cable or tube puts it under or over all others or under the one clicked next. A duct with such a layer is filled from its floor up. Command `stack_route`; `show_route` and `list_routing` tell the `layer`.
- **DXF and DWG drawings on the open page:** *Insert › Graphics › DXF / DWG…* places a drawing like a picture: a dialog shows its size and takes the scale, the width or the height, the next click puts it on the page as editable graphics and texts on the layers of the drawing. It is not scaled down unasked.
- **AI agents on Windows:** the editor no longer closes the connection of an agent without an answer when its request arrives a moment after it connected, and an answered agent no longer waits until a plugin or another program the editor started meanwhile ends.
- **Editor MCP endpoint:** *New token* starts the endpoint again on the same port at once instead of failing with "Address already in use"; stopping the endpoint waits until its port is free. A start that failed is tried again after a new token, and changes an agent asked for with the old token are refused instead of waiting for the user.
- **Plugin events at an interval:** an external plugin can ask for its events at most once in a given time (`"interval"` of an `events` entry). Quick edits then come as one `events` request, in order, with the log number of each step and `since`, the last step it got before. A request the plugin fails is sent again with the next events, so none is lost.
- **Numbering schemes of the revision index:** the index of a new revision can follow a scheme of separators and one counter, numeric or counting through characters you give (with A, K and S: A, K, S, AA, AK …), with a minimum width and a filler. Schemes are library items; the Revisions pane chooses one and shows a preview, and an index typed off the sequence is warned about once and then continues the count. On the command line and MCP: `revision_index` and `set_revision_index_scheme`.
- **JSON Schemas of the project files:** `skill/schemas/` holds a JSON Schema (draft 2020-12) for each kind of file
  of a project folder or split project (manifest, index, page, graphics, each record field, each kind of library
  item), so an editor checks and completes a file edited by hand. The tool `file_schemas` writes them; their records
  are learnt from the demo and the example projects.
- **One power loss per device:** *Power loss* of a device now shows the value of its parts and can be set for the single device, e.g. for a power supply at half load. The climate calculation, the heat map, the temperature-rise verification and the IEC 61439-1 rule all use this value (#1473). A device placed several times in an enclosure counts once.
- **Rated current and power of a device:** the *Rated current* and *Rated power* set for a device now come before the data of its part in the electrical sizing, the load calculation, the short circuit calculation, the temperature rise, the KNX bus and the simulation; until now they were shown but not used. A value that is no number above 0 is reported by the check.
- **Protective devices without protection data:** the check *Short circuit and disconnection* reports a device drawn as a protective device none of whose parts is one with a rated current.
- **Windows zip:** the files of `OpenECraft-<version>-windows-x64-portable.zip` are stored with `/` in their paths, as the zip format asks, so ArtCraft Launcher and the unzip tools of every platform unpack it; the zip of 0.1.7 named them with `\`.
- **Follow another route on the door:** a wire or cable that follows another one on the door leaves its device up or down and joins the other one past the devices there, no longer straight through them, and stays with it in the cable duct: on the side it comes from as long as there is room, then on the other side. A cable keeps the distance it needs instead of one worked out from the number of wires, and a wire between two devices that come to the other one at the same place keeps its own way.
- **Path areas in the plot frame tab:** *Set one by one* turns the even columns and rows of a plot frame into path areas whose edges and sizes are edited in a table and drawn over the preview; *Even* goes back to the grid. Each change is one undo step.
- **Author in the project history:** every change kept in the history of a project folder names its author: the identity set in the editor (Settings › General), else the login name, or `--author` of a command line run. `project_history --author` lists the changes of one author. Changes kept before have none and still read.
- **History queries:** the command line and MCP tool `project_history` lists the operations
  kept in the history of a project folder in the order they were made, with time, client,
  session, front end and command, filtered by object, client, session, front end, command
  and time; the editor's MCP endpoint offers it too. Segments of the history that are
  missing, were changed or cannot be read are named in its answer, and `check` of a project
  folder warns of them.
- **Finnish translations (100% coverage):** completed all remaining Finnish catalog entries across all 8 areas (`cli`, `common`, `core`, `editor`, `parts`, `plugins`, `ui`, `website`) and all 352 built-in symbols; standardized grounded socket labels (*Maadoitettu pistorasia*), single-line symbol suffixes (*yksiviivakaavio*), and solar PV string terminology (*paneeliketju*).
- **Changes kept when another program changes the same file:** when a git pull, a text editor
  or another program changed a file of the open project folder, the editor reads the project
  again and makes your changes since the last write on it again, instead of leaving them out
  of the file. Your steps can still be undone. Where both changed the same value, the
  conflicts of the operation journal ask which one wins, at the next opening too when you
  close the project first. While such a file cannot be read, your changes stay in the
  operation journal and are written once it can.
- **An MCP server hosts its project folder:** an MCP server (`openecraft-cli mcp`) that
  opens a project folder no other program has open keeps an operation journal of its own,
  as the editor does: every change of the agent is safe at once, and the files are written
  after a short pause, when another program asks and when the server ends. Between the
  tool calls it answers the other programs: a command line run or a second MCP server
  joins it, an editor that opens the folder shows the agent's changes at once, and the
  pre-commit hook's `fold_journal` reaches it. When the server ends or is killed, the
  editor takes over the folder without losing a change.
  The tools that read the files of the folder from the disk (`show_file`, `check_files`,
  `find_device`, `fmt`, `copy_project`, `convert_project`, `reorganize_project`) find
  every change of the agent in them, and files another program changed meanwhile are
  read again with a warning, with the changes of the agent made on them again; where both
  changed one value, the other program's stays.
  Each change of the agent is on the disk before the tool answers, and an `open_project`
  or a `save_project` elsewhere that fails no longer lets go of the folder.
  A change that needs the newest file format waits in the journal until `save_project`
  with `upgrade` writes it, which keeps the original beside the folder.
  `save_project` onto a project folder another program has open is refused.
  While its tools work on a branch the server lets go of the folder, and hosts or joins it again afterwards.
- **Conflicts of the operation journal decided per property:** when opening a project folder
  replays changes of its operation journal over files that changed meanwhile (a git pull,
  another program) and both changed the same property, the editor lists each conflict by
  object and property with the files' value and the journal's. Per row you keep the files'
  value or take the journal's (All, None); *Apply* takes the chosen ones as one step that can
  be undone, *Later* leaves them for *File › Project information › Conflicts of the operation
  journal*. Rows whose object is gone show why the journal's value cannot be taken. The
  command line and the MCP server list them with `replay_conflicts` and take the picked ones
  with `take_replayed`; `open_project` counts them.
  Several changes of the journal to one property are one row with the last value, and rows
  of one object can be taken together. What the journal changed beside the conflicting
  property of an object is taken over without asking.
  The rows follow undo, redo and the language while the dialog is open, a row that cannot
  take the journal's value shows its whole value on hover beside the reason, and *Later*
  says that the conflicts wait only while the project stays open.
- **Project folders on a network share:** the first editor that opens a project folder on a
  network share (a `\\server\share` path, a mapped drive or a network mount on Linux) hosts it,
  and the editors that open it next join it over the network instead of writing its files beside
  it. OpenECraft 0.1.7 and earlier take no part in this: they neither join nor notice the host and
  write their own files beside it, so nobody may have the folder open with them meanwhile. The
  connections use the Noise Protocol Framework, a published design. Each connection is encrypted with keys of its own (forward secrecy), and each computer
  proves a key of its user kept on that computer, never on the share. Whoever may read the share
  may ask to join; the hosting editor asks its user "A computer asks to join … as editor" with a code
  shown on both screens (comparing it is optional): an editor each time it joins, a
  reader once per project, the same user on the same computer never. Both sides remember the computers they met
  and warn when a known name comes with another key, or a known key with another name (Collaboration > Known computers removes
  them, and ends the editing of a computer let in before). Only an editor that can also write to the folder may change the project, the others
  follow it. The user of an MCP server that hosts a folder lets computers in with
  `openecraft-cli share_approve`; an agent may do it only with the setting
  `OPENECRAFT_AGENTS_APPROVE_JOINS=true`. Every
  change is on the share before the others see it. When the hosting editor closes, another takes
  over at once; when its computer stops answering, the next one takes over after two minutes. An
  editor that wakes up after that writes nothing more: it follows the new host and sends it the
  changes it made meanwhile, and so do the editors that followed it. A program that opens the
  folder as one on its own computer joins the host on the share instead of writing beside it. An
  editor that can neither host the folder nor reach its host (the share fails for a moment)
  writes nothing to it, says so and tries again every two seconds.
- **Command line beside the editor:** a run of the command line or the MCP server that
  opens a project folder the editor has open joins the editor instead of writing the
  files: the editor writes its changes into the files first, and every change of the run
  appears in the editor at once, in its undo history and its operation journal. A change
  the editor made meanwhile to the same value refuses the run's change. The editor answers
  also while minimised and for projects in windows of their own; a run whose editor closed
  writes the files alone, and joins the editor that opens the folder again.
- **Pre-commit hook:** `openecraft-cli fold_journal` asks the editor to write its
  operation journal into the files and fails while changes of the journal are not in
  them, so a commit of git waits for them.
- The editor writes its operation journal into the files when its window loses the focus.
- **Second editor on a project folder:** an editor that opens a project folder another
  editor has open joins it instead of keeping an operation journal of its own: its changes
  go to the first editor, and the first editor's changes appear in it. When the first
  editor closes or ends, the second takes over the folder: it replays what the journal of
  the first holds and keeps the changes the first never confirmed.
- A run of the command line whose editor was ended before it wrote its journal into the
  files replays what the journal holds before it writes the files alone.
- A project folder still being read for one window is not opened in a second window
  either, and Save as refuses it, as for a folder that is open.
  A second editor closed after the first ended hands its last changes on or writes them itself.
- **No wires where a jumper is:** terminals joined by a plug-in jumper, a saddle jumper, a busbar or the mounting rail count as connected when the wires of a project are made. A line drawn between two of them is listed as that jumper, without colour, cross-section, length, wire marker and ferrules, and a chain of devices takes no second wire to them. Wire jumpers and cable cores stay wires.
- **Follow the master library:** `set_library_follow` with `apply` lets a project take the items newer in its master library without asking, as one undo step, when it is opened in the editor and on *Synchronize library…*; new items, items changed on both sides, newer project copies and pinned items are still only offered. `offer` (the default) keeps today's dialog.
- **Page templates of a standard and the file format:** a project whose newer data (connection numbers on points, further placements, regions, symbols with inputs) is only in an item of a standards library, or in the device data of a page template, is now written in the file format that holds it. Before, an older version opened such a file and lost that data on a save.
- **Imports by name keep newer library items:** in a project folder, importing a form library
  (a file or the company forms of the parts server) or a property library leaves out a title
  block, report scheme, report definition, plot frame, property or function definition,
  property scheme or replacement table whose content is an earlier revision of the project's item, and names it
  (the editor's message, `older` in the answer of `parts_company_forms` and
  `import_property_library`); newer and new items are taken as before.
- **Master library updates with a diff:** a project names the master library of its company (`set_library_master`); the editor compares the project with it when the project is opened and on *Synchronize library…*, opens the dialog when the master has newer items, and shows the fields each item changes beside the project's values before anything is taken. `sync_library` takes the master library when no source is named.
- **Check library files on request:** *Master data › Check library files* reads every library file of a project folder and applies those another program changed as one undo step, also a change the look every 2 seconds missed. The tool `apply_library_files` does the same from the command line and MCP, and the editor's MCP endpoint offers it too.
- **Cable cores follow the wires:** the core a wire is assigned to (by a cable definition line, the cables pane, the tables, an import or a macro) now also records the connection on the core of the cable, in the same undo step; projects saved before get these records when they are opened.
- **Cable cores of connections from the cable:** the cable and core a connection runs on now come from the core of the cable that carries it, so a core assigned to a connection by `assign_core` shows in the connection list, the reports and the exports even when no wire names it.
- **Cable cores in the wires check, pin-outs and the connection table:** the wires check, the pin-outs of plugs, the flat cable check of connectors, the connection table and the core count of the cables pane read the core a connection runs on from the core of the cable that carries it (where the connections that share a wire run on one core). A core assigned by `assign_core` is no longer reported as a wire without core designation, a pin-out shows the core of a connection whose wire at the pin is a plain wire to the cable, and editing the cable or core of such a connection in the connection table changes it.
- **Cable cores in cross selection, wire sizing and `get_page`:** cross selection between the pages and the panel layout, the sizing of the wires behind protective devices and the wires of `get_page` read the cable and core of a wire from the core row of the cable that carries its connection. A wire whose connection `assign_core` put on a core is selected with its cable, keeps the cross-section of its cable, and `get_page` shows its cable and core.
- **Cable cores assigned in the core rows show everywhere:** a connection that a core row of a cable carries is a core of that cable also where its wires name none: it is never taken for a jumper, it takes the colour its core names (BN, GNYE, …) and the cross-section of the cable, parallel cores between the same two connection points are found from their rows, and a wire that names the cable shows the core its row gives it (#1187).
- **Cable shields as shield rows:** whether a cable is shielded and at which ends its shield is connected is now its shield row over all cores; `add_shield` takes the extent `none` for a cable without a shield whatever its type names, and `list_cable_cores` lists the ends of each shield. Projects saved before keep their shields: opening one moves them onto the rows (#1187).
- **Conduits, pipes, hoses and busbars as lines:** a cable can be a conduit, pipe line, hose line or busbar (`media` of `add_cable` and `set_cable`). The cores of a pipe or hose line carry hoses (`assign_core` with the `key` of `list_hoses`), and such a hose takes the line's tag as its hose number in the hose list, reports and 3D routing; the Cables pane offers these hoses to its cores; the check `cable_cores` reports a core on a connection of the other medium.
- **Harnesses own their lines:** a harness keeps the lines it owns and its single wires instead of pairs of connection point texts (D-AG26). A connection that a core carries goes to a harness with its whole line, `set_harness_line` makes a line a member (and `list_harnesses` lists them), and an older file's harness connections become members when it is opened or taken over from another project. Cut and paste, macro updates and working copies keep the members, and the connections of a deleted cable stay in the harness as single wires.
- **Generating and selecting cables:** `generate_lines` makes cables for the connections that have none (one per pair of devices in different locations, or for the connections given, one core per connection, with a dry run), `select_line` picks the part of a cable from a preselection list with enough cores for its connections and spares, and `unused_cores` lists the free cores of a cable. A core takes its own colour and cross-section (`set_core_values`), which its connection reads where its wires set none, and the check `core_count_mismatch` reports a cable whose cores differ from its part (#1187).
- **Cores and shields in the Cables pane:** each core of a cable shows its spare mark and the connection it carries, both to change there (the connection of a core that wires of the drawing name is changed at the wires), and each cable lists its shields, to add over all cores or external and to remove; every change is one undo step (#1187).
- **Translators of plugins:** a plugin can offer a machine translation of the project
  texts (`reg.translator`, or `translators` and the request `translate` of an external
  plugin). The command `machine_translate` and the *Machine translation* button of the
  Languages pane send it the lines without a translation into a language and fill its
  answers in one undo step, marked as machine-made for review. Only the lines leave the
  computer, and only on that command or click.
- **Translations suggested while typing:** the function text, the page description and the free texts offer the lines of the project and system dictionaries that match what is typed, with their translations. Choosing one sets the text and copies the translations the project lacks into its dictionary, in one undo step. The command `suggest_translations` gives the same list to the command line and MCP agents. Only the dictionaries are read: nothing leaves the computer while typing (roadmap 4.13).
- **New project name in the project folder:** renaming a project whose folder is saved on every change now also changes the name in its `.oecproj` file; until now it kept the old name until the whole project was saved.
- **Lay routes by hand:** *Layout space › Routing › Route by hand* leads a wire, cable, hose or pipe over the surfaces clicked, in the front view and in the 3D view. Its control points lie on the faces of the enclosure, on mounting planes, on the floor of a cable duct or in the slots of its walls and go along with them; the 3D view draws the route where they lie, and the routes laid by the program make way for it; between two of them the route has two bends at most or, *Slanted*, runs straight at any angle. The arrow keys move the control point selected in the plane of its face, rays along the axes catch the pointer, and all of them snap to one grid for all routes (*Routing rules › Control point grid*, 2 mm). Where a stretch finds no way, the automatic routing lays that stretch only and the routing says so.
- **Follow a route:** a wire, cable, hose or pipe is laid beside another one and goes along when that one changes; when that one is deleted, the first route that followed it takes over its control points. *Route automatically* takes a route back to the automatic routing. Commands `show_route`, `lay_route`, `follow_route` and `set_route_slant`, `face` and `duct` of `add_control_point` and `move_control_point`, and `slant` of `add_control_point`.
- **Cable cores and wires laid in 3D end in their terminals:** in the 3D view the ferrules of cable cores and of wires led directly through the space or by hand go into the openings of the connection points, as those of the wires in the cable ducts did already; they ended before them. All of them go in as far as the metal sleeve of their ferrule or their stripped conductor is long, not always 8 mm.
- **Manufacturer prefixes:** the parts documentation lists the manufacturer codes and aliases, how a part number uses `<prefix>.<rest>`, and how to claim a prefix for a new manufacturer. An EPLAN Data Portal code is a useful reference; an acquired brand is named `<Brand> by <Parent>`, and a brand still sold under its own name keeps its own prefix.
- **Round faces of some STEP models the right way round:** STEP files that place their parts as mapped items, or that hold entities the first of the two STEP readers does not know, get their cylinders and cones facing outwards, and more of their faces (trimmed surfaces, whole circles, closed B-splines) are read.
- **Faster edits of the wiring in large projects with a panel layout:** moving a symbol off its wires, or changing a cable or a terminal strip, only connects and wires again what the edit reaches: about 2 seconds instead of up to half a minute on a project of 2,000 pages and 170 full enclosures. Opening such a project is faster too.
- **Faster edits in large projects with a panel layout:** a change of the description or the parts of a device, the length of a cable or the project data no longer wires and weighs every enclosure again, only what reads it: seconds instead of about a minute on a project of 2,000 pages and 127 full enclosures.
- **Part number consistency:** the quality gate of the shared catalogs requires an order number and a type number, a manufacturer prefix that is the known code, and a part number made of that prefix, a dot and the order number. Every manufacturer has a unique order number, the ordering code, so the part number is always that prefix, a dot and the order number. Some manufacturers, such as Phoenix Contact, WAGO and Balluff, also provide a separate type number, the descriptive product designation, which often encodes product characteristics and can become very long, though not always. When a manufacturer has only one identifier, the type number duplicates the order number. Parts of one's own may stay incomplete: the gate warns and the part can still be entered and saved. The bundled Schneider Electric catalog uses the prefix `SE`. The Victron Energy and Weidmüller catalogs use the manufacturers' order numbers.
- **Archived copies of part links:** a link of a part or a catalog may keep an optional `archive_url` (an http or https snapshot, for example a Wayback Machine page) beside `url`, so a catalog can still point to a datasheet after the manufacturer's address breaks. Existing catalog files stay readable; `check_parts` refuses an archive address that is not a web address.
- **The parts database as parts folders:** the editor keeps its parts database as a parts folder, one file per part with its picture and 3D model beside it, instead of one value in its store; the first start moves the database there and checks every part. *Settings › Parts database* (also *Parts folders…* on the ribbon) lists the folders, one active; a git checkout or a share can be added and switched to, and *Reset parts database…* starts a new empty folder and keeps the old one (#1071).
- **Parts read when they are used:** the editor opens its parts folder from the folder's search index and reads a part file only when the part is shown, edited or used, so a large parts database opens quickly and takes less memory; deleting the index rebuilds it. A save compares and writes only the parts read since the last one (#1185, #1071).
- **Faster edits in large projects with cabinets and cables:** placing, deleting, moving or renaming a symbol beside the cables no longer searches the cable glands of the whole project.
- **Less work per edit in large projects:** placing, deleting or renaming a symbol on a page no longer goes through the devices of the whole project to keep their ids.
- **PLC stations and bus systems keep their IDs:** a project folder merged from two branches no longer gives a new object the ID of a PLC station or bus system. A PLC card or station whose station or bus system was deleted now says so instead of showing a hidden number, and a project whose baseline or revision holds PLC stations is saved in the newest format, which 0.1.7 does not open.
- **Replace all symbols of a type:** the Replace symbol picker has a button that replaces every placement of the selected symbol type in the project with the chosen symbol as one undo step; the button shows how many there are, and placements on released pages and pages locked by other users stay as they are. The command line and MCP do the same with `replace_symbol_for_all`.
- **Routes laid by hand stay in their cable ducts:** a wire that follows another one joins it in the duct instead of running close beside the duct, and goes with it on a longer way laid by hand too. A wire to a control point in the middle of a duct runs in the duct up to that point, not beside it. Between the end of its sheath and its slot a core no longer leaves the duct through the opposite wall.
- **Bend radius kept when a device is moved:** the slot that goes along with the device is the one beside its terminal, no longer one so far off that the core has to bend tighter.
- **Long ways round are told:** a stretch laid by hand that goes a long way round, because its bends have no room on the short one, is named in a message. Where the automatic routing would lay a stretch back through the device it comes from, the route is bent tighter instead, with the known message.
- **Fewer false warnings for hoses:** a hose that runs straight on out of its nozzle to the first bend is no longer reported with *bends closer than the bend radius* where it has room for that bend.
- **Sheath ends inside the cabinet:** a place in front of the closed door is refused for the end of the sheath of a cable; the cable was led out through the door or not at all. `strip_cable`, `show_route` and the other commands that lay a route give the reason in `problem` when it has no way.
- **Cores run on the way their cable comes:** where the sheath of a cable is stripped the cores leave its end in the direction the cable runs in there and bend with their radius behind it; they went off at any angle, often square to the cable or back beside it. Cores with little room to their terminal are bent tighter before they are led a long way round, and they are laid again when the way of their cable changes.
- **Wires laid by hand, corrected:** the same points give a wire the same length whatever its way was before (`lay_route` took the height of a point in the slot of a cable duct from the way as it was); a wire goes straight through the duct to a slot close to its terminal instead of out through the wall; a long wire makes no way past its terminal and back, it is bent tighter there with the known message; and every core of a cable bends into its terminal with its radius in the 3D view.
- **Property values in the file schemas:** the schema of the property rows names every property by its ID with its
  key, type, choices and unit, so an editor completes and checks a value written by hand. `file_schemas --project`
  writes the schemas of a project with its own property definitions into its `.cache/schemas/`, and a
  `.vscode/settings.json` that gives each file its schema if the folder has none.
- **Files checked against their schemas:** `check_files` matches every file of a project folder or split project against the JSON Schema of its kind and names a property value of no known form, a library file without its keys and, in a project that does not open, a value of the wrong type, each with its file, line and place in the file (`schema`). The validation scripts of the agent skill set check this too.
- **Schneider Electric catalog:** 17 more parts: Acti9 miniature circuit breakers iC60N and iC60H (2, 3 and 4 poles)
  with the auxiliary contact iOF, the RCBOs iCV40a and iCV40N, the residual current circuit breaker Resi9 type F-SI, the
  contactor TeSys K LP1K09004BD with its auxiliary contact block, a CEE wall socket and the modular socket iPC.
- **Project server keeps a copy before an upgrade:** before the server saves a project of an older file format in the current one for the first time, it keeps the project as it was in `.backups/<name>/format<N>/` of its data directory; when that copy cannot be made, the save is refused and the project stays unchanged. Deleting a project deletes its copies too. `docs/project-server.md` says how to restore one.
- **Clearer question before an upgrade:** the editor and the command line now also say that older versions of OpenECraft, also those of colleagues, cannot open the upgraded project.
- **Fluid groups and links, PLC stations, solar arrays, earth electrodes, copper bar joints and simulations name
  their devices by hidden id:** the tag and members of a fluid group, the electrical devices linked to a fluid
  device, the head of a PLC station, the generator, earthing busbar, junction box and inverters of a solar array,
  the busbar of an earth electrode, the joints of a copper bar and the devices of the motions and scenario steps
  of the simulation now follow the device, so a renamed device shows its new tag there without a text edit.
  A tag that names no device (a bar's name at a joint, for instance) stays as typed. Files and exchange formats
  are unchanged; the project check and repair cover these lists too.
- **Bus connections, field cable routes and cable accessories name their cable by hidden id:** the cable of a
  PLC bus connection, of a route definition and of an accessory of the field wiring now follows the cable, so a
  renamed cable shows its new tag there without a text edit, also after undo and redo. A tag that names
  no cable stays as typed. Files and exchange formats are unchanged; the project check and repair of cable
  references cover these too. Property values that hold a tag (material owner, driven by, cable source and
  target, further designations) stay free text and are renamed with their device as before.
- **Take-over from another project keeps devices and cables by tag:** an enclosure, a harness or the PLC
  hardware taken over in the project comparison names the devices and bus cables of its tags here, not those
  that had the same hidden id in the other project.
- **Wiring marks, wire terminations, connection sources and routes name their devices by hidden id:** the
  connection points (`-K1:13`) of a wiring mark, of a chosen termination and of an exchanged connection, the ends
  of a frozen route, of the control points and of the laying of a wire or tube, and the fluid device a link
  starts at now follow the device, and the key of a cable route follows its cable. A renamed device or cable
  shows its new tag there without a text edit, also after undo and redo; the pin stays as typed. Files and
  exchange formats are unchanged; the project check and repair cover these too.
- **PCT loops, safety functions, change requests and inspection records name their devices by hidden id:**
  the further devices of a loop, the devices of both channels of a safety subsystem, the affected devices
  of a change request and the circuit and source of an inspection record now follow the device, so a renamed
  device shows its new tag there without a text edit, and a tag entered there that names a device joins it.
  Files and exchange formats are unchanged.
- **Project check and repair for these lists:** the check warns when one shows a tag other than the name of
  its device, and the repair binds it to the device of its tag.
- **Siemens catalog:** 13 more parts: digital modules, interface module and BaseUnits of the ET 200SP, two ET 200eco PN
  modules, the S7-1200 module SM 1223 and the three-phase busbar of the SIRIUS 3RM1 with its infeed terminal. Parts
  can also be filed as "Digital input/output module".
- **Slash in part numbers:** a manufacturer part number may hold a `/` (`TB.LNPG/M63`, `WAGO.750-306/000-005`). The number stays as given; the part file writes the `/` as `%2F`. A `\`, a leading or trailing `/`, `//` and a path segment `.` or `..` are refused, and two numbers that would share a file are reported.
- **Slots go along with the device:** the slot of a cable duct a route laid by hand enters next to its device moves along when the device is moved along the duct, by dragging, by its position, by aligning and by command (#1564).
- **Snap Store:** OpenECraft installs from the Snap Store with `sudo snap install openecraft` and updates itself from there; every new release is uploaded to it.
- **Structure identifiers:** an identifier that starts with `~` is refused where it is typed, as a reserved character: the mark names a device by its ID in the files of the coming format, so no identifier may be read as one.
- **File format 2026.12.27:** a project file, a project folder and an archive name the device or cable of a symbol, wire, connection or cable definition, enclosure, panel item, harness end, cable accessory and side table by its ID (`{"id": 17}`, a connection point `{"id": 17, "pin": "A1"}`). Every project is written in this format; a project of an older format is converted when it is opened and its original kept beside it as before. Clipboard, macros, templates, revision snapshots and what plugins get keep the tags as text. Earlier versions refuse the new files.
- **Device tables by ID:** project folders, split projects and project files key the rows of the device, terminal strip, plug and PLC card tables, the layings of cable, wire and tube routes and the fluid links by the IDs of their devices and cables (`~17`, `~17:A1|~23:B2`), so renaming a device changes only its name row. A folder of the layout before is read as it is and gets the new layout (split layout 9, folder layout 26) with its first save; before that save a new version of the app backs the folder up as it was (`backup.oecz` in the folder, kept seven days), and a save stopped halfway is finished when the folder is opened again. Folders written this way need this version or a later one. A project server waits with the first save that upgrades a project of an older format until no other session has it open.
- **Wires reach the terminals of every strip:** a terminal strip whose parts list starts with an end bracket, an end plate or another part without functions is placed and wired as a strip again: with the size of its terminals and a connection point per terminal, instead of as the bracket with the terminals stacked in front of it and every wire ending in the middle of the strip. A terminal on an upper level of a multi-level block with a designation of its own is wired to the points of its block, as one with the designation of the block (`3@2`) was.
- **Wires between terminals of one strip are wired:** a wire jumper, or a line between two terminals of one strip without a jumper, is in the wiring checklist and the panel wiring report with its length, as a link of the strip that is not laid through the ducts. Plug-in and saddle jumpers still take no wire.
- **Cores of a cable stripped on the door:** where the sheath of a cable ends in a cable duct on the door, its cores run on in the duct and leave it through the slots beside their device, instead of through its cover. A control point on the door leads such a core now too.
- **Symbol editor multi-select:** drag a window on empty canvas to select the pins and graphics it encloses (from right to left, those it touches); Ctrl or Shift click adds or removes one element. A drag moves the whole selection and Delete removes it.
- **Symbol editor menu:** right-click on the selection (or an element) for copy, paste, delete, align left/right/top/bottom and distribute horizontally/vertically. Ctrl+C, Ctrl+X and Ctrl+V copy, cut and paste, also into another symbol; pasted connection points get free designations.
- **Terminals entered at an angle:** a connection point of a part may be turned from its direction in the front view and tilted to the front (columns *Turned* and *Tilted* of the part editor, two more fields of the CSV column `Connection points`); wires leave it that way in the 3D view, in the cable ducts, through the space and on the door, where they run straight out of a terminal that opens along the door.
- **Ferrules that fit their terminal:** a connection point tells how deep its opening is (*Opening*; 8 mm where the part does not tell it), and a wire end gets the longest standard ferrule that goes in, in the bill of materials too; the catalog has the other standard lengths (`GEN.FER-1.5-10`). In the 3D view a longer one looks out of the opening; a right click on a ferrule chooses another length or shortens it, the properties of the wire as well. Command `set_ferrule_length`.
- **Wires to the door laid by hand:** control points on the door lead the wire of a device there along it, those in the cabinet through the cabinet (`face`: `door` in `lay_route` and `add_control_point`); between them it runs in a loop round the hinge that turns with the door in the 3D view, and its length follows from the way round the hinge instead of a fixed 150 mm. *Work out the loop at the door hinge* in the routing rules (`hinge_loop`, off by default) does the same for all wires to the door.
- **Follow a route on a part of its way:** *Follow from here* and *Follow up to here* in the context menu let a wire, cable, hose or pipe run beside another one between two places that can be moved, with control points of its own before and after; `from` and `to` of `follow_route`, which keeps the control points before and after them. Wires to the door can follow each other, along the door and in the cabinet.
- **Lay by hand what the automatic routing cannot:** a wire, cable or tube without an automatic way takes control points too; with too little room, or only a long way round, it is laid with a smaller bend radius and a message says so. A stretch no longer takes a long way round without a word, a route that follows another one joins it in the next cable duct they share, and the commands name wires by either end or their number, refuse a point beyond the end of a cable duct and tell where a route passes in front of a device.
- **Strip a cable:** *Strip the sheath from here* in the context menu of a cable ends its sheath there, and its cores run on one by one to their connection points, through the slots of a cable duct the cable is too thick for. The cores run the short way, are drawn in their colours and can be laid by hand; the length stripped follows from the longest core with its reserve, in whole centimetres, and belongs to the length of the cable. A message names cables thicker than a slot they run through. Command `strip_cable`.
- **Apply to selection in text mode:** the format bar gives every selected object with the same symbol the places and settings of all texts of the object selected first; places go along with a turned symbol, objects with another symbol stay as they are. A symbol with nothing set takes the others back to their defaults. Command line and MCP: `copy_text_settings`.
- **All texts at once in text mode:** *Select all* (Ctrl + A) gives every text of the symbols and wires shown a handle, so that they move, turn and are formatted together; the first text of the object selected first is the one that lands on the grid, wherever the group is taken hold of.
- **Undo across sessions:** a project folder opened again, or taken over after the program that had it open ended, undoes the last changes of this computer made before, newest first, from the history and the operation journal of the folder. An undo over a property another user changed since is refused, and the notice names that user and the time of the change. A step the files no longer hold is refused with its own notice and dropped from the undo list.
- **Log of the servers:** the parts server and the project server write the user name of a failed sign-in with line breaks and other control characters escaped and at most 100 characters long, so nobody can forge lines of the log with it; the parts server refuses uploads whose file name contains control characters.
- **Texts of the symbol graphics in text mode:** the number and strip tag of a terminal, the label of a lamp or a potential and the other texts a symbol writes from its device are moved, turned and formatted at one placed symbol like every other text. The symbol gives the usual place and look; only what is changed is kept as user defined at that symbol; *Reset* takes it out again, and what was set back by hand is dropped when text mode is left. `list_text_fields`, `move_text`, `format_text` and `reset_text` know them as `symbol:<n>`.
- **Views at scale:** renaming a property rewrites the formats of the project's views that read it, as it does for report definitions. A view whose formats read only the device itself evaluates, after an edit, only the devices of the pages that changed instead of all of them, and the formats of a view find the symbols and parts of a device without a walk through all pages (#1043).
- **Messages and Review panes from views:** the Messages pane lists the messages of the view `messages`, grouped by the category of their check and found by the text typed, made again only when the messages, the project or the language change instead of on every frame; the list of comments of the Review pane comes from the view `comments`. Both views are listed by `list_views` and run by `run_view` (roots `issue` and `comment`, objects `issue:<key>` and `comment:<id>`).
- **PLC, terminal strips, plugs and unplaced functions as views:** `list_views` and `run_view` offer the views `plc`, `terminal_strips`, `plugs` and `unplaced`, which the PLC, the Strips / plugs and the Unplaced pane show: the channels, terminals and pins of the project with the free channels, spare terminals and unused pins, and what no symbol stands for yet. The three panes no longer read the whole project on every frame.
- **Less memory for large 3D panel layouts (roadmap 1.18):** the 3D view of a layout with
  thousands of devices and wires holds its scene in less than half the memory and no longer
  keeps the old scene while it builds a new one, which could run out of memory. Clicking a
  wire, cable or tube near the pointer is found faster, and selecting a PV array or a roof
  colours it at once instead of rebuilding the view.
- **Selecting in large 3D panel layouts (roadmap 1.18):** clicking a device in the 3D view
  of a large layout highlights it at once instead of rebuilding the whole view, which took
  seconds with thousands of devices. On graphics cards that
  support instances (OpenGL 3.3, WebGL 2), devices of the same model are sent once and drawn
  many times, which needs less memory for large layouts.
- **Faster 3D view of large panel layouts (roadmap 1.18):** a layout of thousands of
  devices opens in the 3D view in a third of the time, clicking a device finds it in well
  under a millisecond, zooming at the pointer no longer stalls, and the branch points of
  the bundles are drawn only where they can be told apart, so orbiting stays smooth.
- **Selecting wires in large 3D panel layouts (roadmap 1.18):** clicking a wire, cable, tube
  or earthing line in the 3D view highlights it at once instead of rebuilding the whole view,
  which took seconds and much memory with thousands of devices and wires. A wire that is
  shown only while it is selected (a link on one device, a core of a cable) still rebuilds.
- **Visio import draws arcs and Bezier curves:** `ArcTo`, `EllipticalArcTo`, `RelEllipticalArcTo`, `RelCubBezTo`, `RelQuadBezTo` and `PolylineTo` geometry rows are tessellated into smooth polylines instead of straight chords.
- **Visio `.vsdx` export writes shared masters and native Bézier curves:** repeated symbols are exported once into `visio/masters/` and referenced via `Master="..."` (keeping per-instance texts in each placed group), and spline curves are exported as native `RelCubBezTo` rows.
- **Visio import reads masters (stencils):** shapes placed from a master in `.vsdx` (`visio/masters/`) and `.vdx` (`<Masters>`) inherit their geometry, styling, default text and group sub-shapes (including `MasterShape` overrides and instance resizing), and mirrored shapes (`FlipX`, `FlipY`) are drawn mirrored; only shapes whose master is missing from the file are reported in the import notes.
- **Microsoft Visio export and import:** *File › Export* and the command line write selected pages as a multi-page `.vsdx` drawing (`vsdx`, with grouped symbols or `--explode`, colour/grey/bw output and revision marks); *File › Import* opens `.vsdx` and `.vdx` Visio drawings as schematic pages (`visio`).
- **Weidmüller catalog:** 8 more parts: the A-Series push-in terminals A2C 6, A2C 6 PE, double-tier A2T 2.5, A4C 2.5
  with its end plate and supply terminal ALO 6, the fuse terminal WSI 4 and the 10-pole cross-connector ZQV 2.5N/10.

## [0.1.7] - 2026-12-20

- **Downloads for app launchers:** every release also has a portable ZIP of the Windows programs (`OpenECraft-<version>-windows-x64-portable.zip`, no setup: unpack and start `openecraft.exe`) and the macOS disk image and the AppImage under a second name (`OpenECraft-<version>-macos-universal.dmg`, `OpenECraft-<version>-linux-x86_64.AppImage`), so that launchers such as ArtCraft Launcher find them. The existing file names stay.
- **Interruption point references:** every page named in the cross reference of a multiple interruption point is now a link of its own, so a double click (or Ctrl+click) on each reference leads to that page instead of always to the first one.
- **Reset an overfilled parts database:** parts management can now reset the parts database to the example catalog (Extras › Reset parts database…, with confirmation), and parts can be checked in the tree — or all shown parts checked at once — and deleted together, so a huge import can be undone without deleting part by part.
- **Levels of terminals with the same number (#1047):** two or more terminals of a strip
  placed with the same number, such as `-X1:1` drawn three times for a three-level block,
  now take the level set in the terminal strip window or in *Terminal level* each on its
  own, so they become the levels of one block one by one. Before, the level went to the
  number in the strip and moved every terminal of that number. A further placement of a
  terminal still follows it, and a number that has its level from the strip keeps it
  there until it is set back to 1.
- **Codex changes the project again:** the assistant with Codex (ChatGPT subscription) no longer
  fails every change with "MCP tool call requires approval, but approval policy is never"; the
  editor asks about the change as with the other programs, and Codex waits as long as the editor
  does for the answer (#1050).
- **Bug reports name the assistant:** the technical details of a bug report list the AI provider,
  the version of its program, the mode, the approval settings and the last error of the chat
  (#1114).
- **Smaller PDF exports:** the drawing of every page is compressed, so a project with
  3D panel views or mounting pages exports to a PDF of a fraction of its former size.
- **Density:** Settings › Appearance chooses how much room rows and buttons get: compact (the desktop as before), comfortable or touch. Touch is the tablet mode; the Tablet mode button switches between it and compact, and a tablet mode chosen before stays on as touch.
- **Density everywhere:** the comfortable and touch densities also enlarge File's entries and recent projects, the ribbon, the pages of Settings, cards, toolbars and the fields of the cable, harness and template tables; touch has the sizes of the wiring and mounting workbench.
- **State colours readable in both designs:** the states of the review, request, revision, compare, import, integration, process, single-line, preplanning, field and parts manager panes take their colours from the shared design (new colours for work in progress, changes and neutral states), so they keep enough contrast in the light design too.
- **Table headers:** the tables of cables, hoses, fluid groups, electro-fluid devices, PCT loops and lighting results have one header row on the header tone, as high as a row of the chosen density.
- **Potential through poles with any designations:** the wire after a circuit breaker, fuse, main switch or main contacts stays L1 also when the connection points are called L1 / T1 or 1/L1 / 2/T1 (so far only 1 / 2 and N / N'; the NFPA main contacts now pass it too). The pole pairs come from the function definition (*Current passes through*), which a project definition can set for a symbol with other names; the check reports a protective device whose definition has no pair that fits, instead of silently taking the project default. The connection list shows the potential passed on, as the page does.
- **Wire colours in the lists:** the connection list, the wire list, the reports and the pin-out of a connector now show a cable core in the colour and cross-section the page and the properties show (the colour of its core, the cross-section of its cable, else the potential or the project default); before, they showed nothing for it. A colour set on a core also wins in the pin-out, and a core named with a colour code of the project takes that colour on the page too.
- **Device tags keep counting after a rename:** the counter that never gives a number twice now follows a structure identifier when it is renamed, so after renaming `=A1` to `=PUMP` a new contactor gets the next number instead of one an earlier, deleted device had. Projects saved before are converted when they are opened.
- **Device tag formats in the format language:** the formats of *Devices › Device tags…* and *Device numbering…* are expressions of the format language, like block properties: `letter & pad_digits(page, 2) & "." & column & row` gives `-Q09.2B`, and the counter is `n` or `pad(n, 3)`. Formats written as `{letter}{page:2}.{column}{row}` are still read and converted when a project is opened; a project with tag settings of its own is saved in file format 2026.12.20. The format language gains `pad_digits`, which fills the digits a text starts with (`3.a` → `03.a`).
- **Report blocks and schemes everywhere:** `set_report_block`, `generate_report_blocks` and
  `set_report_scheme` are commands of the built-in plugin *Report blocks*, so the editor, its assistant and
  its MCP server offer them too, not only the command line and the headless MCP server.
- **Your own symbols count as what their function definition says:** a symbol of your own
  with the function definition of an RCBO is an RCBO in the circuit list, the calculations
  and the distribution board overview, like the RCBO symbols of the library; the same goes
  for circuit breakers, fuses, switches, motors and the other devices. A definition chosen
  for a library symbol counts before the symbol too: an RCBO symbol with the definition of
  a plain circuit breaker is no RCBO.
- **4-pole main switches:** the function *Main switch 4-pole* has a function template of its
  own. Parts with a main switch of eight connection points get it by themselves; project
  files and parts stay readable for older versions.
- **Bundled catalogs as part files:** each manufacturer catalog shipped with OpenECraft is a parts folder: `catalog.json` and one file per part, the same file a project folder writes for a part in its library, so a part moves between a catalog and a project unchanged and a change of one part changes one file. The parts are the same as before. `check_parts` takes the licence of a folder's `catalog.json` for the parts that name none.
- **Files beside the part:** in a parts folder the picture of a part (`.jpg`), its 3D model (`.mesh.json`) and its other files (`files/<prefix>/<rest>/`) are kept beside its part file, so a part file stays short and readable; reading the folder puts them back into the part. `check_parts` names a file that belongs to no part and a picture or model kept inside a part file.
- **Quality gate of parts:** `check_parts` (command line and MCP) checks a parts folder or a catalog file with the checks of the parts server, plus part numbers given twice or in another case, a manufacturer spelled otherwise than its usual name and, as a warning of its own (`current_power`), a current far above power over voltage. Every bundled catalog passes it in the tests. The bundled catalogs name the licence of their data, which their parts take, the Schneider Electric catalog is spelled right and no longer gives the inrush current of its controllers as their current, and the credits of the catalog logos are corrected.
- **Changes since any revision:** the command `revision_changes` (command line and MCP) lists what changed since a revision chosen by name, not only since the last released one: the changed items of each page and, for a revision released from now on, the changed devices, strips, cables, parts and settings against the project of its release. Comparing with a revision in the Compare pane uses that project too. A project folder keeps a released revision and the baseline of its release as one snapshot of the whole project; older versions refuse a folder saved so.
- **Snapshots of revisions:** a project folder keeps the pages of its revisions and the projects of its baselines as snapshots in `revisions/`: lists of file hashes whose files are stored once each, so a second release stores only the files that changed instead of two more copies of the project. An older folder is converted by its first save; older versions refuse a converted folder.
- **Compound terminal strips:** the example "Connectors, pin-outs and ribbon cables" brings two sensors in on three-level terminals (`1`, `1+`, `1-` on one block) through a socket coupled to its counterpart plug, the second block fed over a plug-in and a wire jumper, with a terminal diagram; `get_strip` lists the blocks of a strip and the links of its jumpers by the keys of their terminals; the parts catalogue has a three-level sensor terminal (GEN.TB-3L-1.5); the free connection point of a terminal fed by a jumper is no longer reported as open, and the new check "Open connection points of terminals on a jumper" (`jumpered_open_points`, off unless the check scheme switches it on) lists them for those who want to see them.
- **Jumpers as links (roadmap 2.21):** a jumper of a terminal strip is now stored as links
  between the terminals it joins instead of a number on each terminal designation. It
  stays on its terminals when they are renumbered, relabelled or moved, and deleting a
  terminal in the middle of a jumper joins its neighbours again in the same undo step.
  Jumper numbers are counted 1 … n in strip order. New checks report a jumper that ends
  at a terminal not on the strip, links that run in a circle and a terminal that does
  not take the jumper's kind. Older projects are converted when opened.
- **Multi-level terminal blocks:** a terminal on an upper level remembers the block it stands on, so sorting, renumbering or renaming terminals no longer changes which terminals form a block, and a block moves as a whole. The project check reports a block with a missing level, a terminal that does not stand next to its block and one on the block of a terminal that is not in the strip. Levels set on the strip in older projects, clips and macros are converted when opened; a converted project is saved in file format 2026.12.20.
- **Terminal and pin order:** the order of a terminal strip and of a plug is kept on the terminals and pins themselves. Moving a terminal changes only that terminal, so two people who move terminals of one strip no longer conflict when their work is merged, and renumbering keeps the order. Older projects, clips and macros are converted when opened; a converted project is saved in file format 2026.12.20. External plugins get API version 2: the order is `sort_key` on the symbols instead of `order` of the strip or plug.
- **Edit free texts on the page:** a double-click on a free text of a schematic page edits it in
  place, without the properties dialog: Enter or a click beside it keeps the text as one undo step,
  Shift+Enter breaks the line, Esc leaves it as it was.
- **Accepted check messages with a reason, and back when they change:** right click a message in
  the Messages pane and *Accept with a reason* to record why; the hover of an accepted message tells
  who accepted it, when and why. With *Show accepted messages again when their text changes* in the
  check settings (command `reopen_changed_messages`) an accepted message comes back as open once it
  says something else, for example after its device or pin was renamed.
- **AI agents close page tabs and save in the editor:** the editor's MCP server has `close_page`
  (the tab of a page or of the page shown, or every other tab) and `save_project`, which saves the
  open project to its own file as File › Save does once you allow it.
- **Project file formats named after their release:** the formats after 11 are named after the date of the release that introduces them (`2026.12.20`, the format of this release), so "this project needs file format 2026.12.20" tells at once which release to install. Messages, backups (`<file>.format2026.12.20.bak`), the command line, the MCP tools, the project server and the merge driver name formats so; files of the formats 0 to 11 open as before, and older versions refuse a file of a dated format with their message to update.
- **Library items pinned at the project's revision:** `pin_library_revision` keeps an item of the project as it is; a library sync (command line, MCP, *Synchronize library*) lists it as pinned and never replaces or removes it, also when the master library is newer, until it is unpinned.
- **Update one macro everywhere:** a macro changed in the library can update every
  placement of it in the project at once, from the button beside its macro box, the
  command `update_macro` or `update_macro_boxes` with `name`; device tags and
  placeholder values stay, it is one undo step and it lists the pages touched.
- **Checkpoints from the command line and MCP:** the command `checkpoint` keeps the whole project as a checkpoint and, with `discard`, removes one.
- **One system for revisions and checkpoints:** baselines are gone. A released revision keeps the whole project of its release, and a state saved by hand is a checkpoint: listed and compared with the revisions, it locks no pages and takes no revision index (*Project data › Compare and checkpoints…*). `compare_projects` and `verify_incoming` take the name of a revision or checkpoint in `revision` (`baseline` still works). Projects of earlier versions convert as they are opened: the baseline a release stored becomes the project of its revision, one saved by hand a checkpoint. Older versions refuse a project folder saved so.
- **Pre-planning refined to detail:** a device generated from a planned device, or named with the command `refine_planned_device`, is linked to its planned device by ID: the planned device keeps its ID, still shows as engineered after the device is renamed, and gives the device its planned description and part where the device has none. A generated device gets the complete tag of its planned device, so a segment with a function or location no longer generates it a second time.
- **Bus systems by ID:** PLC stations and bus connections refer to their bus system by a hidden ID, so `set_bus_system` can rename a bus system (`new_name`) without touching its stations and connections. Older projects are converted when opened; a station naming a bus system that does not exist keeps the name and is still reported by the PLC hardware check. `set_station` refuses a bus system that does not exist.
- **Built-in values in SI units:** the built-in properties with a unit (rated power in kW, lengths in mm, times in ms, temperatures in °C …) are quantities now: stored in SI, shown in their unit as before, and converted in tables, placed texts and queries like custom quantities. Opening a project converts its values; it is then saved in the file format of the next release, which older releases refuse to open. The plugin API, the command line and MCP give and take these values in SI (`get_properties` names the unit).
- **Built-in values as property rows:** every value of a built-in property of a page, function, device, cable or the project is now kept the way custom values are. Opening a project moves the values; text that does not read as its type stays unchanged. Such a project is saved in the file format of the next release, which older releases refuse to open.
- **Reserved characters in structure identifiers and tags:** `\` and `?` are refused where a structure identifier, a document kind or a device tag is typed, as in EPLAN. The check "Structure identifiers" lists stored ones, for example from an import.
- **A check run with another check scheme of the project:** the tool `check` (command line, MCP and the editor's AI assistant) takes the name or ID of a check scheme of the project as `scheme`, so two schemes of one project give their own messages for the same project; the project keeps the scheme it uses.
- **Events for plugins:** a plugin can be told after every change of the project, from the editor, the command line and MCP alike, one event for a step, a batch or an undo, with the ids of what changed (`Registry::on_change`, `events` in the answer to `describe`, the request `event`).
- **Panes of plugins:** a plugin can add a pane, a table of the open project that View › Panes › Plugin panes shows and makes again after every change (`Registry::pane`, `panes` in the answer to `describe`, answered by `pane`); `plugin_pane` reads it on the command line and in MCP.
- **Symbols of plugins:** a plugin can bring user symbols (`Registry::symbol`, `symbols` in the answer to `describe`); placing one puts its definition into the project library in the same step, and Add plugin symbols in the Plugins tab adds all of them, so the project draws them without the plugin.
- **Ribbon buttons of plugins:** a plugin can add buttons to the Plugins tab of the ribbon that start its commands, each with a title and a group (`Registry::ribbon_button`, `ribbon` in the answer to `describe`); the tool `plugins` lists them.
- **Further placements of a function (groundwork):** a project file can now say that a single-line or overview symbol shows a function drawn elsewhere. Such a symbol shows that function's text, part and properties and follows its device tag, and deleting the function's symbol hands its data to the next one. The project verification finds and repairs broken links. Commands to make these links follow.
- **Placing a function more than once:** new commands draw a function of a device once more in
  single-line or as an overview (`place_function`), move a symbol to another page with its links
  (`move_placement`), remove it and hand its data to the next one (`remove_placement`), choose the
  main function of a device (`set_main_function`) and exchange a symbol for one with as many
  connection points (`replace_symbol`). The project setting *Active representation types* says which
  representation types a project uses; a check reports symbols of the others (roadmap 2.19).
- A project with further placements or auxiliary functions is written in file format 2026.12.20, which
  OpenECraft 0.1.6 and older refuse to open.
- **Functions in the panel layout:** an item of a device in the panel layout belongs to the main
  function of its device: `list_placements` names the function and follows a new main function.
  `place_function` with `enclosure` places the device of a function in an enclosure, and
  `remove_placement` takes it out again (roadmap 2.19).
- **Selecting a function drawn more than once:** a function selected in the schematic, the panel
  layout, the 3D view, the bill of materials or the PLC overview is highlighted in the other views
  with every symbol it is drawn with, also with *Highlight device* switched off, and its place in the
  panel layout is highlighted without the cross-select mode. *Show in schematic* selects the symbols
  of such a function without the contacts, a PLC point highlights its own row only, and the device
  tree follows the panel layout (roadmap 2.19).
- **Delete completely at a further placement of a terminal** deletes that terminal with its
  placements; it deleted the whole terminal strip.
- **Cross references of a function drawn more than once:** the function lists its symbols in
  single-line and on overview pages after its other cross references, and each of these symbols
  refers to its function; one of a contact used to refer to the coil. With *first only* the first of
  each representation type is listed. A click with Ctrl on a cross reference selects the symbol it
  names, also where a device has several on that page, and `list_cross_references` gives its `id`
  (roadmap 2.19).
- **Further placements in the editor and the commands:** the properties pane shows where the function of
  a further placement is drawn, and its label and function text; editing them, also through
  `update_symbol`, changes the function. `get_page` names the function (`placement_of`), and the
  revision overview lists a symbol that became a further placement (roadmap 2.19).
- **Placements of a device:** the command `list_placements` lists where a device
  appears (its symbols on pages and its items in the panel layout), each with its
  representation type: multi-line, single-line, overview, P&I, fluid, panel layout
  (roadmap 2.19).
- **Contradicting definition points:** when two connection definition points of one
  connection give different values, as after joining two wires, the point nearer the
  source of the connection counts everywhere, and the new check *Definition points that
  contradict each other* (`conflicting_definition_points`, it replaces
  `connection_definitions`) reports the connection once. The wire properties show where
  the number and the values of the points come from. The MCP command `place_definition_point` with `line` 0, `from`
  and `to` plans a connection that is not drawn yet; `list_connections` lists it with the
  values of its point until the connection is drawn.
- **Connection keys:** `list_connections` gives each connection a `key`, its two
  connection points sorted (`<symbol id>:<pin>-<symbol id>:<pin>`), which stays when the
  ends are exchanged, a device is renamed or moved or the project is saved and opened again,
  and changes when an end is reconnected. Plugins and scripts name a connection as the object
  `connection:<key>`.
- **Definition points bound to their line:** a connection definition point stays on its
  piece of the wire when the wire is moved, stretched, bent, rerouted, split by an inserted
  symbol or joined with a wire in line, and a pasted or duplicated point stays on the copy
  of its wire. The new check *Definition points on no line* reports a point whose wire is
  gone, and the command `place_definition_point` places a point by its wire and the share
  of its length. Projects of older builds open with their points bound by their place.
- **Numbers on definition points survive edits to the line:** the number of a connection
  is read from its connection definition point, so it stays when the wire is moved,
  stretched, rerouted, split by an inserted symbol (the other piece is a new connection
  without a number), joined again, reconnected at one end or when a symbol at its end
  is scaled. A new point shows only a number set by hand, so placing it
  for a colour leaves the automatic number free. Placing or changing a point
  no longer writes its number onto the wires (other numbers leave them), a number typed for
  the connection is the point's too, automatic numbers written over those set by hand take
  them off the points, and the check no longer reports points as not applied. Projects of
  older versions keep the numbers they show: a point that gives another number than its
  wire takes that one when the project is opened.
- **Wire numbers live on definition points:** numbering, typing a number for a
  connection and the MCP command `update_wire number=` write the number onto the
  connection definition points of the connection; a connection without one gets a point
  placed for its number, drawn only as the wire number and moved with its wire. Wires no
  longer carry a number: the wire numbers of an older project move onto such points when
  it is opened, and a number set by hand stays fixed. Hose numbers of process diagrams
  move the same way.
- **File format 2026.12.20:** a project with connection numbers or planned connections is written in
  file format 2026.12.20. OpenECraft 0.1.6 and older refuse to open it, instead of losing its
  numbers; a project without them keeps its format.
- **Plugs with a counterpart of another tag:** a plug can now be coupled to its counterpart plug, such as a male housing `-X2` to a female housing `-X3` (`couple_plugs`, `uncouple_plugs`, command line and MCP too). Their pins of the same designation mate as the pins of one plug do: the potential passes and the plug window, the *plug diagram* and `get_plug` show the other side, and `get_plug` names the counterpart. The coupling is kept by the hidden IDs of the plugs, so renaming either keeps it. The check *Plugs* reports a counterpart that is no plug, is gone or is not coupled back. A project with a coupled plug is saved in file format 2026.12.20 (E-08-098, #1145).
- **Bill of parts (roadmap 2.22):** the bill of materials takes the parts of the devices
  from the new query `bill_of_parts`, one row per part reference with its device by id
  and the components of an assembly below it, now at any depth. The new check
  `assembly_cycle` reports a part that contains itself through its assemblies.
- **Part references with ids (roadmap 2.22):** every part assigned to a device now has an
  id of its own and a role: the main part, a further part or an accessory of another part of
  the device. Replacing a part keeps its id and its accessories, and removing a part removes
  its accessories too. The new commands `replace_device_part` and `remove_device_part` work
  by id, and `list_devices` shows the ids and roles. A project with assigned parts is saved
  in the newest file format, so older versions ask to update OpenECraft instead of losing
  the ids.
- **Device selection with function templates:** the command `select_part` makes a part
  the main part of a device and fills its placed functions from the part's function
  templates (a function keeps the template of its designations, the others take the
  next one of their kind); it lists the open templates and the functions no template
  provides. Reserve contacts and "Apply designations" use the same pairing, and a part
  brings the parts of its assembly into the project (roadmap 2.22).
- **Required accessories (roadmap 2.22):** the parts editor marks an accessory a part does
  not work without as *Required*. Selecting such a part for a device, or putting it in place
  of another part, adds its required accessories to it, unless the new setting `project.skip_required_accessories` is on. The
  command `add_accessories` adds those a device still lacks, and the check
  `required_accessories` reports a device without one.
- **Compare projects by object and verify an incoming project:** the new commands `compare_projects` and `verify_incoming` (command line, MCP and the Plugins tab) list what changed from a baseline or another project object by object: added, removed, changed and moved, with every changed property and its old and new value. A renamed device shows as changed, not as removed and added. `verify_incoming` checks an incoming project against a reference without changing either, and reports its changes, the data check, the check findings that are new and the violated planning rules.
- **The Compare pane lists the changes object by object:** one row per page, symbol, device, cable and so on with its changed properties and their old and new values, also objects moved to another page; a renamed device is one changed row, not a removed and an added one. The comparison runs beside the window, one kind of object after the other with a progress bar, and can be stopped; taking selected rows over works as before.
- **Check schemes in the Messages pane:** the toolbar of the Messages pane chooses the check
  scheme the project uses (one undo step), and the messages are grouped under the categories
  the scheme gives their checks.
- **Check schemes:** check schemes are library items of the project. A scheme says per check
  whether it runs, the level of its messages and its category, and per kind of message its
  level; the project names the scheme it uses (`list_check_schemes`, `define_check_scheme`,
  `use_check_scheme`, `delete_check_scheme`; `set_check` takes a severity and a category).
  The checks switched off and the message levels of an existing project become its scheme
  `project` when it opens, and a check scheme file imports into a scheme. Project folders and
  their archives saved by this version no longer open in older versions, which would read them
  without the check schemes.
- **Accepted messages survive renames and moves:** the built-in checks name the objects of their
  messages and tell them apart by what does not change with a name or a place (a connection
  point, a part number, a core), so an accepted message stays accepted after its device is
  renamed or moved. Messages accepted in an earlier version are matched once and get their new
  key in the step before. A project with messages accepted by such a key is saved in file
  format 2026.12.20, so that a version before this one refuses it instead of showing them as open again.
- **Finding keys:** a check message is accepted by its key, the check, the objects it is about
  and what tells it apart (by default its arguments); accepted messages of earlier versions
  keep their acceptance. External plugins may send `objects` and a `discriminator` with an
  issue, so that an accepted message stays accepted when its text changes.
- **Scoped check runs by every object:** a run of a page, the selection or a device checks
  again every message about one of its objects, not only those that point at it, so that a
  duplicate tag found on another page is found again when one of its devices is checked.
- **Accepted messages go with their objects:** deleting the last object an accepted message is
  about removes its acceptance in the same step, so undo brings both back; an accepted message
  that is no longer found while its objects remain stays until the maintenance removes it.
- **Missing words:** `missing_words` lists, for each target language of the project,
  the lines of the project texts that have no translation yet, each with the places it
  is used (page, symbol, device, …), from the command line, the MCP server and the
  Plugins tab. A text property can be marked *Translate the values* in its definition
  (`define_property --translate`): its values are then translated by the dictionary in
  output of another language and listed among the missing words.
- **Redo and "undo the rest" in shared sessions:** redo of a step is refused with a notice when another user changed one of its objects or properties after the undo; "undo the rest" takes back the part of a refused step that no one else changed since (roadmap 2.40).
- **Undo in shared sessions:** undo of an own step is refused with a notice that names who changed what when another user changed one of its objects or properties later; undo after changes of other objects works as before (roadmap 2.40).
- **View definitions in the project:** `define_view` stores a navigator, tree or list of devices
  made of formats (a filter, levels by structure, type or a format, a sort order, columns and
  search inputs) in the project, and `delete_view` deletes one; `list_views` lists the views and
  `run_view` shows one group at a time, limited by a search text or a work area. The devices by
  structure and by type are built in, and plugins can bring views, external ones with `views`. The
  navigators of the editor do not use the definitions yet (roadmap 2.41).
- **Newer project format:** a project folder saved by this version has layout 15 and an `.oecz`
  archive of it version 10; earlier versions of OpenECraft refuse them (roadmap 2.41).
- **Connection points with stable ids and logic attributes:** every connection point keeps its id when its symbol is replaced, when its library symbol gains or loses connection points (a point stays on the pin of its designation) and when the project is reopened; points a replacement symbol lacks are reported. A point carries logic attributes (description, direction, signal and potential type, termination, number of connections, jumper kinds, potential transfer, fluid port type) that formats read through `connection_points`. Commands: `list_points`, `set_point_property`, `reset_point_property`.
- **System dictionary:** a translation dictionary shared by all projects of a computer
  (`dictionary.csv` in the data folder, or the file `OPENECRAFT_DICTIONARY` names, e.g.
  one of the company). `import_system_dictionary` adds the translations of a CSV to it,
  `system_dictionary` shows it. `missing_words` names the translation it has for each
  missing line, and `take_system_translations` copies those into the project in one
  undo step.
- **Revision clouds, deleted objects and page markers:** a revision style can draw a cloud around the changed objects of a kind, show deleted objects where they were (as a dashed outline or struck through, in the colour of the rule for deleted objects) and put a marker on every changed page, at the title block or in the margin. Deleted objects are drawn from the page of the last released revision as marks only: they cannot be selected and are no objects of the exports. A project without a style draws the marks as before.
- **Choose how changes are marked:** the Revisions pane picks the revision style the changes are marked by and the revision they are marked since (the last released one by default). The pages on screen, the revision overview and every export follow the choice; the command `set_revision_marking` sets both on the command line and in MCP.
- **Revision marks per export:** the PDF, SVG, HTML, DXF and DWG exports take a revision style and a revision to mark the changes since of their own (parameters `style` and `since`, two choices in the export window), for that export only; the project and the screen keep theirs.
- **Revision marks by style:** the changes since the last revision are drawn by the rules of the project's revision style, on screen and in every export: added, changed and moved objects in the colour, line type, line weight and on the layer their rule gives the kind of object (symbols, wires, texts, property texts of symbols, graphics), and the revision marker only where the rule asks for it, in its colour and on its layer. A project without a style draws the marks as before. In DXF a style that colours writes the colour with each object drawn in a colour of its own.
- **Revision styles:** a project can hold revision styles, which say how the changes since a revision are marked: a rule per kind of change (added, changed, deleted, moved, changed page) with colour, line type, line weight, layer, cloud and revision marker per kind of object, moved objects as a change of their own, deleted objects as outline, struck through or hidden, and a page marker. The project chooses its style by ID, so a rename keeps the choice; a project that chooses none keeps the built-in default, which marks changes exactly as before. Styles are stored as library files (`library/general/revision_style/`, folder layout 17, archive version 12); drawing by the rules and choosing a style in the editor follow.
- **Report definitions over terminals, plug pins, connection points and cable cores:** a report
  definition can have them as its rows (`"root": "terminal"`, `"plug_pin"`, `"connection_point"`,
  `"cable_core"`), each with what is connected to it; they give the rows of the terminal, pin,
  device and cable connection diagrams (roadmap 3.20).
- **Connection reports keep their table:** the connection list and the terminal, pin, device and
  cable connection diagrams are computed again only when what they read changes; the diagrams run
  from definitions, and those of terminals and devices no longer search all connections for every
  connection point.
- **Report definitions over connections:** a report definition can have the point-to-point
  connections of the analysis as its rows (`"root": "connection"`, read as `from` or
  `connection.from`), each with its key, number, potential, both ends with their devices and
  places, colour, cross-section, cable, core, wire type, harness and whether its wires are drawn
  from end to end; the columns of the connection list give its rows (roadmap 3.20).
- **Report definitions keep their table:** a report definition without a code step declares
  what it reads (the pages, the rest of the project, the project information and the part of
  the analysis its root takes), so its table is kept until that or the definition changes,
  instead of being computed again for every analysis; plugins tell such reports by
  `Report::key` (roadmap 3.20). A definition and the device list that show a setting of this
  computer follow a change of it.
- **Device properties for reports:** `device.main_function`, `device.shown_function_text`,
  `device.main_reference` and `device.aux_functions` give what the device list shows of a
  device, so formats and report definitions can show it too (roadmap 3.20, E6). A device without a main function is shown as such in the language of the editor.
- **The parts of a device in formats:** the set `device_parts` gives a part per part
  reference of a device (`map(device_parts, part.number)`) with the `quantity` entered at it
  (`sum(device_parts.quantity)`), and a report definition can list a row per part with
  `each` (roadmap 3.20).
- **Report definitions over hoses and tubing:** a report definition can have the hoses of the
  analysis as its rows (`"root": "hose"`), with their number, ends, medium, nominal size,
  colour, length (a quantity, so that a total sums it), page, line type, part, fittings, cut
  length and pressure; each row leads to the symbol at its first end, and the columns of the
  hose list give its rows. The rows of the tubing list are a root of their own (`"root": "tubing"`: line type, size, medium, part, pieces, length,
  bends and fittings) (roadmap 3.20).
- **Report definitions over PCT loops:** a report definition can have the PCT loops of the
  analysis as its rows (`"root": "pct_loop"`, read as `name` or `loop.name`), with their name,
  description, function letters, measured variable, range, devices, status and the devices
  that are not in the schematic yet; each row leads to the first instrument of its loop, and
  the columns of the PCT loop list give its rows (roadmap 3.20).
- **Report definitions over markers:** a report definition can have the markers of the
  analysis as its rows (`"root": "marker"`, read as `text` or `marker.text`), with their
  material, category (also as a code that is the same in every language), text, count (a number,
  so a total or a group sums it), enclosure and what they belong to (`group`); the columns of
  the marking report give its rows (roadmap 3.20).
- **Length of hoses in report definitions:** hoses have
  `length_text`, the length as the hose list shows it (`1.20`, `–` without one), so a
  definition rounds a length as the list does (roadmap 3.20).
- **Report definitions over nets:** a report definition can have the nets of the analysis
  as its rows (`"root": "net"`), with their name, potential data, connection points and
  pages; with the filter `named` it gives the rows of the potential overview (roadmap
  3.20). The rows of the overview and of such a report lead to the potential symbol.
- **Report definitions over PLC channels:** a report definition can have the PLC channels of
  the analysis as its rows (`"root": "plc_channel"`), with their card, address, type,
  function text, connected devices, location, symbolic name, data type and terminal, and the
  controller, station, rack and slot of the card; byte and bit of the address are numbers.
  Each row leads to its symbol, and the columns of the PLC assignment list give its rows
  (roadmap 3.20).
- **Report definitions, first step:** a report made of formats (the objects of one
  kind that a filter keeps, sorted, with a column per format) runs with the command
  `run_report_definition`; a definition can give the rows of the built-in table of
  contents (roadmap 3.20).
- **Report designer:** a pane (Project data › Reports › Report designer) makes report
  definitions of the project: the objects, filter, rows per element, groups, sorts, columns
  and code step, with a preview of the first rows; saving stores what `define_report`
  stores (roadmap 3.20).
- **A row per element in report definitions:** `each` names a set of every object
  (`connection_points`, `device_functions`, with a filter if needed) and the definition
  gives a row per element of it (roadmap 3.20).
- **Report definitions as library files:** in a project folder, the report definitions of the project are now files of their own in `library/general/report_definition/`, with a hidden ID each that follows a rename, like the other library items; the report forms stay in `data/forms.json`. Folders of earlier versions open as before and their first save or commit moves the definitions into the new files. Earlier versions refuse the folder and its archives (archive version 8) instead of opening them without the definitions. The export and import of the title blocks and the company library of the parts server carry the definitions too.
- **Report definitions with groups and totals:** group formats make one row of all
  objects with the same values, with a count, sum, least, greatest, mean or list of
  values per column, and a total row can follow (roadmap 3.20).
- **Code steps of report definitions:** a report definition can name a code step of a
  plugin (`code`) that turns its table into the table shown, for what formats cannot
  express (without the plugin the report says so and its report blocks keep their pages); `list_report_steps` lists them, and external plugins declare them with
  `report_steps` and answer the request `report_step` (roadmap 3.20). A definition of a newer version
  does not keep the project from being opened: it is kept as it is and its report says so.
- **Report definitions in the project:** `define_report` stores a report made of formats
  in the project, `list_report_definitions` lists them and `delete_report` deletes one;
  each is a report of its name in the Reports pane, the command line, report pages and
  report blocks. Plugins can offer reports that depend on the project, external ones
  with `report_source` and the request `list_reports` (roadmap 3.20).
- **Report definitions lead to their objects:** a row of a report definition leads to its
  device (its main function) or cable (its definition line), and columns can be marked as
  device tags (`tags`, `device_links`) for report pages (roadmap 3.20).
- **Report definitions over routes, bundles, field cables and the bonding:** a report definition
  can have them as its rows (`"root": "route"`, `"bundle"`, `"field_cable"`, `"bonding"`); they
  give the rows of the routing and bundle lists, the field cable routing and the equipotential
  bonding (roadmap 3.20).
- **Route reports keep their table:** the routing and bundle lists run from definitions and are
  computed again only when the 3D routing or the project they read changes.
- **Built-in reports keep their table:** the PLC assignment list, the tubing / piping list and the
  PCT loop overview are computed again only when what they read changes, instead of for every
  change of the project (roadmap 3.20).
- **Code steps declare their reads:** a code step of a report definition can declare what it
  reads (`Registry::report_step_reads`, `reads` of a step in `report_steps` of an external
  plugin), so a definition that names it keeps its table until those areas, its own or the
  definition change, instead of being computed again for every analysis; `list_report_steps`
  shows the areas (roadmap 3.20). A table that failed is asked for again by the next
  analysis, and a plugin that takes its time no longer holds up the other tables.
- **Report definitions over terminal strips and their elements:** a report definition can have
  the terminal strips (`"root": "terminal_strip"`) or the elements of the strips on the rail
  (`"strip_element"`: terminals, spare terminals, end brackets and end plates) as its rows; they
  give the rows of the terminal strip overview and the terminal line-up (roadmap 3.20).
- **More reports keep their table:** the table of contents, the cable totals, the fluid device
  groups, the hose configuration and the panel legend are computed again only when what they read
  changes, instead of for every change of the project.
- **Project folders open from their cache without reading any drawing:** the open cache
  now keeps what the open needs of the drawing of every page (the IDs of the drawn items and
  the files they show), so a project folder opened from its cache reads no drawing at all
  until a page is shown; a drawing changed by git or another program since is read alone.
- **No ID given twice after another program changed a drawing:** a drawing that git or
  another program changed after the project was opened no longer lets a new symbol, wire or
  shape take the ID of one of its items when its page is shown later.
- **Drawings loaded when a page is shown:** a project folder opens without reading the
  drawings of its pages (shapes, dimensions, pictures, reference drawings and the documents
  of document pages); a page loads its drawing when it is shown, edited or exported, and the
  32 pages shown last keep theirs. A save writes no drawing that was not loaded, a graphics
  file changed or removed by git after the open is taken when its page loads and named in a
  note, and one that cannot be read is shown on its page and never written over: Save as,
  exports, printing and revisions then stop with a message naming the page instead of
  copying it without its drawing, and showing the page again tries its file again.
- **Large projects exported and saved without loading every drawing:** exports (PDF, SVG,
  DXF, print, page pictures), archives and Save as read the drawing of each page for that
  page only, so a project folder of thousands of pages keeps only the drawings of the pages
  shown last in memory. The archive of the Projects pane is written beside the window like an
  export. After Save as into a new folder the pages read their drawings from the new folder,
  so the old one can be deleted (unless a note says to keep it), also for the drawings only undo steps hold; after Save as a
  project file every drawing is kept in memory. An export running beside the window reads each
  drawing as it was when the export started, even when the page is saved meanwhile. The list
  of reference drawings loads only the pages that have one. A project with a drawing that cannot
  be read (a damaged graphics file) is no longer saved as an empty project file or archive: the
  save fails and names the page. When Save as cannot read a drawing that only undo needs from
  the old folder, a note says to keep that folder.
- **External plugins without drawings:** a command, check, report, export or prompt of an
  external plugin that declares `"graphics": false` (in its entry of `describe`, or for the
  whole plugin in `plugin.json`) gets the project without the drawings of its pages, also
  those of revisions, baselines and pages parked by model options, so a project folder loads
  none for it; the pages a command answers with keep their drawings on disk (parked and
  snapshot pages too), a drawing such a command answers for a page it got without one is
  refused, and an old plugin's answer is compared by hash, so a command that changes one
  field of a page writes one page file. Plugins without the field get the whole project as
  before.
  A revision or baseline such a command renames, or one of two of the same name, keeps the
  drawings of its own pages.
- **Project folders in the web editor:** *File › Open* of a project folder (`.oecproj`) in the
  browser asks for its folder, keeps a copy of it in the browser's private file system (OPFS)
  and opens it there: it is saved on every change and its operation journal is written, as on
  the desktop. The project shows as saved once the browser has written the change (the status
  bar says *Saving…* until then), and *File › Save* downloads nothing for it.
  *File › Open project* lists the folders kept, to open them again; a folder another tab of
  the browser edits opens read only, and its project data cannot be changed there. The folder on
  the computer stays as it is; a copy kept in the browser can be removed from the list.
- **The web editor saves to the browser's file system:** the project of the session is
  kept as a project folder in the browser's private file system (OPFS) instead of one
  packed copy in IndexedDB, so a save writes only the files that changed. A project an
  earlier version kept in IndexedDB moves there once, which the editor tells. A second
  tab of the editor starts with the project of the folder and, like a browser without
  that file system, keeps its saves in IndexedDB; the next start restores the copy changed
  last, and a folder the page could not read keeps its project. A page closed during a save
  keeps the project of before or the one saved, and the editor tells when the folder
  cannot be read or written.
- **Machine translation of project texts:** `fill_translations` takes the translations
  of a machine (an MCP agent or a translation service) for the lines without a
  translation into the project dictionary in one undo step. A translation a person made
  stays. The filled ones are marked as machine-made until a person sets them, shown in
  the warning colour in the Languages pane and listed by `list_dictionary` with
  `machine`.
- **EPLAN project export: cables:** the cable definition lines of an `.epj` export are imported:
  a `SPECIAL/4` function with a line across wires becomes a cable definition, so the wires it
  crosses become the cores of its cable, which its designation names (`-W1`) and which takes the
  `=` and `+` texts of the structure box its line lies in; a cable drawn on a further page keeps
  the cores of the first one and gets one for every wire it has left; a connection definition point
  on the line names its core by the number or colour of the export; the cable takes its part,
  cross-section and spare cores from the export; a line without a length stays
  a connection marker; potentials and the panel layout follow in later steps (#403).
- **EPLAN project export: wires at boxes:** the automatic connections reach the connection points
  on the outline of a box and inside it, as in EPLAN (#403).
- **EPLAN project export: object IDs:** the pages, placed functions and cable definition lines of
  an `.epj` export keep their EPLAN object IDs as foreign keys of the system `eplan` (#403).
- **EPLAN project export: parts of the devices:** every device imported from an `.epj`
  export gets the parts its functions name (`P20100_n` of the `O17` records), each part
  once, with their counts; also the parts of a function the export draws no symbol for,
  when the device is drawn elsewhere (#403).
- **EPLAN project export: function templates:** the parts of the project (`O117` records
  of an `.epj` export) are imported with their function templates: every `S99x5` record
  of a part becomes the function template the parts XML import reads from a part
  (#403).
- **Function templates with several connection points on a plug:** the import of an EPLAN parts
  XML or project export gives every connection point its plug (`X1.13 X1.14`), not only the
  first one (#403).
- **EPLAN project export: parts:** the parts of the project (`O117` records of an `.epj`
  export) are imported with their data: number, type number, order number, manufacturer,
  description, dimensions and more (#403).
- **EPLAN project export: terminals:** the terminal strips of an `.epj` export are imported: a
  function of the terminal category (`A1381` 100) becomes a terminal of its strip, labelled with
  the designation the export gives it there (`P20030`), so the strip keeps its terminals in the
  order of their designations; potentials and the panel layout follow in later steps (#403).
- **EPLAN window macros: terminals:** a terminal of a window macro (`.ema`) is a terminal when
  the macro is placed, with its number (#403).
- **Editing a placed symbol from the page (#424):** *Edit symbol* in the right-click
  menu of a placed symbol and under *Master data › Symbols* opens the symbol editor on its definition, so a change shows
  on every placement of the symbol in the project. It is offered only for a symbol of
  the project: a built-in symbol has no definition to edit there, so copy one with
  *Copy built-in…* in the symbol editor first.
- **Replace symbol:** *Replace symbol…* in the right-click menu of placed symbols (and beside the name in their
  properties) opens a picker with previews of every symbol that fits, those of the same category and with as many
  connection points first, with a search; the selected symbols keep their tag, texts, properties and parts, and their
  wires follow the connection points, in one undo step. `list_symbol_replacements` lists the symbols that fit.
- **Copy symbol into project and edit:** changes a built-in symbol in one step: the selected symbols are drawn with a
  copy in the project, which opens in the symbol editor (`copy_symbol_to_project`); they keep the function definition
  of the built-in symbol, and the simulation knows timer coils, diodes and LEDs by it.
- **Plugin commands from the page:** the form of a command fills in its page, item id and item ids from the page shown
  and its selection, and the properties of a symbol show its item id.
- **Symbol order in the Insert center:** the symbols of a project library keep the order
  you give them (right click › Move up, Move down, or `move_symbol` on the command line and
  over MCP); new symbols come after them by name.
- **Suggestions of parts on the parts server:** signed-in users propose new parts
  (*Suggest a new part* above the parts list, `#submit`) and ask for the removal of
  parts whose licences are unclear (*Request removal* on a part or in the form,
  `#remove=<number>`). A new part states the licence or source of its data, which is kept
  with the part and shown, and passes automated checks (required fields, plausible values
  with their units, one spelling per manufacturer, the datasheet) when it is sent and again
  before it is approved; an administrator sees all of its data and approves or rejects the
  suggestions in the new *Administration › Submissions* tab: approving adds the part as
  the user who suggested it, approving a removal removes it with its older versions: the server keeps who removed it, when and
  why, and answers `410` for its history. The API answers
  `GET|POST /submissions`, `POST /submissions/{id}/approval` and
  `DELETE /submissions/{id}` (#574).
- **The project folder cache is written beside the window** ([#609](https://github.com/nilres/OpenECraft/issues/609)):
  the editor reads a project folder and writes its cache in `.cache/` in the background, so
  that neither the open nor a change waits for a slow disk or share; it shows that it reads
  the folder until the project is there, and a project dropped onto the window meanwhile
  opens after it, while a project the start opens instead (File › Start, a link) stays; closing
  the window stops waiting for the read when it asks about unsaved changes. The cache now also follows the changes the editor writes to the folder (at
  most once a minute, when another project is opened, the project is saved in another folder
  or its window is closed, and when the editor closes, for every project window, which waits
  for it a few seconds at most), always as the files hold the project, never a change not
  written yet, so the next open takes the project from the cache. A write that is overtaken
  by a newer one stops and leaves the cache before.
- **Project folders open faster after a checkout or pull** ([#609](https://github.com/nilres/OpenECraft/issues/609)):
  when files of a project folder changed since its cache in `.cache/` was kept (a git
  checkout, pull or merge, another program, a change made in the editor), the open reads
  only the changed files and takes the rest from the cache, instead of reading every file:
  a changed page reads its page file, a changed drawing its graphics file, and a change of
  another file (the page order, a record, a structure row, a library item) reads all files
  but the pages. After a changed file of an older version, or one with merge markers,
  every file is read as before.
- **Keyboard cursor:** *Edit › Coordinates › Keyboard cursor* (`F9`) shows a cursor on
  the page that the arrow keys move by the increment; without a selection the first arrow
  key shows it. `Shift` with an arrow key jumps to the next insertion or element point
  that way (connection points, wire ends, junctions, texts, points of shapes), `Enter`
  clicks there with the tool in use, and `Enter` again on the point placed last ends the
  wire or shape, so symbols, wires and shapes can be placed from the keyboard alone. The
  status bar follows the cursor; moving the mouse over the page gives the page back to
  the pointer. With a selection and no cursor shown, the arrow keys still move the
  selection ([#740](https://github.com/nilres/OpenECraft/issues/740)).
- **New terminal strips:** a terminal placed without a strip placed or selected before starts
  a new strip at the next free tag (`-X2` when `-X1` exists) with number 1, instead of
  adding to `-X1`; the tag follows the device tag format of the project, so a positional
  format gives `-X01.2`. The command `place_symbol` without a tag does the same (#743).
- **Arrow ends on shapes:** lines, arcs, polylines and open splines take an arrow head
  at their start and at their end – open, closed or filled – chosen in their properties
  or with the command `set_shape_arrows`. The head grows with the line width, follows a
  curve and looks the same on screen and in the PDF, SVG and DXF / DWG export. Projects
  without arrows are written as before; versions before this one show the line without
  its heads (#768).
- **Line-type table:** a project defines its own line types beside the built-in solid,
  dashed, dash-dot, dotted and dash-dot-dot ones: a pattern of strokes, gaps and dots, a
  pattern length, a colour index (AutoCAD colour) for lines without a colour of their own
  and a projection (anew at every corner or continuous along the outline). Shapes and
  layers choose one, a shape with its own pattern length too, in the Layers pane and the
  shape properties or with the commands `list_line_types`, `set_line_type`,
  `remove_line_type`, `set_shape_line_type` and `set_layer_line_type`. The lines look the
  same on screen and in the PDF, SVG and DXF / DWG export; older projects read unchanged,
  and older versions draw a line of the table dashed (#768).
- **Segment tables and typed angles:** the properties of lines, polylines, polygons,
  splines, rectangles, circles, ellipses, arcs and sectors list their points with typed
  coordinates and the straight segments between them with typed lengths and angles; points
  of polylines, polygons and splines are inserted and removed there, and arcs and sectors
  take a typed start and end angle. The command line and MCP have the same with
  `get_shape_segments`, `set_shape_point`, `set_shape_segment`, `set_arc_angles`,
  `insert_shape_point` and `remove_shape_point` (#768).
- **Spline shape:** *Insert › Graphics › Spline* draws a smooth curve through the
  clicked points (a centripetal Catmull-Rom curve), finished like a polyline. Its grips
  move the points it runs through, *Closed curve* in its properties closes it and a
  closed spline can be filled. It is written as Bézier curves in the PDF and SVG export
  and as a polyline along the curve in the DXF and DWG export. A spline is stored as a
  polyline or polygon: versions before this one show the straight lines through its
  points, and versions before 0.1.6 keep only them when they save. `add_shape` and
  `update_shape` (command line, MCP) draw splines with the option `spline`. Shapes of
  kinds a later version adds are now kept when a project is saved (#768).
- **Page types in the checks and reports:** pages of a type that is not analysed also stay
  out of the checks, the reports and the calculations, not only out of the netlist.
- **Page types:** every page now has a page type, a library item with flags such as
  *analysed*, *report* or *graphic*. A project can add its own types based on a built-in
  one (`define_page_type`, `set_page_type`), for example draft schematics that stay out
  of the netlist. Project folders and their archives saved by this version no longer open
  in older versions, which would read them without the page types.
- **Terminal connection point designations in the reports:** a terminal's connection
  point with a designation is named by it in the connection, wiring and terminal lists,
  the marking and the exports (`-X1:3:a`); a termination chosen for the terminal or the
  strip still applies to it, and the commands find the point by this name (#796).
- **Texts off the drawing area and too small:** the check *Readability of the pages* also warns of texts that run into the title block or leave the drawing area of the plot frame, and of texts below a minimum height. The minimum height and a clearance between the texts of two items (off) are settings of the project or a level above it: `project.min_text_height` and `project.text_clearance`.
- **Feed-through terminals for wire numbers:** the strip option *Same wire number on both sides*
  (terminal strips window, `set_strip same_number=true`) gives the wires on both sides of each
  terminal of the strip one wire number when the connections are numbered; the check *Cables
  and wire numbers* warns while the sides still carry different numbers (#998).
- **Library tools of AI agents see the latest edits:** `library_history` and `sync_library` in
  the running editor save the edits just made to the project folder before they read its
  history, so a newer item of the project no longer shows as changed on both sides. When the
  folder cannot be written, or the question about its newer file format is still open, they
  say so instead of answering from old data.
- **Plugin event subscriptions:** a plugin can ask to be told only of changes to the pages, the panel layout or other areas of the project, and every event now lists the steps that made it (done, undone or redone, from the editor, the command line or MCP, and by which command).
- **Find a command scrolls:** the list of *Find a command* (Ctrl+Shift+P) can be
  scrolled with the mouse wheel; it jumped back to the selected first entry before.
- **Door with legend plates on a mounting page:** a mounting layout page can show one face alone (`set_page --mounting_face door`); it crops the face to its devices, draws it at a larger scale and puts each device's legend plate (*Legend plate text*, lines split by `|`) under it.
- **Connection points used twice:** the project check reports connection point designations of a device that two of its functions drawn the same way use, such as a contact -K1 13/14 drawn twice (EPLAN E-15-040). Its quick fix in the Messages pane makes the drawing without wires a further placement of the other; drawn in multi-line it becomes the pair cross-reference of the contact, as in EPLAN: the contact and its pair cross-reference refer to each other. The new command `link_placement` does the same on the command line and in MCP. Plugins can offer quick fixes for their messages too.
- **DXF export in colour:** every object drawn in a colour of its own now carries it in the DXF file: coloured wires (blue neutral, green-yellow PE with its yellow dashed over the green), circuit colours of installation plans, layer looks and pinout colours. Before, they took the colour of their layer unless the revision style coloured changes.
- **EDZ macros saved as `.ems`:** the window macros of EDZ files from EPLAN 2025 (such as
  Festo's servo drives), named `.ems`, are read like `.ema` ones and give the part its
  schematic symbols (also when an `.ems` file is imported on its own); a macro file that is not a window macro this version reads is
  reported as such instead of as missing from the file.
- **Device connection points 391 and 392:** EPLAN macros that place their device
  connection points with the SPECIAL symbols 391 and 392 (such as Festo's CMMT-AS
  servo drives) give real pins, named after plug and pin (`X9A.1`) like the part's
  function templates, instead of texts without a connection.
- **Siemens ET 200SP and S7-1500 macros:** the L+, M and SH connection points that these
  EPLAN macros draw with symbols of the IEC library become pins at their insertion
  point, and the main function of a PLC box (SPECIAL 14), which has no connection point,
  is no longer reported as a missing connection. A PLC box drawn with its channel points
  (the I/O modules of ET 200SP) becomes a PLC module with its input and output channels,
  shown in the PLC navigator.
- **Festo servo drive macros:** the two-sided plug contacts of the IEC library (sockets
  and pins designated `2:1` and `2:1i`) become a pin for their outer side instead of
  missing connections of the import. A plug designation that a macro places at every
  connection point of the plug is shown once, at its first point, and the designations of
  the points sit on the side the macro gives them, so they no longer overlap.
- **Festo valve macros:** angles of the macros (SPECIAL 70) connect without an EPLAN
  symbol library, the two-sided connection points 393 get both of their pins, and a
  sensor drawn as a black box with open connection points is no longer reported as a
  missing connection. The coil of the IEC library still needs its definition.
- **SINAMICS G120C macros:** a connection point that the macro designates with a dot
  is named by its plug (`X21`) instead of `X21..`. The descriptions of the terminals
  (`+24V IN`, `DI 0`) are written where and as turned as the macro places them,
  vertically below the terminals, instead of horizontally on top of each other.
- EPLAN symbol definitions are also read from the export of a single symbol library
  (`.esl`, Master data › Symbols › Export), and the T-node SPECIAL 66 (up, down, right)
  becomes a T-junction like the other T-nodes.
- **Pictures of EPLAN macros:** the pictures a window macro embeds, such as the
  manufacturer's logo on Festo's servo drive macros, are drawn in its symbols
  instead of being left out; hidden ones and pictures over 1 MB are not taken.
- **Object changes in plugin events:** every event lists the ids of the objects created, changed, moved or deleted by kind of object (symbols, wires, texts, devices …), and a plugin can subscribe to only some kinds of change or of object: a batch of 1,000 symbol moves is one event with their 1,000 ids, and a plugin listening to devices hears nothing of a text edit.
- **Dialogs of the last session:** *Open the dialogs again that were open at exit in the
  reopened project* (Settings › On startup, setting `project.reopen_dialogs` of the levels
  of this computer) opens Settings on the node shown, the project and section properties,
  device numbering, renumber pages and project maintenance again when they were open as
  the editor ended and the last project is reopened (desktop only)
  ([#765](https://github.com/nilres/OpenECraft/issues/765)).
- **2D and 3D environment of the user:** *Settings › 2D and 3D environment* sets the size of the grips and of the control points of the 3D view, how near the pointer snaps to a key point and how long its marker stays, the colours of the selection, the highlight and new objects being placed in the page editor, the panel layout and the 3D view, and whether the 3D view shows its axis triad; they are kept in the settings file of the user, and the command line sets them with `set_setting_level` (roadmap F27B.9).
- **Import of 3D data of the user:** *Settings › Import of 3D data* sets how finely the curved faces of imported STEP, IGES, Parasolid and SolidCraft models are tessellated (coarse, normal, fine), the unit of length of STEP files without one and of STL and OBJ files, whether a model with several bodies keeps all of them or only the largest, and which axis of the file points up (the model is turned so that its height lies along Y, as the 3D views have it); they are kept in the settings file of the user, apply to the 3D models of parts and the STEP models of enclosure packages (ZIP) in the editor and the parts manager, and the command line sets them with `set_setting_level` (roadmap F27B.9).
- **Paths, category tree and backup of the user:** *Settings › Paths, categories and backup* sets the folders the dialogs of projects, templates and libraries start in, the category tree that orders the part browser (the categories named come first, in its order) and whether saving a project file keeps the older one as `<file>.bak`; they are kept in the settings file of the user, and the command line sets them with `set_setting_level` (roadmap F27B.9).
- **Settings of the user:** *Settings › General* sets the name written as creator of new projects, as author of new revisions, comments, markups and approvals and checked against the approvers, while no name is known from the project server (the user of the open shared project, a signed-in or typed project server user, or the caller a server behind Cloudflare Access names, signs first; without a name the account name or the project's creator). It also sets the number of undo steps (a project may set its own; a new limit applies at the next change, undo and redo drop no step) and the unpinned entries in the list of recent projects. The name and the recent projects are settings of this computer; the name is read from the settings file of the user alone. The command line sets them with `set_setting_level`, and the editor shows the notes of reading the settings files at start (roadmap F27B.9).
- **Path areas of plot frames:** a plot frame drawn freely can declare its own columns and rows of any width (`set_frame` with `column_areas` / `row_areas`); its texts, the cross references, path and wire numbers and the strips of a generated frame follow them on screen and in every export.
- **Regions in the editor:** *Insert › Region* draws a region on the page corner by corner (a double click, Enter or a right click ends the outline; an outline that is no region is refused with the reason, and its corners stay to be continued or dropped with Esc). A region is picked at its outline, its corners are dragged by their grips (a corner that would make the outline cross itself stays where it was), and its *Properties* set its name, type, the structure identifiers it gives and the values of the properties defined with `inherit_from_region`, and list the devices that take its identifiers. Regions are drawn on screen only, with their name and identifiers; prints and exports leave them out.
- **Contact image of devices with a shunt trip or motor operator:** an auxiliary function
  that is no contact was drawn as a normally open contact in the contact image; it now has
  a row with its own symbol. The contact cross leaves it to the tag block, which also lists
  the boxes of the device on other pages (#1038).
- **Deleting symbols with coloured wires:** deleting a symbol (such as a potential arrow) no longer crashes the editor when the page is redrawn with wire colours before the analysis has caught up with the edit.
- **DXF and DWG in other CAD programs (#1023):** the hidden attributes of the symbols
  (`OEC_TAG`, `OEC_SYMBOL`) are on a layer of their own, `OEC_DATA`, that is switched
  off, so that programs that ignore the invisible mark do not draw them. Every text also
  has the position of its baseline, for programs that ignore the alignment of texts:
  device tags and connection point designations are no longer drawn too high there.
- **Moving a section no longer crashes the editor:** dropping a section or a page at another place of the Pages list, moving it there with its context menu or deleting a section there ended the program in projects that draw wires in their colours.
- **STEP models with unreadable faces:** a face of a STEP file that cannot be read is left
  out alone instead of the body it belongs to, and the message of the import names the
  number of such faces and what they are made of in the file (`OFFSET_SURFACE`, …).
  Arcs and tori of a very large radius no longer end the import.
- **Symbol editor with a field or text selected:** the properties column no longer grows over
  the drawing and the edge of the window when a field, a text or a property block is selected (#1027).
- **Terminal blocks in older revisions:** the revisions of older projects (and the baselines they now hold) put their multi-level terminals on blocks too when the file opens, instead of keeping the levels of the strip that nothing reads any more.
- **Question before file format 2026.12.20:** when a project from OpenECraft 0.1.6 or older first has to
  be saved in file format 2026.12.20 (connection numbers, planned connections, further placements or
  auxiliary functions of a device), the editor asks first and keeps the original beside it as
  `<name>.format<N>.bak`. Cancel writes nothing and leaves the project unsaved. In the browser,
  where no copy can be kept, the question says so. On the command line and over MCP such a project
  is written only with `upgrade`, which `--project` and `run_script` now take too.
- **Devices by page type:** cross references, the device list, the numbering of devices, the PLC channels and the single-line
  comparison now go by the type of a page, as the netlist does. A page of a type that is not analysed no longer adds its
  devices, a page of another kind with an analysed type does, and numbering never gives a device a tag that is used on a
  page outside the analysis.
- **Text sizes are ISO 3098 heights:** the size of a text is now the height of its capitals in mm (the nominal height h of ISO 3098), drawn alike on screen and in the SVG, PDF and DXF exports whatever the font; texts print about 11 % larger than before at the same size. DXF texts are imported and exported at their height.
- **Least text height:** the check *Readability of the pages* reports a text below `project.min_text_height_floor` (1 mm) as an error and one below `project.min_text_height` (now 1.8 mm, the smallest size of ISO 3098) as a warning. Qualifiers drawn as part of a symbol (`I>`, the letters of meters) are held to the least height only and keep their sizes.
- **Projects of older versions:** a project made before ISO text heights asks once on opening whether to scale its text sizes to print as before, to scale and round them to 0.1 mm, or to keep the values; one step of the undo history, also the command `upgrade_text_heights`.
- **Project folders written in batches:** an edit of a project folder goes to its operation
  journal at once and to the project files a moment later: after 2 seconds without an edit,
  after at most 10 seconds of editing, and at once on Save, when the project is closed or
  another one is opened. Only the files of the pages that changed are written, all of them
  as one step that a crash cannot leave half done (it is finished when the folder is next
  opened), and a file held for a moment by a virus scanner or sync tool is tried again.
- **History of a project folder:** the changes of the editor and of the command line
  are kept in `history/` of the project folder, which is committed to git: one file per
  computer, editing session and day (the runs of the command line one per day and git
  branch), so two branches merge their history without a conflict. Each file starts with
  the hashes of the files it follows, so a missing or changed file is found.
- **Nothing lost when the program is ended:** a project folder opened after the editor
  was ended before its changes reached the files (a crash, a power cut, a killed process)
  gets them back from its operation journal, also in a command line run. Where git or
  another program changed the files meanwhile, changes of different properties are
  merged; where both changed the same property the files keep their value and a note
  says how many changes of the journal conflict. Changes of an editor that has the folder
  open right now are left to it.
- **Library revision lines:** a change of a project folder that adds, changes, renames or
  removes a library item now appends a line to the folder's `history/`: the item's ID, key,
  new hash and the hash it replaced, with the time, the author, the front end (editor,
  editor assistant, command line, MCP) and the command. Each working copy writes files of its
  own, so git merges of `history/` never conflict; the item files stay as they are, and older
  versions open the folder as before ([#626](https://github.com/nilres/OpenECraft/issues/626)).
- **Library revisions shown:** *Master data › Library items* lists every library item of the
  project with its hash, changed date and number of revisions, and the revisions of the
  selected item (date, author, front end, command, hash and previous hash); the command line
  and MCP tool `library_history` gives the same. Revisions are ordered by their chain of
  hashes, so a wrong clock on one computer cannot reorder them; an item changed outside the
  history (by an older version, a merge or by hand) is named, and `check` of a project folder
  warns of it and of history lines that cannot be read. The name set in *Settings ›
  General* and the command line option `--author` name the author of the revisions instead
  of the login name.
- **Synchronize library… in the editor:** *Master data › Synchronize library…* (desktop)
  compares the library items of the project with those of another project folder or library
  folder by their hashes and histories and lists every item that differs with its case, both
  dates and a choice: items newer in the source and new ones are chosen, an item changed on
  both sides starts at the side with the newer date. *Synchronize* takes the chosen items as
  one undo step and records the sync in the history of the project folder.
- **Library sync that keeps newer items:** the command line and MCP tool `sync_library` takes
  the library items of another project folder or library folder into the project: an item
  newer in the source or new is taken, while one the project changed later, removed, or that
  changed on both sides is kept and reported with both dates (`dry_run` lists it all, `take`
  takes chosen items despite their case). The take records the source's revisions and one
  revision of `sync_library` in the history. The editor's MCP endpoint and AI assistant offer
  `library_history` and `sync_library` for a project folder.
- **Library files edited elsewhere:** a library item file of an open project folder changed, added or removed by another program (a text editor, a copy, git) is read back into the project within a few seconds as one undo step, and the editor names the items; a file that is no valid item is reported and left as it is.
- **Cable cores carry connections:** a core of a cable can be assigned to a connection, marked as spare, and a cable can have shields over all cores, a group of cores or external ones (`assign_core`, `set_core_spare`, `add_shield`, `remove_shield`, `list_cable_cores` on the command line, over MCP and in the Plugins tab); the new check *Cable cores and shields* reports a core whose connection is no longer drawn and a connection carried by two cores.
- **Reimported macros reach the project:** when a newer import of a part's EPLAN
  macro understands more connection points, placing the part again updates its
  symbol in a project that already held the older one, without moving the wire
  ends of the placed devices; a definition edited in the project stays as it is.
- **MCP server:** speaks the stateless MCP revision 2026-07-28 (`server/discover`, cache hints, paginated lists) and still the handshake revisions back to 2024-11-05; naming tools in `OPENECRAFT_MCP_TOOLS` now really limits the server to them, also through `find_tools`, `describe_tool` and `call_tool`; tool results carry structured content, and the editor endpoint checks the `Host`, protocol-version and method/name headers and mints its token from the operating system's random source.
- **MCP server, what changes for agents and scripts:** `OPENECRAFT_MCP_TOOLS=core` now offers the core tools alone; leave it empty for the core tools with the others through `find_tools`. `find_tools` returns 100 tools at a time (`limit`, `offset`, `next_offset`). The answer of a tool is compact JSON and repeated as `structuredContent`. Wrong parameters are named with what is expected ("Parameter path must be string (got number)", "Unknown parameter: x (known: …)"); a value outside a fixed set is `not_found`, a number outside its range `out_of_range`. The editor's endpoint answers refusals as JSON-RPC errors, and a request whose `Host` is not this computer with 403.
- **Ducts and rails on a mounting page of one face:** the size and length of an upright
  duct, rail or busbar are written along it again instead of across its neighbours, and
  the page shows every rail, duct and busbar of the face whole, so the label stays in it.
- **Jumpers on multi-level terminals:** a jumper on an upper level of a terminal block whose designation differs from the bottom terminal's (`1+` of the block `1`) now joins its terminals in the editor's netlist and the checks too, also when the bottom terminal is drawn on another page; before, only a full rebuild of the netlist saw it.
- **The open of a project folder in steps**: with `OPENECRAFT_CACHE_LOG` set, every open
  of a project folder prints how long each of its steps took (listing, reading, decoding,
  normalising). The cache in `.cache/` also keeps what preparing a project for editing
  derives from its files, for later opens to take; a cache of an earlier version is
  written anew at the next open.
- **Pane tabs:** the tabs of the navigators and tool panes show their icon; the active
  tab opens to its icon and as much of its title as the bar has room for, and the title
  is no longer repeated inside the pane (*Edit in table* moved into the pane menu ⋯).
  The navigators of the schematic workspace start wider, so all their tabs fit. Text
  fields, combo boxes and buttons have a thin frame also at rest, so filters and value
  fields stand out in the light and the dark theme.
- **Pane frames:** the panes stand apart as cards on a frame of their own tone, with a
  tab bar of another tone and an accent line on the active tab, in the light and the dark
  theme.
- **Window zones:** the title bar and the ribbon tabs form a band in the tone of the
  pane tab bars, the status bar too; no lines between them.
- **File as a mode of its own:** with a project open, File takes the whole window (the
  ribbon tabs hide until Back or Esc), opens on *Project information*, with its rail in a
  tone of its own and the title of the page in large type.
- **Replace a part in the part selection:** *Part selection…* in the context menu of a device replaces its main part, *Replace part…* beside a part in the Parts tab of the properties that part, and a list in the dialog switches between replacing and adding. The new part keeps the place, the quantity and the functions bound to the old one; the command `replace_part` does the same on the command line and over MCP.
- **EPLAN parts import, tidied data:** manufacturers given by their name (`Siemens`,
  `Phoenix Contact`, `Weidmüller`) become their EPLAN code, so the manufacturer filter
  lists each once, and the search finds parts by the name of their manufacturer too.
  Voltages, currents and powers are written one way (`24`, `24V` → `24 V`,
  `230-480` → `230–480 V`, `DC 24V` → `24 V DC`), single pieces are the quantity unit
  `Piece`, and the series of a part (`P_ARTICLE_GROUPNUMBER`), its EAN and its UL
  certificate are read.
- Parts files written in the Windows code page (Pilz) keep their letters: `Stück` and
  `60 °C` instead of `St?ck`.
- `parts_import --master_data <folder>` takes the definitions of the symbols that
  macros only name from a folder of EPLAN symbol library exports; placeholder objects
  without a symbol (Pilz) and potential connection points are read.
- **Parts server, EDZ uploads:** the web page takes EPLAN Data Portal archives of up to
  10 GB (*Administration › Import parts › Upload EDZ files*) and imports them one after
  the other in the background with `openecraft-cli`, showing the progress of each.
  `--master-data` names a folder of symbol library exports for these imports; the server
  ships no EPLAN data.
- Archives larger than 256 MB are unpacked to a temporary folder and imported in steps of
  2,000 parts files; a step that fails is reported and the import goes on. Their parts
  keep their data sheets (`$(MD_DOCUMENTS)`) and 3D macros as files, as small archives
  already did, and a part merged into a catalog the server lacks is imported without it.
- Circuit breakers (EPLAN product group 194) whose data give only contacts, one function
  for all poles or one per pole, become breakers of their poles (`N1 1 3 5 N2 2 4 6`)
  instead of an empty box; designations the data repeat (`1 2 2 4` for `1 2 3 4`) are
  corrected.
- The folder of EPLAN symbol library exports is a setting of the editor too
  (*Settings › General › EPLAN symbol libraries*); OpenECraft ships no such libraries.
- **Passed potential in every potential column:** the terminal and plug diagrams, the plug pin-out, the cable diagram, the wiring list of the panel and the wiring steps, the production wire list, the connections table, the connection rules and the ERP/PLM exports now show the potential passed on through the poles of a breaker (L1 behind -F3), as the page and the connection list do, instead of the generated net name (N14).
- **Property arrangements by ID:** a placed symbol, the default of a symbol variant and a function definition name their placement scheme by its library ID, so renaming a scheme (new command `rename_property_scheme`) keeps every symbol and default that uses it. Projects of earlier versions, which name the scheme, keep working; a rename turns those names into the ID. `list_property_schemes` gives the ID of every scheme. Drawings do not change.
- **Override levels hold when a property definition is narrowed:** a value stored at a level the definition no longer allows (an object's own value, a project value, a default of a function definition) stops applying, so the shown value is the one the definition allows; the value stays in the project and applies again when the level is allowed again. The properties panel shows such a property like a computed one and marks an own value kept from before, which it can remove; a function definition with such a default can still be changed. `get_properties` on the command line and MCP shows the allowed `levels`, the `inherited` value and the `unapplied` own value of each property.
- **RCBO in your own function definitions:** a function definition of a circuit breaker has the
  field *Residual current release (RCBO)*; the command `define_function` takes it as
  `residual_release`. A definition with it makes its circuit breakers RCBOs in the circuit
  list, the calculations and the distribution board overview.
- **4-pole main switches on the data portal:** the web page of the parts server shows a main
  switch of eight connection points as *Main switch 4-pole*.
- **Report pages after an edit:** a report page split by group no longer goes empty after an edit until the analysis is
  ready, and the device connection list shows the devices of every page that is analysed.
- **Tag of a placed function vs. rename of the device:** a new tag in the properties of a placed function (or `update_symbol` with `tag`) moves only that function to the device of the new tag, with what is set on it; the main function takes the parts and the panel item along, so the part list and the panel layout no longer keep the old tag (#1053). A device left without functions is deleted in the same undo step. Renaming the device in the navigator still renames every function, part and panel item (#1132).
- **Check schemes by ID:** a check scheme has a stable ID; the project names the scheme it uses by it, so renaming a scheme keeps it in use. Projects that named the scheme by its name are resolved once when they open. A scheme copied from a master library keeps its ID and the level it came from (`company` or a standard), so the project checks without the library, and a library sync shows a later change of it as changed.
- Symbol editor: *Copy built-in…* lists the built-in symbols in the tree of the Insert center (symbol set, trade, area, category) with a search, and shows the path and item number of a symbol as its tooltip
- Symbol editor: the list shows the built-in symbols the pages use too (read only, with *Copy into project and edit all N placements*), the number of placements of every symbol, a filter *All* / *Used* / *Unused* and a quick filter of the list (emptied when the pane is left, reset by its button); a built-in symbol leaves the list with its last placement
- Insert center: the symbols a part puts into the project to place it are taken back when the placing ends without placing it, so that looking at parts no longer fills the project with symbols
- Symbol editor: *Copy into project and edit all N placements* on a built-in symbol copies it into the project and draws all its placements with the copy, so that a change shows on them; the copy remembers the built-in symbol it is based on and the Insert center lists it beside that one; placements on released pages and on pages another user of a shared project holds stay as they are and are told; the command `copy_symbol_for_all` does the same on the command line and for AI agents; the Properties of a placed symbol name its key
- Copies of a symbol get a name of their own (`Heating element (copy) 2`) instead of the name of an earlier copy
- Symbol editor: a name another symbol of the same library has is refused (a warning tells it for 3 seconds, in which it can be changed; then, or when the pane is closed, the name is what it was); a project that already has two symbols of one name in a library is told
- **Search direction of terminals and contacts:** a project setting (Left, Right, Up or Down, also at the company, workstation or user level) with an override per page lets a new terminal join the strip of the nearest terminal in that direction, and a contact the device of the nearest function with its letter; while it hangs on the cursor it shows that tag, or `-X?` where it starts a new strip. Without a direction terminals join the strip placed last as before (#1064).
- **Panes of the engineering:** lighting, terminal strips, plugs, PLC, structure, pre-planning, single-line, cables, potentials, connection classes, harnesses and field wiring are divided into cards with their buttons at the top. Wide tables scroll sideways on their own, long panes as a whole.
- **Pre-planning:** the width of the list of segments can be dragged.
- **Master data:** the lists of the macros, the parts, the function definitions and the placement schemes can be made wider or narrower; wide tables scroll sideways instead of being cut off, and the data portal fits into narrower panes.
- **Forms, plugins and help:** their sections are cards, and their bars wrap in a narrow pane.
- **Page tabs:** many open page tabs scroll sideways; *Freeze page* and *New schematic page* stay at the right end.
- **Find:** the found texts take the whole height of the pane, under column headings.
- **Navigators:** the bars of the messages, review, layers, devices, connections and cables wrap or fill the width of a narrow pane; every layer is a card with its settings named, and the layers for new items scroll with the list.
- **Panel layout:** the tree of the enclosures scrolls on its own, so that a long one no longer pushes the devices to place out of the navigator; in a narrow 3D view the row of view buttons and the view cube no longer cover each other.
- **Buildings:** the sections of the pane are cards, its wide tables (levels, shafts, stairs, links) scroll sideways instead of being cut off.
- **Panes of the project and the tools:** reports, revisions, comparison, import preview, change requests, languages, configurator, project template, projects, AI assistant, electrical calculations, simulation, inspection, process, integration, project server and Vault are divided into cards; lists with details beside them have a border to drag, and wide tables scroll sideways on their own.
- **Languages:** the source language of the project can be typed letter by letter; before, the field took the first letter back.
- **Projects › Options:** a condition that cannot be evaluated no longer pushes the columns after it out of line, and its mark says why.
- **Import preview and AI assistant:** the buttons and the input stay at the bottom of the pane, however long the list above is.
- **Properties and page properties:** what is selected stands at the top with its symbol, place and tag; the fields below are aligned in cards, and the sides of the connection points (source or target) open on a click.
- **Settings:** the dialog can be made larger, its pages are divided into cards.
- **Trees:** the entries of a tree are indented a little less, so that narrow panes show more of their texts.
- **Wiring and Mounting:** larger buttons for tablets with drawn icons, the current wire or panel item as a card, and *Export CSV* and *Remove old marks* always in sight below the checklist.
- **Connections and Cables panes from views:** the Connections pane lists the numbering units of the view `connections`, built once per analysis instead of on every frame, and the Cables pane the cables of the view `cables` with their cores from the device index; the views `connections` and `cables` are listed by `list_views` and run by `run_view` (root `wire_unit`, objects `wire:<id>`).
- **Devices pane drawn from a view:** the Devices pane shows the shipped device views (by structure, by type) and draws only the devices on screen, so it stays quick in large projects; an idle frame evaluates no device, and an edit evaluates again only the devices it changed.
- **Further designations on the project server's page:** the devices of a project on the server's web page are listed like in the editor, also under the structures of their further designations.
- **Pages as a view:** the Pages pane draws the shipped views `pages` (by section) and `pages_by_structure` (by the page tree), so `list_views` and `run_view` of the command line and the MCP server list the pages as the pane does, and a view definition can group pages by `page_tree`, `section` and `panel_layout`.
- **Welcome page:** File › Start became the welcome page, a pane beside the page (Help ›
  Welcome page, View › Panes): new and recent projects, the demo and the examples (a line
  each, what they show on hover), the tutorial chapters and what is new, under the logo
  drawn as a part of a schematic. It opens when the editor starts without a project and when the project is closed;
  *Show the welcome page at start* (on the page and in Settings › On startup) switches
  that off.
- **Without a project** the workspace keeps its panes, empty, instead of File standing
  alone; File opens on *Open project* and its Back always returns to the workspace.
- **File › Open project** lists the recent projects by the day they were last opened
  (pinned, today, yesterday, last 7 days, older), with the path and the day, pin and
  remove on each row, a preview of the one pointed at, and the projects of the project
  server beside them.
- **Separator between column and row in cross references:** *Connections › Cross
  references…* has a *Row separator*, so a reference can be written `/3.4B` or `/3.4-B`
  instead of `/3.4.B`; the command `set_cross_references` takes `row_separator`.

## [0.1.6] - 2026-12-13

- **Batches for scripts and agents:** the tool `batch` of the command line, the MCP server,
  the editor's MCP server and its AI assistant runs commands one after another as one change
  (`--steps '[{"command": "set_page", "args": {"page": "1", "description": "Power"}}, …]'`): one undo step, and
  the analysis, the report pages that follow the project and the files of a project folder
  are brought up to date once, after the last command, instead of after every one. When a
  command fails, the whole batch is taken back and the error names the step. Its steps
  are commands of the plugins, not tools of the session such as `undo` or `save_project`;
  allowing a batch in the editor allows the commands in it, not every later batch.
- **Light distributions of luminaires:** a part takes the light distribution its
  manufacturer publishes (EULUMDAT `.ldt`, IESNA LM-63 `.ies`) in the tab *Graphics*
  of the part editor and shows it as a polar diagram with its luminous flux. It is
  stored with the part in the project and on the parts server, which also takes such
  files as attachments of their own kind; the generic lamps of the catalog have one.
- **Lighting of rooms, the inputs:** a room has a use (office, corridor, living room,
  …) with the illuminance it asks for, a working plane, reflectances and a
  maintenance factor; a luminaire on the ceiling can hang below it and turn. They are
  set and listed from the command line, the MCP server and the Plugins tab
  (`list_lighting`, `list_lighting_uses`, `set_room_lighting`, `set_luminaire`,
  `set_part_photometry`, and `import_photometry` for an LDT or IES file). Once a room
  is set up, the check *Lighting: rooms and luminaires* names luminaires without a
  light distribution or outside their room.
- **Lighting of rooms, the calculation:** `calculate_lighting` gives the maintained
  illuminance on the working plane of a room – on average, at the darkest and at the
  brightest point – with its uniformity, whether the room reaches what its use asks
  for, the power per area and, if asked, the value at every point of the grid. The
  light of each luminaire is calculated point by point from its light distribution,
  walls shade it. The light that ceiling, walls and floor send on is calculated too,
  patch by patch, and an inner wall keeps it on its side; the result names the
  illuminance of the walls and of the ceiling as well.
- **Lighting, an area of its own:** *Tools › Lighting* opens the workspace *Lighting*
  with its own tab. The lighting view shows the rooms of a level with their luminaires
  and the illuminance on the working plane as bands of colour, isolines and values,
  with a legend and the value under the pointer. A luminaire on the ceiling is dragged
  to its new place and the map follows; the rooms are calculated in the background,
  the earlier result staying until the new one is there. The pane *Lighting data*
  holds the use, the required values and the reflectances of the room picked or the
  place, suspension and turn of the luminaire; *Lighting results* lists the rooms with
  what is required and reached. `set_luminaire` also moves a luminaire (`x`, `z`).
- **Lighting, all levels and 3D:** *Lighting › Level › All levels* shows the levels of
  the project beside each other, each under its name. *Lighting › 3D* shows the rooms
  in 3D with the illuminance of their ceilings, walls and floors in the colours of the
  same legend; the view orbits, pans and zooms like the layout space, a click picks a
  room or a luminaire and the pointer reads the surface under it. The bands of colour
  on the map follow the light between the points of the calculation instead of the
  squares around them.
- **Lighting, a field of luminaires:** with a room picked, the pane *Lighting data*
  offers the luminaires for the ceiling, and *Arrange* (also in the tab *Lighting*)
  puts the smallest regular field of the chosen one that reaches the required
  illuminance on the ceiling, in one undo step; the luminaires that hang there make way
  for it or stay and count. The number is found by calculating fields of rows and
  columns, not from a table. `estimate_luminaires` gives such a field with what the
  room gets from it and changes nothing, `arrange_luminaires` places it.
- **Lighting, report and example:** the report *Lighting of the rooms (illuminance)*
  lists every room with what it asks for, the average and the smallest illuminance, the
  uniformity, its luminaires, luminous flux and power and whether it reaches what it
  asks for; it can be a report page. The export *Lighting report* writes a sheet per
  room, as PDF pages or below each other as SVG: the floor plan with the map, its values
  and its legend, the results, the basis of the calculation, the luminaires with their
  parts and the note that it is a planning aid (`lighting_report_pdf`,
  `lighting_report`, option `room`). The example project *19 · Office lighting* shows
  an office floor whose rooms reach what their uses ask for, and the document
  *Lighting calculation* describes the area.
- **Lighting, hand-over to DIALux and Relux:** the exports *Rooms and luminaires for
  DIALux and Relux* write the rooms and their luminaires for another lighting program:
  as an STF file (`lighting_stf`, option `room`) with the outline, height, working
  plane, doors and windows of every room, its luminaires at their places and a section
  per kind of luminaire (manufacturer, order number, size, power, luminous flux), and
  as IFC 2x3 (`lighting_ifc`) with the buildings, a storey per level, a space per room
  with the illuminance it asks for and the luminaires with their type. The files name
  no light distribution, and they have not been opened in DIALux evo or ReluxDesktop
  yet.
- **Lighting, furniture and task areas:** a room takes furniture for the lighting
  calculation: desks, shelves, partitions and machines as boxes that shade the light
  and reflect it (*Lighting › Furniture*); the cabinets that stand in a room count
  without being drawn again. A task area (*Lighting › Task area*) is a rectangle where
  the light is calculated on its own: it has to reach the illuminance and uniformity of
  its use, the band of 500 mm around it the next lower step. On a piece of furniture it
  lies on its top and moves with it. Both are drawn in the lighting view, from above and
  in 3D, picked, dragged and set in *Lighting data*; *Lighting results*, the report and
  the sheet of a room list the task areas with what they ask for and reach. From the
  command line: `add_furniture`, `set_furniture`, `delete_furniture`, `add_task_area`,
  `set_task_area`, `delete_task_area`. The example *Office lighting* is furnished.
- **Lighting, glare:** the lighting calculation rates the glare of the luminaires with the
  unified glare rating (UGR): at observers (*Lighting › Observer*: a place, the height of
  the eyes, a direction of view) or, in a room without any, at assumed seats on a grid,
  which *Lighting › Glare* shows. The rating of a room is that of its worst seat and has
  to keep to the limit of its use (an office 19, a corridor 28) or to a limit typed for
  the room; a room above it does not reach what it asks for. Luminaires hidden by
  furniture do not glare; a room whose luminaires have no light distribution or a
  luminous area outside 0.005 to 1.5 m², or that is lit by way of the ceiling, is named
  as not rated. The lighting view draws the observers with their rating, *Lighting
  data*, *Lighting results*, the report (column *UGR*) and the sheet of a room have it.
  From the command line: `add_observer`, `set_observer`, `delete_observer`,
  `set_room_lighting --ugr_limit`, and `calculate_lighting` gives the rating. The
  panels of the example *Office lighting* got a low-glare cover, an observer sits at
  every desk, and its meeting room does with four panels.
- **Lighting, emergency lighting:** the lighting calculation knows the rooms in emergency
  operation, with only the luminaires that shine when the mains fail: a part says so in
  its technical data (`Emergency luminous flux: 250 lm` or `10 %`, the emergency light of
  the catalog has it), or a luminaire gets an *Emergency unit* in *Lighting data*.
  *Lighting › Escape route* adds a route to the level of the room picked; its points are
  dragged in the lighting view, a double click adds one. A route has to keep 1 lx on its
  centre line and half of it on its middle band, its brightest point at most 40 times
  its darkest, with an emergency luminaire within 2 m of its exit, its bends and the
  doors it passes; a room marked *Open area* 0.5 lx on its floor, a *High-risk task
  area* a tenth of its illuminance, at least 15 lx. *Lighting › Emergency* shows the
  rooms in emergency operation on a scale of its own, *Lighting results* and the report
  list routes, open areas and high-risk task areas, and the new check *Emergency
  lighting* names what does not reach its values. The values are commonly published
  ones: a planning aid, not a verification according to a standard. From the command
  line: `add_escape_route`, `set_escape_route`, `delete_escape_route`,
  `calculate_emergency_lighting`, `set_room_lighting --open_area`, `--high_risk` of the
  task areas and `set_luminaire --emergency`. The example *Office lighting* got
  emergency units, an open area and an escape route to its entrance.
- **Lighting, daylight factor:** the lighting calculation knows the rooms by day: the
  daylight factor on the working plane, the light an overcast sky gives through the
  windows in the outer walls and the roof windows, in percent of the light outside,
  with the light the surfaces of the room reflect and the shade of the furniture. A
  window lets through what its glass does (0.7, or `Light transmittance` in the
  technical data of its part, or a value typed in *Lighting data*) less its frame
  (0.3, `Frame share`) and the dirt on the glass. A room asks for the daylight factor
  of its use (2 % where people work) or for one typed among its inputs and has it when
  half of its working plane reaches it. *Lighting › Daylight factor* shows the rooms by
  day on a scale of its own, *Lighting results* and the report list the daylight of
  the rooms that ask for one, and the new check *Daylight* names a room with a typed
  daylight factor it does not reach. Glass reflects less than its wall under the
  luminaires too. The values asked for are commonly published guide values: a planning
  aid, not a verification according to a standard. From the command line:
  `calculate_daylight`, `set_glazing`, `set_room_lighting --daylight_factor` and
  `--glass_dirt`. The example *Office lighting* got bands of windows that give its
  office and its meeting room their daylight.
- **Lighting, daylight from outside in:** by day the buildings of the plot stand around
  a room: the outer walls and tops of the other rooms and the roofs with their
  overhangs hide the sky, send back part of their light and shade the ground. The
  opening of a window is as deep as the outer walls of its room are thick (*Outer
  walls* in *Lighting data*, 300 mm, `set_room_lighting --wall_thickness`; a roof window
  as deep as its roof), which hides part of the sky from the points beside it: the
  daylight factors are lower than before. With nothing picked, *Lighting data* holds
  the daylight of the plot. With its *Median illuminance outside* – what half of the
  daylight hours of a year reach at the place – a room whose use asks for daylight asks
  for the daylight factor that gives 300 lx at it. *Lighting › With daylight* shows the
  rooms with their luminaires and the daylight together at the *Illuminance outside* of
  the plot (10 000 lx under an overcast sky). From the command line: `set_daylight`,
  `calculate_with_daylight`. The office of the example *Office lighting* got a window
  in its side wall and the example a median illuminance outside of 13 900 lx.
- **Lighting, sun and skies at a moment:** *Lighting › At a moment* shows the rooms by
  day at one moment, in lux: under the sun where it stands on that day at that time,
  and under a clear, a partly cloudy or an overcast sky. The sun shines through the
  windows as a beam; the patches of sunlight on floors and walls are outlined on the
  plan and in 3D, shaded by the sides of the openings, the buildings and the roofs of
  the plot, and glass lets less light through the flatter it comes in. *Lighting ›
  Moment* sets the month, the day, the time with a slider through the day, the sky and
  the time zone, and says how high the sun stands and when it rises and sets. The
  place is the latitude, the longitude and the north of the reference point of the
  plot. *Lighting data* says of the room picked what it has at the moment and for how
  many hours of the day the sun shines into it; the report of a room has a note of it.
  The check *Daylight* warns when a moment is set and the plot has no place. From the
  command line: `set_daylight --month --day --time --sky --zone`, `sun_position`,
  `calculate_daylight_at_moment`. The example *Office lighting* stands in Berlin with
  the windows of its office to the south, shown on a clear morning in March.
- **Lighting, blinds:** a window that looks to the sky can have a blind for the daylight
  at a moment: a fabric with its transmittance and the share that is openings, or
  slats with their width, distance, tilt and reflectance, lowered from the upper edge
  of the window as far as it is. The part a blind covers lets the sun and the sky
  through only as the blind does – between flat slats of 25 mm at 20 mm the sun passes
  below 39° – and scatters the rest of what it passes up and down into the room; the
  patches of sunlight end where a blind that lets no sun through begins. *Lighting
  data* lists the windows of the room picked under *Blinds* with common blinds to
  choose and their values, *Lighting › Blinds* sets them for all windows of the room,
  and the blinds that are lowered are drawn on the plan and in 3D. The daylight factor
  is calculated without blinds. From the command line: `set_blind`. The office of the
  example *Office lighting* has venetian blinds half lowered at its windows to the
  south.
- **Lighting, a year of weather:** the daylight of the rooms over a year. *Lighting ›
  Weather* reads a weather file (EPW) of the place or makes a year up of typical days,
  and the rooms are calculated for every hour of it: the sky of each hour by the
  all-weather model of Perez, the room once for each of 145 patches of the sky.
  *Lighting › Daylight autonomy* shows at each point of the working planes the share of
  the hours of use in which the daylight alone reaches the required illuminance,
  *Lighting › Hours of sun* the hours of the year the sun shines on it. The pane
  *Daylight over the year* lists the rooms with their daylight autonomy, their hours
  too dark (below 100 lx) and too bright (above 3000 lx), their hours of sun and the
  hours their blinds are down, and shows every hour of the year of the room picked. The
  blinds of a room are as set in the hours in which the sun shines on its working
  plane and raised in the others, or stay as set all year; the hours of use follow the
  use of the room. A year is calculated in the background and kept until the room by
  day or the weather change. From the command line: `import_weather`, `set_weather`,
  `calculate_daylight_year`. The example *Office lighting* has a year of typical days.
- **Lighting, glare from the windows:** the daylight glare probability (DGP) at the
  observers of a room, or at assumed seats, for the daylight at a moment – from the light
  at the eyes and the windows, the blinds and the sun seen from there – with its class,
  imperceptible, perceptible, disturbing or intolerable, in *Lighting data*, in the
  lighting view below each observer and on the sheet of the room in the report. Over a
  year of weather each seat gets the share of its hours of use with disturbing glare, in
  the pane *Daylight over the year* and in *Lighting data*. Lowered blinds lower it. From
  the command line: `glare` in the answers of `calculate_daylight_at_moment` and
  `calculate_daylight_year`.
- **Export profiles:** an export can be kept with its settings for one target as a profile of the project: the export, the language, its parameters and the characters the target accepts in names, such as PLC tags of at most 24 characters for STEP 7. File › Export lists the profiles of the project; `export` takes `profile`, and `set_export_profile`, `list_export_profiles` and `remove_export_profile` keep them. The PLC exports write their tags in the characters of the profile and list the names they changed.
- **Foreign keys:** a project remembers the ID another system (EPLAN, an ERP, a PLC exchange format) gave each of its objects, so that a later import can find the object again. The command line and MCP list, set and remove them (`list_foreign_keys`, `set_foreign_key`, `remove_foreign_key`), every change can be undone, and the check *Foreign keys* lists keys whose object was deleted.
- **Import into the open project:** `import_into` (command line and MCP) reads a file of another system, such as a device list as CSV, into the open project. It matches each record by its foreign key, else by the device tag, lists what would be added and changed (old and new value) and what cannot be matched for sure, and changes nothing until it is run with `dry_run` false; then the whole import is one undo step and the new devices remember their ID. Plugins can add such imports (`Registry::merger`, request `merge`).
- **Import preview in the editor:** File › Import › *Import into open project* reads a file of another system, such as a device list, and shows row by row what it would add and change, with old and new values and the rows that cannot be matched for sure. New and changed rows are ticked; only the ticked ones are imported, as one step that can be undone. The preview is made again when the project changes while it is open. `import_into` takes `only` with the device tags to import.
- **Import schemes:** a file of another system whose columns have other names, such as an ERP list with *Kennzeichen* and *Materialnr*, is read with an import scheme of the project: which column holds the device tag, the ID and each field, each with a conversion (such as adding a `-` in front or upper case), and what happens to a device of that system the file no longer names (leave it, list it, or propose to delete it; a deletion is done only when its row is ticked). The import preview chooses and edits schemes and shows which columns were found; `import_into` takes `scheme`, and `set_import_scheme`, `list_import_schemes` and `remove_import_scheme` keep them.
- **ERP/PLM and AutomationML imports with foreign IDs:** an AutomationML file of the PLC hardware opens in the import preview first and shows the stations, bus systems and modules it adds or changes, then *Import all* makes it one undo step; each module remembers its AutomationML ID, so a card whose device tag changed here is found again instead of added twice (`import_automationml` takes `dry_run`). The ERP, PDM and PLM import answers with the same rows (`rows`) and remembers the document numbers of the pages as foreign keys, so a page renamed or moved since is still found by its number.
- **Stable IDs in exchange files:** every new project gets an ID of its own, and the objects of a project keep the same GUID in exchange files, also when they are renamed. The new export *Device list (CSV)* writes the devices with these IDs, so a list edited elsewhere comes back through the device list import and changes the right devices; a device deleted since is reported. The AutomationML export gives each module the GUID of its device, and an import finds a renamed card by it.
- **Settings levels:** a setting now comes from the program default, the company, the
  workstation, the user or the project, and the most specific level wins. The first one
  is the warning per line for moved devices (*Settings › Wire crossings*): it shows the level its
  value comes from, *Reset to level above* removes the project's value and *Use as my
  default* keeps it as the default for every project on this computer that has no value
  of its own. Commands: `list_settings`,
  `get_setting`, `set_setting`, `reset_setting` and `set_setting_level`; the company file
  is named by `OPENECRAFT_COMPANY_SETTINGS`. Projects saved before keep their warning
  setting ([#600](https://github.com/nilres/OpenECraft/issues/600)).
- **Readable tags on mounting pages:** the tags of the devices on a mounting page are
  printed without the location of the enclosure (`-ADI1` for `+1E62-ADI1`), at least
  2 mm high on paper. A tag that still does not fit the width of its device, such as
  those of a row of 15 mm modules at 1:10, is replaced by a number on the device, and
  a legend beside the views lists the numbers (the numbers of neighbouring devices
  take turns on three heights). The layout view of the editor is unchanged
  ([#343](https://github.com/nilres/OpenECraft/issues/343)).
- **Links of parts and catalogs:** a part has a list of links to the manufacturer's
  pages and files besides its datasheet (new tab *Links* of the part editor): product
  page, manual, certificate, drawing, 3D model, EPLAN data (EDZ), device description
  (GSD, ESI), download page. The files stay on the manufacturer's site and are always
  current; the part details, the data portal and the parts server's web page open them
  in the browser. Catalogs of the parts server have links too (the manufacturer's
  download pages), edited in the parts manager and on the web page. The bundled
  catalogs link their parts to the manufacturer's product pages. Links are exchanged as
  the CSV column `Links`, BMEcat documents and EPLAN's external documents (#393).
- **Second page:** *View › Second page on the right*, *Second page below* and *Second
  page in new window* (also in the menu of a page tab) show a second page of the project
  beside the page or on another monitor, with its own page tabs, zoom and selection. The
  page clicked last is the one the ribbon, the keys and the properties work on; the
  other one marks the symbols of the devices selected in it, so the coil on one page
  shows its contacts on the other. Copy on one page, paste on the other. *Freeze page*
  (the pin beside the page tabs) keeps a page where it is: cross references and jumps
  from the navigators then open their target in the second page (#397).
- **Wires into the cable ducts in the 3D view:** where wires laid side by side along
  the mounting plate ran higher than routed (several from one row of connection points,
  or two on one terminal) while the way down to a cable duct moved nearer to it, a
  wire came down through the edge of the duct's cover instead of through its slots.
  Each lane is now checked as far as it runs with the lanes before and after it, and
  the cover of a duct is in the way like what is above it. A duct too full for its
  wires draws their rows closer together inside it instead of stacking them out through
  the cover; its fill tells that it is over-full.
- **EPLAN project export import (.epj):** *File › Import › Import project of another program…*
  (in the editor also *File › Open*) and `import_project` read a project export of EPLAN as a
  project of its own: its schematic pages in order, each on the sheet of its form and scale,
  with the devices drawn with the symbols the export defines, the drawn lines, circles and
  texts, and the automatic wires. Devices are tagged by their designation, with the `=` and
  `+` texts of the structure box they lie in. The page structure is not imported, as the
  export does not link its numbers to the structure texts: the same tag under the same page
  structure is one device (its first function the main function, the others auxiliary), a
  tag reused under another structure is left untagged and counted.
  One broken page does not stop the import; what is left out is named (#403).
- **Highlight device:** selecting a device highlights all its functions on every page:
  select a contactor coil and its auxiliary contacts are drawn highlighted wherever they
  are, also on the pages opened afterwards. Selecting another device moves the
  highlight; selecting it in the panel layout, the 3D view, the bill of materials or the
  PLC overview does too. *View › Highlight device* switches it off and on (#422).
- **Cross references of PLC cards (#424):** PLC inputs and outputs refer to the main
  function of their card (a PLC box or black box with the same tag, such as an own
  symbol of the whole card) and that main function lists them in its tag block, as a
  main function lists its contacts; the references are links to their pages and are
  also in `list_cross_references`. Points of a card without such a symbol refer to
  nothing, as before.
- **Function texts of PLC inputs and outputs (#424):** the PLC inputs and outputs of the
  library show their function text, which they did not draw before. It is in their tag
  block, left of an upright point, placed like that of the other symbols: clear of the
  neighbouring symbols, dragged by hand, and with *Property placement* in the properties
  for further texts such as the symbolic address. The card tag and the address stay in
  their fields where they were. A symbol that writes the device tag in a field of its
  own no longer repeats it in its tag block.
- **Replacing a placed symbol (#424):** `update_symbol` with `symbol` draws a placed
  symbol with another symbol of the library, for example a PLC input of the library
  with one of your own. Its device tag, designation (PLC address, terminal number),
  function text, connection point designations, placed properties and parts stay, and
  the wires at its connection points follow those of the new symbol in their order;
  connection points it does not have leave their wires open. A library symbol keeps
  the scale of the old one. A function definition that does not fit the new symbol is
  cleared. Potentials, interruption points, junctions and graphics are only exchanged
  with their own kind; device boxes and symbols whose library symbol is missing are
  not exchanged. In the editor the command is in the *Plugin commands* pane.
- **Wire list (panel routing) shows every wire number**
  ([#465](https://github.com/nilres/OpenECraft/issues/465)): the connections not routed
  (device not placed, no way into the other enclosure) kept an empty *Wire no.* column.
- **Closing a pane's window closes its panes:** the close button of a window opened
  with *Open in new window* put its panes (the symbol editor, say) back into the main
  window as tabs. They now close, like with the close buttons of their tabs; the page
  still goes back into the main window (#469).
- **The editor asks before it upgrades an older project:** opening a project of an older file format (File › Open, recent projects, the project database, a project window, the vault, a project folder or split project) asks first; Cancel keeps the open project as it was. On the desktop, Upgrade keeps the original as `<file>.format<N>.bak` (a project folder or split project as a copy of its folder; `<file>.format<N>.<k>.bak` when that name holds another original) and opens the project; if the original cannot be kept, the project is not opened. An archive or a vault file stays as it is, and in the web editor the question says when saving writes over the original. At start-up, the recovery copy of the last session asks the same before it stays attached to a file or folder of an older format. The project database tells when a project file cannot be read ([#512](https://github.com/nilres/OpenECraft/issues/512)).
- **Several views on a model view page:** a model view page now holds several views of
  the enclosure side by side at one scale, such as a front view with its overall
  dimensions and an isometric view on one A3 sheet, so the printed documentation shows
  the built panel. Each view looks from the front, the rear, the left or right side, the
  top or isometrically, shows the doors closed or leaves them out, can dimension the
  overall width and height and can be placed at a point of the page. The page takes its
  scale from the page properties (or fits the views), and *Whole line-up* draws the
  enclosures bayed with the enclosure beside it. Commands: `set_model_view` and
  `set_page --lineup` ([#535](https://github.com/nilres/OpenECraft/issues/535)).
- **Reference drawings:** the DXF or DWG of another trade – the architect's floor plan,
  the HVAC layout – lies faintly under a page or a building level (*Insert › Reference
  drawing…*), linked to its file and kept as an embedded copy, placed by its origin at
  the page's scale; its layers are shown, hidden and printed on their own. The editor
  notes when the file changed, *Reload* reads the new revision and keeps the placement.
  The DXF / DWG export writes a page in the coordinates of its reference drawing for the
  other trade (option `reference`, with the drawing itself: `with_reference`); the
  command line and MCP server have `add_reference_drawing`, `reload_reference_drawings`
  and the commands of the Sheets plugin (#562).
- **Thick wires beside cable ducts in the 3D view:** where a wire from a terminal just
  beside a cable duct had no room for its ferrule and its bend before the duct, the
  corner behind the ferrule was moved on through the duct's slotted wall into the duct,
  and the wire stood up there through the wires laid along that wall. That corner now
  moves on only where it also keeps out of the inside and the slotted walls of the
  cable ducts; otherwise its bend is tightened
  ([#584](https://github.com/nilres/OpenECraft/issues/584)).
- **Project maintenance:** `compress_project` lists and, with `dry_run` false, removes in
  one undo step what the project no longer uses (parts nothing names, unused structure
  identifiers, translations, property arrangements and unknown property values); what a
  revision shows stays. `remove_resolved_state` drops accepted check messages no finding
  matches any more, and `reorganize_project` rewrites a project folder in the current
  layout after keeping a copy beside it. The editor offers the first two under Project
  data › Project maintenance ([#600](https://github.com/nilres/OpenECraft/issues/600)).
- **Fixed:** removing the unused parts of the project (Parts, and `compress_project`)
  kept only the parts of devices and removed those of enclosures, mounting rails, ducts,
  cable glands and cables; it now keeps every part the project names.
- **Numbers that are not finite are refused:** a value of a number or quantity property that is no finite number (`NaN`, `inf`, a number too large) is refused, and so are such bounds of a property; the text offsets (`dx`, `dy`) of `place_property`, `arrange_symbol_text` and `edit_property_schemes` must lie between -1,000,000 and 1,000,000 mm
  ([#602](https://github.com/nilres/OpenECraft/issues/602)).
- **Simulation, manufacturing and grid commands as one undo step each:** the commands that set simulation scenarios, motions, the PLC program and its options and the one that generates a meter cabinet project are each one named undo step that keeps the ids of what they change. `grid_operators`, `grid_requirements`, `export_grid_profiles`, `module_fill`, `plan_meter_cabinet`, `cnc_program`, `copper_bar_program` and `export_enclosure_configuration` are offered as reads that change nothing. A number too large to be kept (such as `1e39`) is refused with "is too large" in the answers of the meter cabinet wizard (also of `new_project`) and in the number parameters with a range, such as the start of `place_copper_bar`; a tool size of `set_cnc_machine` that is no finite number (`NaN`, `inf`) is refused, and in production feedback and enclosure configurations such a value is not taken as a number. `generate_meter_cabinet` refuses to replace an open project whose objects repeat an id and says to repair it first (Verify project, `check_project_data` with `repair`)
  ([#606](https://github.com/nilres/OpenECraft/issues/606)).
- **Changes of other programs found more reliably** ([#609](https://github.com/nilres/OpenECraft/issues/609)):
  a split project (`.oecp`) now also notices an edit of the same size made in the same
  time step as its own save, and a linked file whose target changed or is gone; its
  saves write into the target of a linked file instead of replacing the link. Its stamps
  of an older version are compared once at the first save, and an older version reading
  the stamps of this one compares every file instead of trusting them. A project folder
  records BLAKE3 hashes in `journal/folded.json` beside the SHA-256 ones, so an older
  version still sees only the files really changed, and keeps links when it saves;
  reading a project writes nothing into its folder.
- **Function definitions for user symbols:** a user symbol, or a copy of a built-in one, now offers every device function definition (fuse, circuit breaker, main switch, contactor coil, motor, …) in its properties instead of only the generic function, a user contact symbol every contact; the one picked says what the symbol does, so a user fuse switches in the simulation (#639).
- **Symbol editor resizes:** the drawing area takes all the room the window gives it
  instead of staying small, and the boundary between it and the Properties column can be
  dragged (the width is remembered). The zoom to fit a symbol uses the size of the
  drawing area.
- **Project folders open faster the second time** ([#658](https://github.com/nilres/OpenECraft/issues/658)):
  after opening a project folder to edit it, or writing it whole (`save_project` of the
  command line, a conversion in place), the published builds (built with a build ID) keep
  the project they read in `.cache/` inside the folder. The next open takes the project
  from there when no file changed since, instead of reading and converting every file; a
  file changed by git, another program, another user or an edit in the editor, a cache of
  another version or build, a copied or damaged cache are all noticed, and the files are
  read as before. A change made in the editor does not update the cache yet, so the first
  open after a change reads the files and keeps them again. An older format and a tool
  that only reads a folder (a comparison, a project template, a subproject, a conversion
  into another file) keep no cache. The cache can always be deleted, is ignored by git
  (`.cache/` holds a `.gitignore` of its own; no tracked file is changed for it), keeps a
  file per user, so users of a folder on a share do not write over each other's, removes
  the files of other users not written for 30 days, and never goes into an archive or
  backup. *Help › About OpenECraft* shows
  the build of the program (the commit for the published builds).
- **Parts search index:** a project folder keeps a search index of its parts in `.cache/parts-index.json`, written when its parts are first searched (also by `parts_search`, which otherwise changes nothing); it is rebuilt when missing or damaged, and only new or changed part files are read again. The `parts_search` of the command line and MCP without a parts server (or with `--local`) and the text filter of the project's parts in the parts pane use it, with the same hits. `.cache/` ignores itself in git (its own `.gitignore`).
- **Check for part numbers that differ only in case:** the new check `part_number_case` warns about part numbers of the project such as `SIE.3RT2015` and `Sie.3rt2015`.
- **Standards in order:** a project lists its standards in order (`set_standards --order
  "acme, nfpa"`), and its plot frames, 3D macros, page templates and plot style table are
  looked up in the first standard that has their key, down to General; a kind can have a
  list of its own. `copy_library_item` and `remove_library_item` put items into a standard
  of the list or take them out, `pin_library_item` keeps an item with a standard of its
  list whatever stands in front of it, `resolve_library_item` shows where an item comes
  from and `list_standards` shows the lists, the pins and how many items each standard
  holds. An item a standard shadows is not edited in the project, an import of company
  forms or page templates leaves such items out and names them, and a change of the list
  that would leave pages without their plot frame is refused, naming the pages. Comparing
  two projects shows a difference of their standards, which can be taken over. A new check
  lists the used plot frames taken from a standard further down the list than the first
  that has their kind. A project without a list is General alone and behaves as before;
  one whose standards hold items is written in file format 9, which older versions
  refuse; a shared project changes to it only while no one else has it open.
- **Copy pages and objects between projects:** *Home › Copy to project* copies the selection of the page, or the current page without one, into another project open in a window of its own (the selection onto the page shown in that project's window, where it was on its own page); right click on a page in the page list › *Copy to project* copies that page; a page dragged from the page list onto the window of another project, where that window lies on top, is copied there. The copies get new IDs and are drawn in the target's standard: its own symbols, parts, plot frames, title blocks, report schemes and layers of the same name are used, only what it lacks comes along; device, strip, plug and cable tags taken in the target get the next free ones, the same for all copied pages, and the note names the one that changed or counts them; wires keep only their fixed numbers, the others stay empty until *Number wires* is run in the target; content of project options stays in its option, a PLC card joins no other station of the same name in the target (its station comes along with its bus system and controller), and the property definitions the copies use come along; the source stays as it is. Not for pages of the panel layout and of buildings, and no drag while the page list is grouped by structure. The command line copies pages from another project file with `copy_pages_from_project`.
- **Verify › Repair and Insert subproject:** *Repair* now gives reference drawings that share an ID new ones (before, it reported them renumbered and left them); inserting a subproject gives its reference drawings new IDs and counts the cables named on connection definitions among its tags, so that none of them takes a tag of the project.
- **Project creation, opening and copying (F01.5):** a project file or folder dropped onto
  a window replaces the project of that window (after the questions about unsaved changes
  and an older format; the file of another program an importer reads too). In the browser
  only files can be dropped and *Save* downloads a dropped project again; on Linux dropping
  needs X11 or XWayland until the window library supports it under Wayland (start the
  program with `WAYLAND_DISPLAY` unset, the Flatpak with `flatpak run --nosocket=wayland
  --socket=x11 io.github.nilres.OpenECraft`). *File › Copy project…* saves a copy under
  another name holding the whole project, the project without reports, the header data
  only or the header data with the interactive pages; the project database copies the
  selected projects into a folder with the same choice, and `copy_project` does both on
  the command line. The copy of a project folder keeps its models (an entire copy its
  history too); the copy of an archive is dated the day of the copy and its comment says
  whose copy it is. Files and folders named after a project (*Save as*, exports, the
  vault, subprojects, new project folders and copies) are now named after it with `_`
  only in place of the characters file systems refuse and of `;`
  (`\ / : * ? " < > | ;`), without dots or spaces at the start or end: `Line 1 (A&B)` is
  saved as `Line 1 (A&B).oec`, no longer as `Line_1__A_B_.oec`, and a dot in a name is no
  extension (`Line 4.2` becomes `Line 4.2.oecproj`). A name given to a copy on the command
  line is refused with a list of such characters. The recent projects show the day they
  were last opened and how they are stored, and can be pinned to the top of the list. A
  project started from a template asks for its creator and date (filled with the
  template's creator, otherwise the user's name, and today; left blank, the template's
  creator and today), and the templates used lately come first; `new_project` takes
  `--creator` and `--date` (#696).
- **View back and forward:** *View › History › View back* (`Alt+Left`) returns the page
  editor to the view before the last fit, jump to another page, found item or cross
  reference, or before the last zoom or pan (one step for every pause);
  *View forward* (`Alt+Right`) goes the other way. Going back to a view of another page
  shows that page again. After a frozen page sent a jump to the second page, they step
  through the views of the second page until another page pane is worked in. The last
  50 views are kept while the project is open; they are not saved and not undone
  ([#740](https://github.com/nilres/OpenECraft/issues/740)).
- **Text fields keep their editing keys:** while a text field has the keyboard, the
  keys it edits with (`Ctrl+Delete`, `Ctrl+Backspace`, `Alt` or `Ctrl` with an arrow,
  `Home` or `End`) stay with it, whatever command they are bound to: `Ctrl+Delete` no
  longer runs *Delete completely* on the selected devices there.
- **Device tags by place:** new devices can get their tag from where they are placed, e.g.
  `-Q09.2B` for a breaker on page 9, column 2, row B (*Devices › Device tags…*, commands
  `device_tags` and `next_device_tag`). The format can differ per identifying letter, can pad
  the page with zeros (`{page:2}`), and a second device in the same place gets `.2`; contacts
  keep the tag of their device, and moving a device never renames it. Existing projects keep
  their letters and counter until the format is switched on.
- **Counters of automatic numbers:** the numbers given to new devices and cables are counted in
  the project, so a deleted device's number is not given again unless *Fill the gaps of deleted
  devices* is chosen; undo takes a number back, and every tag given automatically is marked in
  the history. Device numbering formats accept a least width too (`{page:2}`).
- **Designation side of a connection point:** a symbol of your own can name the side its connection point designations are tried on first (symbol editor, *Designation side*; command `set_pin_designation_side`), so 1, 3, 5 and 7 of a four-pole breaker stay in one row. The side turns and mirrors with the symbol, a side chosen on a placed symbol comes first, and other texts or wires in the way still push a designation aside (#744).
- **Breakers, RCBOs and switches for distribution boards:** the IEC symbol library has a
  4-pole thermal-magnetic circuit breaker, RCBOs 1P+N, 2P, 3P+N and 4P (the switched
  neutral drawn without the breaker cross, its pins N / N'), 4-pole disconnectors and
  switch-disconnectors (also lockable) and rotary operated switch-disconnectors with 1 to 4
  poles. An RCBO is the residual current device of its own circuit in the circuit lists,
  the inspection report and the distribution board overview.
- **Swiss terminals and socket outlets:** a symbol set *CH (Switzerland)* draws the
  terminal, the PE and N terminals and the terminal with four connection points with a
  square outline; they work like the IEC terminals in terminal strips, numbering and
  reports. The generic catalog has the Swiss socket outlets of SN 441011 (types 13, 23,
  15 and 25, flush-mounted) and the service outlets T13 and T23 for the mounting rail,
  on the generic socket outlet symbols (#747).
- **Sector shape:** *Insert › Graphics › Sector* draws the pie of a circle from its
  centre, start point and end point, closed by the two radii. It can be filled, its
  grips move the start and the end, its radius and angle are typed in its properties
  (arcs take a typed radius too), and it looks the same on screen and in the PDF, SVG
  and DXF export (filled as triangles in DXF). A sector is stored as an arc: versions
  before this one show it as its arc and turn it into an arc for good when they save.
  Shapes now keep fields of newer versions when they are saved (#768).
- **Mirrored arcs:** arcs in a macro placed mirrored now run the mirrored way round;
  they were drawn on the wrong side before (#768).
- **Part details no longer push their window off the screen:** long values, accessory
  descriptions and file names in the details of a part (data portal, EPLAN Data Portal,
  part selection), in the file list of the part editor's Data portal tab and in the
  files of a part in the parts manager wrap or are shortened, so the window keeps its
  size and its close button stays on the screen; the buttons beside a file stay in the
  row. The part selection is bounded to the screen like the floating panes
  ([#774](https://github.com/nilres/OpenECraft/issues/774)).
- **Protected pages, functions and devices:** the command `set_protection` protects a page,
  a function or a device. A change to a protected page or function, or deleting it, is taken
  back with the reason; a protected device keeps its parts and its functions. A protection
  set by an automatic change never lifts one you set yourself.
- **Property validation:** a value outside the bounds of its property or not matching its
  pattern is refused with the limit it breaks, in the properties panel, the command line
  and MCP; a property can be protected (*Read only*: only imports, scripts and plugins
  change it; *Locked*: nothing does) in its definition (roadmap 2.36).
- **Undo after a new section:** undoing *New section* (or anything else that removed the page on screen) from the ribbon no longer crashes the editor; the page shown moves to the last page that is left.
- **Connection point designations on terminals:** the *Connection points* field of the
  properties is shown for terminals too, so their clamps can be named `a`, `b`, `c`,
  `d` as in other tools; the designations are drawn at the ends of the terminal's
  leads like those of contacts (#796).
- **Wiring and mounting workbench:** the current wire or item, its details and its buttons are written in the text sizes of the other panes instead of extra large print.
- **Short circuits in the simulation:** a path without resistance between two potentials of different voltage, or across a power supply or a transformer, is told as a short circuit with the devices that make it (a push button between two phases, a contact from +24V to 0V, a device with a fault), and these devices are shown in magenta while it lasts; the command line lists them in the state of `simulate` (#812).
- **Names of turned potentials:** the name of a potential symbol turned on its side now starts beside the symbol and runs away from it instead of being centred across its triangle and conductor; other centred texts above or below a symbol do the same (#818).
- **Interruption points incoming or outgoing in a chain:** with the cross references of
  interruption points running from page to page (chain), a point can be made incoming or
  outgoing whatever its arrow (*Direction in a chain* in its properties, or the property
  `function.interruption_direction` from the command line), so rows drawn with every arrow
  pointing in the direction of the flow refer only to the point they continue at.
- **Potential through protective devices:** the wire after a circuit breaker, fuse, residual current device, motor protection switch, overload relay, main switch or main contacts takes the potential before it (L1 stays L1), with its wire colour and cross-section, when it has no potential of its own; a function definition can switch this off or on (*Potential continues through the poles*, `define_function pass_potential`), and values set by hand on such a branch are not reported as differing from the potential (#822).
- **Short tags take the page's structure on the command line:** a tag like `-F2` given to `place_symbol`, `place_part` or `update_symbol` is completed with the location and function of the page or of the structure box at the point (`+MP-F2` on a page at `+MP`), like an automatic tag, a device box's tag and a tag typed in the editor; two `-K1` on pages with different locations no longer merge into one device.
- **Colours of cable cores:** a wire that becomes a core of a cable keeps the colour of its potential when the cable names no colours for its cores, takes the colour of its core when it does (`BN`, `GNYE`, …) and the cross-section of its cable; the other wires of the same potential keep their own colour and cross-section. Before, all of them lost both.
- **A wire keeps its own colour and cross-section:** a value set on a wire wins for that wire. A value set on another wire applies only to the wires drawn joined to it or continued through interruption points. It no longer reaches wires of the same potential that start at another potential symbol, on the same page or on another page. Those wires take the potential's value. The wire lists and the other connection reports take a connection's values from the wires at its ends. The check reports a value that differs from the potential definition on every branch, not just the first one (#825).
- **Page names without a dot after the section:** the section properties set what stands between the section and the page number for all sections: `.` (`C.1`, as before), nothing (`C1`) or another character (`C-1`); the pages are renamed at once, and new, moved and renumbered pages keep the form. A top-level page whose name already starts with a section's prefix keeps its name when it moves into that section (`C3` into section C no longer gives `C.C3`). Command `set_section_separator` (#829).
- **Section of a report block:** a report block can name the section of its pages
  (*Section* in the report blocks window, `section` of `set_report_block`); without one
  its pages stay in the section of its first page. The pages of a block stay together:
  a first page moved into another section takes the others with it at the next
  *Generate*, and when fewer pages are needed the first page stays instead of the
  block falling back into the section it came from (#831).
- **Templates keep their revision and date:** a project saved as a template keeps the
  revision it started at (`0` in drawing sets that count 0, 1, 2) and its date. A new
  project from the template starts at that revision, dated today, and its first release
  takes that name; the template opened to be changed keeps its own date
  ([#832](https://github.com/nilres/OpenECraft/issues/832)).
- **Sum of the prices in the parts list:** the form or a scheme of the bill of materials switches the sum of the prices off (*Master data › Forms* › *Sum of the prices*, or `hide_sums` with `set_report_scheme`); a form sums the prices per currency in its total row together with its `totals` instead of adding a separate "Sum" row, also in the `report` command with a scheme. Totals add up values of different units and currencies apart and keep values not known as `+ ?` (#833).
- **Parts placed with your own symbol:** `place_part` takes as `variant` any symbol of the project, such as one imported from KiCad, whose connection points are those of a function of the part. A symbol that does not fit is refused with its connection points and those of the part, an unknown key with its name, instead of "Part … has no function with a symbol".
- **Part data in the bill of materials:** the form or a scheme of the bill of materials chooses further columns from the data of the parts (identifier, order number, supplier, note, weight, …), in *Master data › Forms* or with `set_report_scheme` by the field (`identifier`), its property key (`part.identifier`) or its name in any language (`Bestellnummer`); the standard form keeps its columns. `set_report_scheme` and `report` warn of column names the report does not have instead of dropping them silently (#845).
- **KiCad symbols keep their line styles:** dashed and coloured lines and coloured texts of a KiCad symbol library stay dashed and coloured when it is imported; line patterns the symbols do not have (dotted, dash dot) are drawn dashed and listed under the problems of `import_kicad_symbols`, whose result also names the scale it used (#859).
- **Report pages that follow the project in the history log:** the pages that report blocks add or remove after a
  change in the editor are now logged as `follow_report_blocks` within the undo step of that change. A change in the
  editor that cannot be made an undo step (it touches an object holding a value that is no number) is taken back and
  told, as on the command line, instead of being kept without a step
  ([#886](https://github.com/nilres/OpenECraft/issues/886)).
- **Wire colour codes of the project:** beside those of IEC 60757 a project can define
  its own codes, such as `LBU` light blue for the neutral and `DBU` dark blue for DC
  control circuits, each with a name and the colour it is drawn in (*Connections ›
  Potentials*, or `set_wire_color_code` / `delete_wire_color_code`). They are accepted
  wherever a wire colour is, also in two colours such as `WH/LBU`, and the wire lists and
  marking show them, so the two blues no longer both read BU (#889).
- **Device reference rules:** a main function lists its auxiliary contacts, and its
  contact image shows them, in the order of the device definition (the function
  templates of its parts), then by connection point designation, numeric ones first;
  so far they came in schematic order. *Show only the first cross reference to each
  representation type* shortens the lists to the first main function and device box. A
  function outside the plot frame is referred to by its page alone (`/3`). A function
  or a whole device can show its cross references automatically, never or always
  (property *Cross reference display*). Commands: `set_cross_references --first_only`,
  `set_properties` ([#937](https://github.com/nilres/OpenECraft/issues/937)).
- **Scoped check runs:** *Check part of the project* in the Messages pane checks the entire
  project again, and while the messages are of an earlier state (the check was cancelled or
  still runs) also this page, the selection or only the accepted messages, leaving the other
  messages as they were. The tool `check` (command line and MCP) takes the same scope
  (`pages`, `structure`, `device`, `ids`), `entire_project`, `completed_only` (lists the
  accepted messages of the scope no longer found as `resolved`) and a check `scheme` for this
  run only. A local check with an entry for some pages, such as *Readability of the pages*, is
  computed only for the pages of the scope; plugins give the entry with `check_pages` or
  `"pages": true` ([#938](https://github.com/nilres/OpenECraft/issues/938)).
- **Error codes and a log file for automation:** a command that fails names the kind of
  its error (`locked`, `name_conflict`, `not_found`, `refused`, `out_of_range`,
  `needs_upgrade`, `cancelled`, else `failed`): the command line ends with an exit status
  per kind, the MCP server gives the `code` in the structured content of the failed call,
  and plugins may send one with their error. `OPENECRAFT_LOG` writes failed commands and
  panics to a log file, `OPENECRAFT_TRACE` adds the traces of chosen modules
  ([#942](https://github.com/nilres/OpenECraft/issues/942)).
- **Workspace management:** a saved workspace has a description and *View › Workspaces ›
  Manage workspaces…* copies it, exports it alone, deletes it or overwrites it from a
  built-in workspace as a template. *Export workspaces…* writes the saved workspaces to
  a file that *Import workspaces…* adds on another computer, a name in use getting a
  number. The editor's command line runs `workspace_open` and `workspace_save` (the
  former ids `saved_workspaces` and `save_workspace` of shortcuts and ribbon
  customisations still work), and the command line and the MCP server work on
  workspace files: `list_workspaces`, `workspace_save`, `copy_workspace`,
  `delete_workspace`, `import_workspaces`, `export_workspaces` and `workspace_open`, which
  hands a workspace to the editor to open at its next start
  ([#946](https://github.com/nilres/OpenECraft/issues/946)).
- **Editor steering and previews for AI agents:** an agent working on the project open in
  the editor (its MCP server or the built-in *AI assistant*) can open a page by name, by
  device or by position (`open_page`), select items or a device there (`set_selection`) and
  get a page as SVG as its preview shows it (`preview`, also on the command line: in colour
  and the whole page by default, with options for black and white, centred on the
  selection, with the items of layers that are not printed and without cross references). *Home › Bring to front* and *Send to back* draw the selected
  symbols, texts, pictures and shapes over or under the others of their kind, also as the
  commands `bring_to_front` and `send_to_back` (#948).
- **Total weight of an enclosure:** the enclosure properties show the weight of the enclosure and everything mounted in it, in kg from the part data, with terminal strips counted per terminal as in the bill of materials, and list the parts without a weight and the items without a part (counted as 0 kg). It is worked out again when a part changes; the command `enclosure_weight` gives the same figure (#953).
- **Keyboard operation of the backstage, the trees and the dialogs:** every entry of File shows its access character, which opens it (alone, or with Alt); Up and Down move through the entries and Enter opens one. In the trees of the navigators `+` and `-` of the numeric keypad open and close the node clicked last and `*` opens everything below it (a node reached by Tab also answers Right and Left). Tab reaches the dialog in front and goes round its fields, Shift+Tab backwards; Ctrl+Tab switches the tabs of Settings, Format and Properties.
- **Plot frame column numbering and special texts:** a plot frame can start its columns again on every page, continue them over the pages of the project, or continue them over the pages of the same structure (*Column numbering*: the pages of `=A1` count on together and `=A2` starts at 1 again). Cross references, interruption point texts, wire numbers by page and column, device tags with `{column}`, the editor's status line and the properties panel name the column the strip shows. Title blocks and the texts of a frame drawing get the frame's special texts (`{frame}`, `{frame.paper}`, `{frame.columns}`, `{frame.column.first}` …), and the texts of a frame drawing fill the project and page placeholders and show the column and row they stand in (`{frame.column}`, `{frame.row}`).
- **Unattended runs over several projects:** the tool `run_script` of the command line and
  the MCP server runs the same steps, commands and tools such as `check`, `export` and
  `save_project`, on a list of project files or all projects of a folder, one after the
  other, each in a session of its own. The steps come as `--steps` or from a script file
  (`--script`, JSON); `{project}` in a value is the file name of the project without its
  extension. The answer has a
  result and a log for each project (`--output` also writes the logs as files); a failed
  project stops the run, or with `--on_error continue` the run goes on, and the command
  line ends with a non-zero exit status.
- **Readable project files:** the JSON files of a project folder and a split project are written with one property per line, indented by two spaces, a point and a list of numbers on one line, the ID of a record first and its name or tag second, whole numbers without `.0`, and values at their default left out, so moving a symbol or changing a value of a device is a one-line diff in git. The library files of a folder are written the same way; a single project file (`.oec`) keeps writing every value. Folders and split projects of earlier versions are read as before; the first save or commit of this version writes every file of them in the new form. Project folders, split projects and archives (`.oecz`, also those of a single project file) written by this version need this version.
- **Daily backup and a check on open for project folders:** a project folder `Name.oecproj` gets one backup of its project files a day, `backup.oecz` in the folder (left out of git, also by a `.gitignore` an older version wrote), taken before the first change of the day and replaced at the first change of a later day; the backup taken when another version (an upgrade or a step back) or the first version with backups changes the project is kept for seven days, and a folder larger than 1 GB gets none. Opening a project folder names a file that a git merge left with both versions in it or that is no valid JSON, and the folder keeps its backup then. When files changed since the app last wrote them (a merge, a pull), the editor runs the data check of `check_project_data` (ids, references) and warns of errors; the command line's `open_project`, a `save_project` that read such files in and a command run with `--project` list the files and answer with the same check, without writing anything ([#277](https://github.com/nilres/OpenECraft/issues/277)).
- **The server's answer instead of "Broken pipe":** when the parts server refused
  a large upload (a wrong or missing access token, or a body larger than it takes),
  the command line and the editor reported "connection failed: Broken pipe" instead of
  the server's message, because the server answered before the body was sent and the
  client went on writing it. Requests with a body of 64 KB and more now wait for the
  server's go-ahead (`Expect: 100-continue`), and the parts server and the project
  server refuse a body that is announced too large before reading it, so the user sees
  "missing or wrong access token" or the size limit.
- **Clashing client numbers resolved before a merge:** when two copies of a project folder or split project in git took the same client number before either pushed, the merge driver fails on the client file, names both computers and `resolve_client_clash` (command line and MCP; it runs the plugin command `renumber_working_copy`, which takes both sides as JSON). Run in a copy of one of the two branches after `git fetch`, it gives the local copy a new number and renumbers its objects and custom properties that were not pushed, with every reference to them (texts and property values stay as they are), and lists the ids that changed; then merge with `git pull --no-rebase`. Open editor and MCP sessions of a project folder stop saving under the number given up (not those of split projects). Limits: update every program on the computer first, run it with the computer record the copy was edited with, and other clones on the computer take a number of their own. A client file merged as text without the driver now names the command too. Pages added on two branches of a project folder no longer conflict in `project.json`.
- **Client numbers for copies of a project folder:** each computer that edits a project folder or split project takes a client number of its own (one of 1 to 63), registered in `data/clients/<n>.json`, and creates its objects under it, so two git clones that add objects apart merge without an ID used twice unless both picked the same number before either pushed (about 1 in 63, resolved with `resolve_client_clash` before the merge); a reclone on the same computer finds its number again. A working copy no longer writes the counter of new IDs into the project (a `data/next_id.json` written before stays as it is; projects of client 0 and subprojects still keep theirs there) but in `computer.json` in the computer's local data folder (`%LOCALAPPDATA%` on Windows), which the editor and the command line share, so an ID is not given twice after a branch switch or an undo either. Two copies of one project edited at the same time on one computer still share its number and can give the same IDs: run `check_project_data --repair` after merging them. Project folders, split projects and archives (`.oecz`, also those of a single project file) written by this version need this version ([#481](https://github.com/nilres/OpenECraft/issues/481)).
- **Contact image as a cross:** *Connections › Cross references…* draws the contact image of coils either as
  before (a row per contact with its connection points) or as the classic cross: a normally open and a normally
  closed contact above a line, the main contacts left of them, and the cross references of the contacts below in
  their columns (issue #426). Command: `set_cross_references --contact_image_form cross`.
- **Slow checks stay while you edit something else:** the checks of twin ferrules, structure identifiers, devices and connection points and single-line / multi-line are no longer run again after a change of the project that they do not read (project info, revisions, report blocks; the twin ferrules also pages whose wire ends stay the same) and their issues are kept; on a project of 2,000 pages they took 0.2 to 0.6 seconds each. The checks that declare their reads now run at the same time as the others. A plugin can declare what its checks read the same way: a Rust plugin with `reg.check(…).check_reads(…)`, an external one with `reads` in the description of its check (`docs/plugins.md`).
- **Slow reports stay while you edit something else:** the terminal diagram, the terminal strip overview, the device connections and the five simulation reports (voltages and currents, assumed values, scenarios, voltage drop, pressures and flows) are no longer made again after every change of the project that they do not read (project info, revisions, report blocks) or after an analysis of an unchanged project; on a project of 2,000 pages each of them took 10 to 38 seconds. A plugin can declare what its reports read the same way: a Rust plugin with `reg.report(…).reads(…)`, an external one with `reads` in the description of its report (`docs/plugins.md`).
- **Wires, cable symbols, connection definitions and cable definitions name their cable by its hidden id:** the cable a wire, a connection definition, a cable definition or a cable symbol (its tag and its cable value) shows now follows the cable, so a renamed cable shows its new tag on every page without a text edit, a tag typed into a wire that names a cable joins that cable, and a device and a cable that share one tag stay apart. Files and exchange formats are unchanged.
- **Project check and repair for cable references:** the check warns when a wire, cable symbol, connection definition or cable definition shows a tag other than the name of its cable, and the repair binds it to the cable of its tag.
- **PLC tag names in the characters of each tool:** the PLC exports (TIA Portal, Studio 5000, STEP 7 classic, TwinCAT, Control Expert, PLCnext and the IEC lists) declare which characters and how many their tool accepts, write `ä` as `ae` instead of `_`, cut a name that is too long without making two tags alike (STEP 7 cut every symbol at 24 characters, so two long names could end up the same), and list every symbolic name they had to change: the editor after the export, `export` of the command line and MCP under `changed`. Plugins declare the characters of their exports too (`accepts`; roadmap 4.16).
- **Start and exit:** *Reopen last project* in *Settings › On startup* is now also the
  setting `project.reopen_last_project` of the settings levels: the user's value counts
  first, then the choice made in Settings, then a workstation or company file, which
  counts while the user never chose there. *Show the page that was open last in the reopened
  project* (`project.reopen_last_page`) opens the page shown when the editor ended, also
  for a server project and after a format upgrade (desktop only). A project file, folder
  or split project of the last session that is gone is told and let go of (unsaved
  changes stay open, detached from it); only a file missing from a folder that is there
  and holds something counts, so a drive or share that is not there, an empty folder (a
  mount point that is not mounted) and a mount point keep the project. A file `installation.json` (macOS: `/Library/Application
  Support/OpenECraft`, elsewhere beside the program or the `.AppImage`, Linux also
  `/etc/openecraft`; UTF-8, or UTF-16 with a byte order mark) switches the update check at start off or on for every user of the installation
  ([#765](https://github.com/nilres/OpenECraft/issues/765)).
- **Adding pages:** adding a page or the installation plan pages of a building now has
  a name in the undo history ([#737](https://github.com/nilres/OpenECraft/issues/737)).
- **AI assistant:** every change the assistant makes is now an undo step of its own, instead of one step per request; *Restore* still goes back to before a request.
- **DXF and DWG import:** values that are no finite number (`nan`, `inf`) are read as missing, as text that is no number, instead of putting such coordinates on the page.
- **Device links in the bill of materials and the device list:** every device tag of
  the bill of materials and of the device list leads to the main function of its
  device: in the exported PDF to its place in the schematic, on report pages in the
  editor with Ctrl + click or a double-click on the tag to its page. In the device list
  only the tag leads there now, no longer the whole row; a row whose device has no main
  function (a terminal, a plug) still leads to its page as a whole
  ([#846](https://github.com/nilres/OpenECraft/issues/846)).
- **Buildings pane as operations:** typing or dragging in a field of the buildings pane (levels, rooms, roofs, PV arrays, earthing, floor plans) is one undo step when the gesture ends, and every click is an undo step named after its action in the project's history log. *New building*, also in the Spaces navigator, runs the buildings plugin's `add_building` command; with that plugin switched off the pane and the properties of roofs, PV arrays and earthing are greyed out, saying why. A click that cannot be made (a shaft, roof window or PV array that could not be added, an entry gone meanwhile) is now reported instead of being dropped, and a value that is not a number (`nan`) anywhere in the layout no longer stops the edits of the pane. Putting a floor plan under one level no longer drops the choice of a page still waiting for another, and *Set scale* ends the measuring also when the scale stays the same.
- **Undo in the cables pane:** typing in a field of the cable table is one undo step when the typing ends instead of one per keystroke, and picking a cable part (its type, cores and cross-section, the wires moved to the new cores and the part brought into the project) is one undo step instead of several. Deleting a cable or picking a part acts on the row clicked also where cables share an id, and a cable length that is not a number no longer stops the edits; the properties refuse such numbers (`nan`, `inf`).
- **Wire numbering as operations:** *Number wires* runs the wiring plugin's `renumber_wires` command and is greyed out, saying why, when that plugin is switched off; changing a numbering setting, numbering the wires and removing the numbers are each one undo step, and a setting still being typed is committed first.
- **Messages pane and check settings through the plugin commands:** accepting a message or taking its acceptance back, changing the level of a kind of message and switching checks on or off now run the commands `accept_message`, `set_message_level` and `set_check` of the Check settings plugin, and are unavailable (greyed out, saying why) when that plugin is switched off. Switching off a check from the Messages pane no longer lists it twice, and the list of switched off checks is kept sorted. Removing an entry from the lists of changed levels and accepted messages in the check settings, and *Import check scheme…*, are one undo step each and also work on entries a scheme file or an old project holds with codes the commands would refuse.
- **Checks of page names and interruption points:** the new check *Page numbers used
  more than once* warns about a page whose full name (designation and number) another
  page has; it takes over that warning from the verification, which no longer reports it.
  *Directions of interruption points* warns, when interruption points run from page to
  page, about a point set to incoming on the first page of its name or to outgoing on the
  last, and about one whose next or previous page has no point running the other way.
  Both run in the editor, on the command line and in the MCP server like every other
  check.
- **Configuration tools in the history log:** the undo step of `import_settings`, `import_plot_styles`, `import_check_scheme`, `update_macro_boxes`, `insert_library_macro`, `import_preplanning`, `generate_preplanning_pages` and `generate_pages` now carries the name of the tool in the project's history log and is recorded as made by the command line or the MCP server
  ([#657](https://github.com/nilres/OpenECraft/issues/657)).
- **Subprojects, copied pages and plugin commands in the history log:** `extract_subproject`, `insert_subproject` and `copy_pages_from_project` are each one undo step named after the tool, made by the command line or the MCP server; an `extract_subproject` whose step is refused (a protected page) fails and writes no file. Commands of external plugins and plain commands of plugins are one step of typed changes too; a command whose change cannot be made an undo step is taken back and refused. A tool that fails after it made a step takes that step back, and a project folder that becomes a working copy on a save keeps its client number out of the undo steps. In the editor a plugin command commits an edit written but not committed yet first, as a step of its own
  ([#838](https://github.com/nilres/OpenECraft/issues/838)).
- **Command line session and parts tools in the history log:** the undo step of `add_page`, `parts_company_forms`, `parts_check_updates` with `apply` and `import_eplan_symbols` now carries the name of the tool in the project's history log and is recorded as made by the command line or the MCP server. The report pages that follow a plugin command are logged as `follow_report_blocks` within the command's undo step, and a follow that fails is named as a `warning` in the answer. The hidden device ids a save gives the project are an undo step of their own named `sync_device_ids`: `undo` right after `save_project` takes back only those ids
  ([#726](https://github.com/nilres/OpenECraft/issues/726)).
- **Import files with `nan` or `inf`:** a quantity that is not a finite number in the bill of materials of an EPLAN package counts as 1. A project holding such a number in a part no longer stops the command line or MCP server: a change that cannot be recorded is refused, and a save, export or report whose file was written answers with a `warning` instead of an error
  ([#726](https://github.com/nilres/OpenECraft/issues/726)).
- **Command line tools in the history log:** the undo step of `add_document_page`, `add_title_block_image`, `set_report_block`, `set_report_scheme`, `generate_report_blocks`, `set_project_info`, `apply_structure_template`, `integration_export`, `integration_import`, `import_kicad`, `vault_upload`, `vault_sync_items`, `import_dxf`, `import_dwg`, `import_pdf_comments`, `table_import`, `import_property_library`, `import_floor_plan`, `import_dictionary` and `assign_part` now carries the name of the tool in the project's history log and is recorded as made by the command line or the MCP server
  ([#693](https://github.com/nilres/OpenECraft/issues/693)).
- **Table import with `nan` or `inf`:** a number that is not finite in a CSV file of `table_import` (such as a price in the parts table) is reported as a problem and not stored; before, such a value could stop the command line or MCP server
  ([#693](https://github.com/nilres/OpenECraft/issues/693)).
- **Ribbon commands as operations:** the commands of the ribbon that change the project (new sub-page, move and sort pages, delete page, rotate, mirror, join wire pieces, draw connections automatically, apply connection definitions, wire colours, section and explosion of a model view, cut in the panel layout, new room, plastic covers) and the menus of the layout space (3D macros, installation, earthing and lightning protection, 19-inch parts, mounting planes) are one named undo step each, and one that fails changes nothing and says why. Wire colours and plastic covers run the commands `set_wire_colors` and `set_covers`, as the command line does, and are refused, saying why, when their plugin is switched off.
- **Connection classes:** wires that are electrically separate but follow one standard
  (control 24 V, safety, analog signals …) share a connection class with a colour, a
  cross-section and a wire type. *Connections › Connection classes* lists the classes
  with their number of wires; a wire or a connection definition point picks its class in
  the properties. A wire takes the values of its class unless they are set on it or on its
  connection definition point, and before those of its potential and of the project, so
  changing the class changes all its wires; the class never joins their nets. A value set
  on a wire joined to it comes before any class, on the page and in the wire list alike.
  A connection definition point shows its class in its label and the check compares it
  with the class of its wires; the check also names wires of a class the project does not
  have, and the wire colour check takes the wires of each class apart. Removing a class
  takes it off its wires and gives them the values of their potential back; renaming or
  removing a class used on released pages asks for the next revision. Copied pages and
  objects bring the classes the target project lacks. From the command line:
  `list_connection_classes`, `set_connection_class`, `remove_connection_class` and
  `class` of `update_wire` and `add_connection_definition`
  ([#643](https://github.com/nilres/OpenECraft/issues/643)).
- **Source and target of a connection:** a connection runs from its source to its
  target in the connection list, the production wire list and `list_connections`. The
  project option *Connections › Wire crossings… › Source and target of connections*
  chooses by placement (the default, as before) or by tag order (the end whose device
  tag with its structure identifiers comes first, whichever function was drawn first).
  A connection point of a placed function can preset source or target, which wins over
  the option, and *Exchange source and target* on a wire turns one connection round in
  one undo step; the terminations of each end stay at their connection point. Commands
  `exchange_connection_ends`, `set_connection_point_end` and `wire_settings --source_by`
  ([#918](https://github.com/nilres/OpenECraft/issues/918)).
- **Faster analysis after edits:** an analysis no longer copies every connection of the
  project, and while the terminal diagram, the device connection diagram or another
  report or check that reads the connections is in use, an edit that leaves the
  connections as they were no longer compares them either; on large projects this
  saves seconds per edit ([#715](https://github.com/nilres/OpenECraft/issues/715)).
- **Coordinate entry and base point:** *Edit › Coordinates › Enter coordinates…* (F8)
  types the point a placing or drawing tool waits for, in mm: `x y` from the base point,
  `@dx dy` or `@length<angle` from the last point, `!x y` on the page. *Set base point*
  makes the status bar show the cursor relative to a point of the page (marked Δ),
  *Coordinates in grid units* counts in steps of the grid, and *Increment* sets the step
  of the arrow keys that move the selection (the grid size by default).
- **Grid size per page:** a schematic, overview or graphics page can keep a grid size of its
  own (1, 2, 4, 8 or 16 mm), as in EPLAN: *Grid size* › *Keep on this page* or the *Grid* row
  of the page properties stores it, the editor snaps to it on that page and goes back to your
  grid size on the others, and page templates keep it. On such a page the *Grid size* menu
  changes the page's size: an edit that *Undo* takes back and that a released page refuses. Command: `set_page --grid` (0 takes it
  away); `list_pages` shows it. Projects saved before have no grid size on their pages
  ([#740](https://github.com/nilres/OpenECraft/issues/740)).
- **More reports and checks stay while you edit something else:** the electro-fluid cross reference, the potential overview and the terminal line-up are no longer made again, and the fluid power and process check is no longer run again (its issues are kept), after a change of the project that they do not read (project info, revisions, report blocks) or after an analysis of an unchanged project.
- **More checks stay while you edit something else:** the checks of cables and wire numbers, terminal strips and PLC addresses and the letter codes of the device tags are no longer made again after a change they do not read (project info, revisions, report blocks) ([#710](https://github.com/nilres/OpenECraft/issues/710)).
- **Cycle through every pane:** `Ctrl+F6` (*View › Panes › Next open pane*, back with `Ctrl+Shift+F6`) goes to the next of all open panes, also tabs behind others, floating panes, panes in windows of their own and panes hidden to an edge, and brings their window to the front; `F6` still moves between the panes shown in the main window.
- **Tab keys:** `Ctrl+PageDown` and `Ctrl+PageUp` (*Next tab*, *Previous tab*) switch to the next or previous tab of the tabs the pane in use is one of, in the main window and in windows of panes; `Alt+PageDown` and `Alt+PageUp` do the same, also in the browser, which keeps the Ctrl keys for its own tabs.
- **Main working window:** *View › Windows › Main working window* marks the window in use (the main window or a window of panes) as the one pages go to: a page opened from a navigator or by a cross reference lands there, while turning pages leaves the page where it is. With a window of panes marked, *Page in new window* puts the page there too. The mark is kept with the workspace.
- **Panes hidden to an edge:** *View › Panes › Hide pane to edge* (or the pane menu) puts a side pane as a tab on the edge of the window it sits at. Hovering the tab shows the pane over the workspace; it stays while the pointer is over it and hides when the pointer leaves, and a click on the tab or into the pane keeps it until a click elsewhere or Esc. *Dock pane* (the button in the pane's header, the right-click menu of its tab, or *View › Panes*) puts it back where it was.
- **Layers pane no longer changes the project when it opens:** the layers only items name are listed as before, but get their definition (and an undo step) only when one of the layers is edited, not when the pane is drawn.
- **Commands of the plugins in the drawing properties:** *New cable*, *Place connection definition point*, *Assign crossed wires*, the side and turning of the texts of interruption points, *Rename* of a device and saving, applying or making default a property scheme run the commands `add_cable`, `add_connection_definition`, `apply_cable_definition`, `place_interruption_texts`, `rename_device`, `save_property_scheme`, `apply_property_scheme` and `set_default_property_scheme`. A refused one (a generated or locked page, a tag in use) shows why and changes nothing, a rename that fails keeps its dialog open, and the controls are greyed out, saying why, when their plugin is switched off.
- **More tools for AI agents in the editor:** the built-in *AI assistant* and an agent
  working on the open project through the editor's MCP server can now take back and
  bring again their own steps (`undo`, `redo`, in the editor's history; a step of the
  user or an edit still open is left alone), assign parts (`assign_part`, from the project and the built-in catalog),
  read the tables (`table_get`), read and change the project properties (`project_info`,
  `set_project_info`) and put the project logo into a title block
  (`add_title_block_image`); each change shows at once and is one undo step. The
  editor reads and writes no files for agents. The tools
  of the headless server the editor leaves out (opening and saving files, the parts
  server, Autodesk Vault) are named by `find_tools` and `describe_tool` with why,
  instead of "unknown tool" (#890).
- **Undo in the electrical pane:** every change in the pane Electrical calculations is one
  undo step: typing or dragging in a field until the end of the gesture, and each
  action (an entry of a coordination table, a safety function or subsystem, a rule
  library or customer rule set switched on or off, a customer rule set, a check or
  condition of it, an import of rule sets) with the name of the command that does the
  same. A blank typed in the device lists of a subsystem now stays while typing, and
  showing a rule set no longer clears a limit an imported rule set switched off
  ([#556](https://github.com/nilres/OpenECraft/issues/556)).
- **Undo of a value still being typed:** in a project with no undo step yet, Undo is
  now offered while a value is being typed or dragged and takes it back;
  before, it stayed greyed out and the value was kept.
- **Engineering panes as operations:** in the Terminal strips pane *Renumber 1 … n*, *Automatic accessories*, *PE over the mounting rail* and the kind of a jumper run the terminal strip commands, as the command line does, and *Readdress card* in the PLC overview runs `set_plc_card`; the choice, removal and settings of a labeling scheme in the marking settings run `set_marking_scheme`. These controls are greyed out, saying why, when their plugin is switched off. Every click in the macro, terminal strip, marking and PLC panes is one undo step; typing and dragging there become one step when the gesture ends, and a level, key or macro box that is no longer as the pane showed it is refused and changes nothing. The terminal strip commands, `set_marking_scheme` and `move_marking_column` now also find a strip or scheme whose stored name has blanks around it.
- **Less memory in long sessions:** the netlist, index and 3D routing caches let go of pages and routing components that were removed, instead of holding them until the project is closed.
- **Field wiring as operations:** drawing a node, a segment or an outline on the plan, placing a tag at a node, removing rows of the tables, a route definition, a bonding conductor, an accessory and *Take over cut lengths* run the commands of the field wiring plugin and are greyed out, saying why, when that plugin is switched off. A new outline no longer takes the name of one that is there.
- **Check of hand-edited project files:** the command line and the MCP server have a tool
  `check_files` that checks the files of a project folder or split project and names
  each problem with its file and line: files that do not parse or hold both sides of a
  merge conflict, a project that does not open from them, keys written more than once,
  IDs that are malformed or used twice, references to objects the files do not have, IDs of a client number without its file in `data/clients/` and records in
  another file than the one their key or ID names, also as JSON for scripts and agents
  (part of #525).
- **File imports as operations:** every file imported into the open project (title blocks, symbol libraries, dictionaries, page templates, change requests, PDF comments, settings schemes, PLC symbol tables, plot style tables, DXF / DWG drawings, KiCad boards, parts and part models) is one named undo step, and an import that fails changes nothing; parts the project refuses stay out of the parts database too, and the import dialog says so. KiCad symbol libraries and EPLAN window macros (.ema) run the commands `import_kicad_symbols` and `import_ema`, as the command line does; they and KiCad boards are refused, naming the plugin, when the Integration or the Drawing plugin is switched off.
- **Renaming in the forms pane:** fixed typing a new name for a report scheme (the
  field went back to the old name with every key). A title block or scheme is renamed
  once its name field is left, and before the project is saved; a refused name, empty
  or taken, is told then instead of being dropped. Renaming or deleting a title block,
  in the pane or with the commands `rename_title_block` (new) and `delete_title_block`,
  also follows the plot frames, page templates, parked pages and title blocks by page
  type that chose it. Deleting a report scheme gives the report blocks and pages that
  chose it the report's form, and renaming one also follows parked pages.
- **Deleting a page with reference drawings asks first:** the confirmation before a page
  is deleted counts the page's reference drawings among its items, so a page that holds
  only reference drawings is no longer deleted without asking.
- **Harness commands in the pane:** *Store for editing*, *Derive again*, adding a protection or a fixing and removing one run the harness plugin's commands and are greyed out, saying why, when that plugin is switched off; a harness that shares its tag with another one, or whose tag has blanks around it, cannot be stored or dropped from the pane any more (the commands find a harness by its tag) and the pane says why and changes nothing.
- **Harnesses with a value that is not a number:** a harness length, topology position, bend radius, segment length, protection range, fixing location or strip length that is not a number no longer makes every edit and command of the project fail.
- **Insert center and macro list:** inserting a page macro takes the property definitions it brings along over in the same undo step as the new page, whichever way the project setting takes them (always, or after the question); before, they were a step of their own.
- **Integration pane:** *Add profile for this connector* runs the command `set_integration_profile` of the integration plugin; with that plugin switched off the button is disabled and says why. Exporting a file (also the upload of a connector file to Vault), taking over the changes of an import and adding or removing a profile are named steps in the undo history.
- **Structured item numbers:** every shipped library item has an item number by the numbering scheme of its kind: symbols and function definitions by trade, area, category, group, connection points and definition (the NO contact is `1.10.20.10.2.0.1.A`), plot frames by paper size and orientation, report forms by their report, parts by their product groups and part number, macros by their category path (levels separated by ` / `). The Insert center shows the symbols per symbol set (the standard symbols open, the single-line symbols, NFPA and the national sets closed beside them; a search that finds one set shows its trades at the top) as a tree of trade, area and category with the number of each symbol beside it, the user's libraries first, and the macros as a tree of their categories; the search also finds the titles of the tree and the categories of the symbols, and a number is one word of the search (`1.10.20 nc`, `1.10.*`). The *Macros* pane now shows the macros in the same category tree (levels separated by ` / `) instead of one flat node per category, and its filter is the search of the Insert center. `list_numbering_schemes` and `library_items` show the schemes and the numbered items on the command line and to AI agents, also without an open project; `list_macros` gives the numbers of the macros of a library file. The numbers are derived, so project files do not change.
- **Languages pane:** typing in the dictionary is one undo step when the typing ends instead of one step per keystroke. **Compare pane:** the ticks of the differences follow the difference, not its row, when the project changes.
- **Drawing shapes from the command line and MCP:** the new commands `add_shape` and
  `update_shape` draw and change lines, rectangles, circles, ellipses, arcs, sectors,
  polylines and polygons with their line type, width, colour, fill and layer, for
  example a dashed mechanical link between two symbols or a frame around a group of
  devices ([#860](https://github.com/nilres/OpenECraft/issues/860)).
- **Undo in the mounting and wiring assistants:** each click that changes the project
  is one undo step. Marking an item as mounted, as a problem or as open again runs the
  command `mark_mounted`, and *Remove old marks* of the mounting assistant runs the new
  command `remove_old_mounting_marks` (also on the command line and for AI agents).
  Marking a wire as wired, as a problem or as open again is the step `set_wire_mark`,
  and *Remove old marks* of the wiring assistant the step `remove_stale_wire_marks`;
  they use the wires the editor already shows, so a click stays instant. An item or
  wire that is gone by the time the click is run is refused with a message instead of
  being marked, and the assistant goes on with the next item or wire only after the
  mark was made. `mark_wire` now also finds a wire whose ends have blanks around them
  ([#733](https://github.com/nilres/OpenECraft/issues/733)).
- **Copy and paste pages:** in the page list `Ctrl`+click and `Shift`+click mark several
  pages; `Ctrl+C` and `Ctrl+V` there (also *Home › Copy pages* / *Paste pages* and the
  right-click menu) copy them and insert them after the current page, also into another
  open project, where the links of reference drawings follow its folder as with *Copy to
  project*; *Home › Duplicate page* copies them at once. The copies get free page names
  and their devices new tags by the project's numbering, so their cross references stay
  among the copies; parts and properties come along. The command `duplicate_pages` does
  the same on the command line and for AI agents
  ([#851](https://github.com/nilres/OpenECraft/issues/851)).
- **Plot frames with a measure that is not a number:** the plot frame tab and the forms pane (title blocks, report schemes) no longer refuse their edits in a project whose plot frame holds a measure that is not a number (`nan`), and such a frame no longer makes an empty undo step. A click of the plot frame or page template tab that cannot be made is now reported as an error, and its undo step carries the name of the action in the project's history log.
- **Dropping a part onto a page:** a part that could not be placed no longer leaves its symbol in the project's library.
- **Parts CSV:** a price, size or weight of `NaN` or `inf` reads as 0 instead of making later edits fail.
- **EPLAN part data (EDZ):** a price, size or weight of `NaN` or `inf` reads as 0 instead of making later edits fail.
- **Placing a symbol:** a part or PLC card that cannot be assigned to the placed symbol is told; the symbol stays placed.
- **Placed property texts can be removed and listed through the command line and MCP:** the new command `remove_placed_property` (`id`, `key`) removes the text of a property placed beside a symbol (every copy of the key, as files of older versions may have), `get_page` lists the `placed_properties` of each symbol with their key, offsets, size, visibility and docking, and `place_property` ignores blanks around the key, so that it changes the text placed instead of refusing the key (#861).
- **AutomationML import as a command:** `import_automationml` imports PLC hardware from AutomationML text as one undoable step in the Plugins tab, the command line and MCP; the `import_aml` tool now runs it on its file and no longer takes `text` (pass the text to `import_automationml` instead). `set_bus_system` refuses an empty name.
- **Pre-planning pane as operations:** the buttons of the pre-planning pane run the commands of the pre-planning plugin, as the command line and the MCP server do (with the plugin switched off they say so), and generating pages and importing a CSV / Excel file are one undo step each; typing in a segment or device field is one undo step per field. Saving a template now reports why it failed, new segments and devices get the first free name, and a segment or device that is not unique (an old project file) is refused with a message instead of changing the wrong one.
- **Process pane as operations:** *Synchronize* runs the process plugin's `sync_electro_fluid` command and says so when that plugin is switched off; every edit of the pane is one undo step.
- **Project management pane through the plugin commands:** discarding a subproject and adding, removing, assigning, taking out, switching and applying the conditions of model options and *Repair* in the verification now run the commands of the Project management plugin, and are unavailable (greyed out, saying why) when that plugin is switched off; the description and condition of an option are then read only. *Add* with the name of an option that exists no longer clears its description and condition. Changing the project properties of the open project, taking out and inserting a subproject are each one undo step with the name of the action in the project's history log; an insert or a repair that cannot be made changes nothing and leaves the findings shown as they were.
- **Properties window:** Delete property, Delete function definition and Place again at all symbols run the commands of the properties plugin and are greyed out, saying why, when that plugin is switched off. A function definition or placement scheme that cannot be made is not selected and shows why, and a placement that is not a number no longer stops the edits of the property library.
- **Properties pane as operations:** *Rename device* (*Rename cable* for a cable) and the choice of a function definition in the Properties pane run the commands `rename_symbol_device` and `assign_function_definition`, as the command line does, and are greyed out, saying why, when the Devices or the Properties plugin is switched off. Adding an accessory that does not fit now says why instead of doing nothing, and a refused change of a device box (role, outline, connection points shown) or of the device box of a connection point is reported as a message.
- **Project and page properties as operations:** typing in the project properties and the page properties is one undo step when you leave the field, and every button or choice there (logo, cover logo place, title block, grid connection, page type, title block and plot frame of the page, scale, structure, page aspects, report page options) is one undo step of its own; groups ticked or typed on a page of a report block are one step with the block. A project property renamed to a name that is taken now says why instead of doing nothing.
- **Readability check:** the new check *Readability of the pages* draws the schematic, overview and graphics pages as they are printed and warns where a text of one item overlaps a text of another (two tag blocks on each other), or lies on a wire, a line or the graphics of another symbol. The message names the item and what it runs into (a text, a symbol, a wire by its number or a line by where it is) and selects the item; the texts of one item never count against it. Functions of one device right beside each other (the poles of a surge arrester) now show their cross references once, at the first, like their tag, as far as the first shows the same; the texts of interruption points turned along a vertical conductor now run right of it, opposite its wire number; the example projects were tidied so that none of them has a warning, and the projects of the project wizard and of the project templates are laid out so that their texts no longer overlap.
- **Regions:** outlines of any shape on a page give the devices inside them structure identifiers, like structure boxes, and give property values to user properties of devices, functions, terminals and PLC points defined with `inherit_from_region` that allow a value per object; moving a device into or out of a region changes its structure in the same undo step, and regions are copied, pasted and kept in page macros and page templates. Commands `add_region`, `update_region`, `delete_region`, `list_regions` and `get_regions_at` on the command line, over MCP and in the Plugins tab; the check *Structure identifiers* reports outlines that are no region (fewer than three or more than 1000 corners, a corner that is no number or lies more than 1000000 mm from the origin, no area, edges that cross, touch or run over each other), overlapping regions of one type or that give one aspect or property, regions overlapping a structure box when both give one aspect, devices on the common edge of two regions that give them different values for one aspect or property and devices inside a region whose tag has another structure. A project with regions is written in file format 10, which older versions refuse to open instead of dropping the identifiers of its regions; projects without regions stay in the format they had before (8, or 9 for standards that hold items). The region type only groups regions for the overlap check for now. Regions cannot be clicked in the editor yet (a selection window across their outline selects them); drawing, clicking and reshaping them follows.
- **Project server pane:** an edit the server refused (its target is locked by another user) is taken out of the undo steps, so Undo no longer makes it again only to have it refused once more; *Take over again* and *Release without saving* are named in the project's history log. *Take over again* brings back a page another user removed, with your changes, instead of saying the project already has your version. A cable length, a frame or stamp measure or a report text size that is not a number no longer counts as a change: it asks for no lock and leaves nothing to take over again.
- **Report blocks by structure level:** the *Report blocks* pane shows the blocks as a tree by function and location, with the frozen pages output from another project counted, and each level generates its blocks again or deletes them with their pages, while the blocks of other levels keep theirs. The commands `list_report_tree`, `update_report_level` and `delete_report_level` do the same on the command line and in the MCP server; each is one undo step.
- **Undo in the change requests and report blocks panes:** typing in a request's fields or a report block's settings is one undo step when the typing ends instead of one per keystroke. Renaming a report block to an empty or taken name, or a click on a page, request or block that is gone, is now refused with a message, and the Name and Devices fields show what is stored after an undo.
- **Review pane:** changing a comment's status or change request, replying, deleting, and marking a markup as taken over act on the comment or markup that was clicked even in old project files where entries share an id. When the entry has gone meanwhile (for instance deleted by another user of a shared project) the click is refused with a message and changes nothing, and a reply typed for it stays in its field but is not offered to another comment. The selected comment and the typed reply belong to the project window, not to all windows. Review comments and markups with a position that is not a number (from a PDF with such coordinates) no longer block every edit of the review, and the PDF comment import ignores such coordinates.
- **Revisions pane:** the note of a refused decision stays in its field for another try; a value still being typed (approvers, approvals needed) when a revision button is clicked becomes an undo step of its own, so undoing the revision action no longer takes it back.
- **Move selection by and Multiple copy refuse bad distances:** a distance that is not a finite number is refused with a message, the distance fields take at most 1,000,000 mm, and a failed Generate schematic or Generate single-line diagram leaves the project unchanged
  ([#662](https://github.com/nilres/OpenECraft/issues/662)).
- **Undo in the potentials pane:** typing in a field of the potentials (name, type, voltage, colour, cross-section, description, the wire colours and the defaults of connections without a potential) is one undo step when the typing ends instead of one per keystroke.
- **Stale rows in the potentials and template panes:** a delete of a potential, template parameter or formula whose row no longer holds what was shown (after an undo or a merge) is refused with *The list changed since it was shown; nothing was changed.*, which stays on top of the pane until the next click or edit, instead of removing whatever row sits there now. Adding or removing a template parameter or formula is one undo step of its own, a text still being typed committed first.
- **Undo in the inspection pane:** every change of the report (a result, the report data, the signature) is one named undo step, and a change that is refused leaves the others of the same frame in place.
- **Property definitions of macros as a command:** the choice *Ask*, *Take over* or *Do not take over* in the project tools of the settings runs the project management plugin's `set_accept_properties_from_macros` command and is greyed out, saying why, when that plugin is switched off.
- **Rename cable, sections and report blocks as operations:** the *Rename cable* dialog and command run the Properties plugin's `rename_cable` command and are greyed out, saying why, when that plugin is switched off; of cables that share a tag (old files) each can be renamed, as `rename_cable` now takes the cable's `id`. The section actions of the Pages navigator and the section properties and *Update report blocks* now each make one named undo step; *Update report blocks* changes nothing when one block cannot be generated (a page of it is locked) instead of keeping the blocks generated before it. *Replace* and *Fill* of the table window are logged as `replace_in_table`.
- **Panel layout, parts and copies as operations:** what is changed in the views of the panel layout (spaces, properties, 2D and 3D view, their dialogs) and in the parts management is an edit that becomes one undo step when the gesture ends. Adding a part in the part selection is the step `assign_part` of the command line, refused with a message when the device is gone. Copying pages or objects into another open project is one undo step there (`copy_pages_from_project`, `copy_objects_to_project`), and a copy that fails leaves that project as it was. A 2D or 3D model of a project part taken from Autodesk Vault is the undo step `assign_model`, and starting the next revision for released pages is one undo step named after the change it takes; either changes nothing when it fails.
- **Small panes as operations:** *Number devices* and *Renumber pages* run the commands `renumber_devices` and `renumber_pages`, the entries *Align* and *Distribute* of the command search and of the Align and Distribute menus of the ribbon the commands `align_items` and `distribute_items`, and adding and removing a rule in the Configurator the commands `add_rule` and `delete_rule`. With the plugin of one of them switched off its control is greyed out and says so (the whole Configurator pane is read only then). A device numbering format with a placeholder it does not know is refused with a message instead of numbering, and the preview of the dialog shows the tags a blank format gives, the default one. Align, Distribute and the numbering of the devices of the current page are refused, saying so, for a page that cannot be told apart by its name (blank, with a comma, or the same as another page's), and Align or Distribute of items the page no longer has is refused too. The undo steps of the numbering dialogs, the Configurator (adding and removing an option or rule, *Generate pages*) and *Import CSV* of the tables pane carry the name of what they did in the history log; changing the settings of a PLC card by dragging is one undo step, also in the PLC signals view.
- **Undo in the structure pane:** typing a description, a classification, or a work area's name or filter is one undo step when the typing ends instead of one per keystroke, and every click of the pane (define, remove, move, aspects, page tree, template, *Load template…*, letter codes, work areas) is one named undo step, a text still being typed committed first. Opening the pane no longer switches on the document kind of pages that use one; defining, removing and moving identifiers and codes, the aspects, the page tree, a new work area, *Define all used*, *Remove unused* and a code of a letter-code class run the structure plugin's commands (`define_structure`, `remove_structure`, `move_structure`, `set_structure_aspects`, `set_page_tree`, `set_work_area`, `tidy_structure`, `set_letter_code`), so they are refused alike while that plugin is switched off.
- **Symbol editor:** New, Copy built-in, Duplicate and Delete are each one named undo step now;
  Delete refuses a symbol still placed in the project, and a symbol or part picture that is
  gone from the list meanwhile is refused with a message
  ([#728](https://github.com/nilres/OpenECraft/issues/728)).
- **Faster moves of symbols in large projects:** moving, turning or mirroring symbols
  no longer checks the device identifiers of the whole project, so the step takes
  well under a millisecond on 2,000 pages instead of about 170 ms. Report blocks that
  follow the project are only copied when they get new pages, in the editor and on the
  command line.
- **Undo of the page and the symbol editor:** a change made by drawing on a page or in the symbol editor, and a newer state taken from the project server, now go through the operation engine: a drawing gesture is one undo step that undoes and redoes exactly, a frame in which nothing is edited copies nothing, and the state of the server is no undo step. On the website, the panel layout writes the same way and Delete completely in it is an undo step too.
- **Placed wire labels with the resulting colour and cross-section:** a `Color` label
  shows the colour the wire is made with, the `resulting_color` of `get_page` and the
  wire list: the wire's own, else one set on another wire of its run, else a cable
  core's, else its potential's, else the wire defaults (PE never takes the default
  colour, and a defined potential without a colour does not fall back to the
  defaults). So a wire that takes its colour from its potential is labelled too. The
  new kind `CrossSection` shows the resulting cross-section the same way, in the
  editor's placed wire labels and through `update_wire` `labels`; plugins see it as
  the project feature `wire_cross_section_labels`. Builds up to 0.1.5 cannot open a
  project with a cross-section wire label; later unknown label kinds load and draw
  nothing (#888).
- **File tools for hand-edited project files:** the command line and the MCP server
  have three tools for the files of a project folder or split project. `fmt` writes
  files edited by hand or by an agent in the form the editor writes them (one property
  per line; keys in the writer's order and defaults left out in the files the merge
  driver reads by their type: pages, devices, cables, ...) without changing what they
  hold; `fmt --check` lists the files that are not in this form and fails. `show_file`
  prints a file with the name after every object ID, and `find_device` finds the file
  and line of a device by its full tag (`=PLANT+CAB1-K1`) or its name (`-K1`).
- **Simulation not started at startup:** the editor opened in the Simulation workspace
  of the last session no longer starts the simulation by itself; Run or choosing the
  workspace starts it (#713).
- **Energy meters pass the current on:** short-circuit, breaker and circuit lists follow a directly connected energy meter, and the simulation, which already passed a `kwh3`, now follows the others too (`kwh3` and the two-pin IEC watt-hour meter `wh_meter`, which now has the function definition *Energy meter* instead of *Measuring instrument*; not the single-line meter `sl_meter`, whose connection points have no designations to name, nor the four-pin watt-hour meter variants) through the pairs its function definition declares (the new field *Current passes through*, `through` of `define_function`; 1:2 3:4 5:6 N:N', on `wh_meter` 1:2), so the devices behind it are calculated and simulated; only definitions of meters and generic functions declare such pairs, and the calculations and the simulation follow the pairs of the definition a symbol has, whatever symbol it is; a built-in meter or generic definition other than *Energy meter*, and a copy of one, takes those of the symbol it is placed on, named by that symbol's labels whatever designations the definition has (a kwh3 given *Measuring instrument* or a copy of it still passes the current); a transformer-operated meter (`kwh3_ct`) has a built-in definition of its own, `fn.energy_meter_ct`, and still stops the trace ([#644](https://github.com/nilres/OpenECraft/issues/644)).
- **Pairs that do not fit:** the check *Short circuit and disconnection* warns at a meter or generic function whose function definition has pairs of its own that no longer fit its connection points (after its symbol or designations changed); the calculations stop there. The circuit lists of the building installation now follow the primaries of current transformers too, as the other calculations do.
- **Feeder load per phase:** the load of a protective device is the current of its most loaded phase, each phase with the diversity factor of its own loads; a load between two phases counts on both, at the line-to-line voltage, also in the phase currents and the unbalance.
- **Power supplies rated in VA:** a power supply whose rated output is given in VA ("5000 VA") draws its apparent power, as a transformer does.
- **Meter cabinet wizard by breaking capacity:** the meter cabinet wizard takes the circuit breakers of the chosen manufacturer that break the short-circuit current of the supply (the breakers of the circuits; the selective main circuit breaker is not checked yet); where the manufacturer has none, the wizard keeps that manufacturer's breaker and the check reports it; a part stating several breaking capacities counts with the smallest, in the wizard and the check alike.
- **Hager NBN110 and the building services example:** the catalog has the Hager NBN110 (B10, 10 kA); the automation cabinet of the building services example uses 10 kA breakers, and the battery storage inverters are fed through NH00 fuses instead of C50 breakers.
- **One undo step per edit in a window of its own:** typing in a field or dragging a
  value in a pane opened in a window of its own (the pane menu (`⋯`) › *Open in new
  window*) or in the window of another project is one undo step again, not one per frame
  ([#628](https://github.com/nilres/OpenECraft/issues/628)).
- **Copied symbols keep their parts:** Ctrl + C, Ctrl + X, Multiple copy (also `copy_items` of the command line and MCP) and page templates now carry the device data of the selection, as Home › Copy did already: parts, cables, terminal strips and PLC cards. The pasted device gets the same parts, also in another project that lacks them; pasted onto a device that is there already, the parts of that device stay, and a contact copied without its coil brings no parts. Cut and paste in one project moves the device and the cable instead of copying them (#850).
- **Names of turned potential arrows:** the name of a potential arrow no longer runs into the arrow when it is turned. It stays horizontal and keeps the gap it has when the arrow points down: below the arrow when it points up, above the conductor beyond the tip of the arrow when it runs sideways, so that the names of rails fed from the edge of the page stay inside the frame and clear of a rail 4 mm away.
- **Turning a symbol back straightens its wires:** a symbol turned by 90° and back (or by 270° and back, also while it is dragged) gets its straight wires back instead of keeping a detour: a corner whose wire shrinks to nothing when the wires are squared is dropped and the wire joins the one in line after it, taking its labels and connection definition points; a corner with other wire properties or crossed by a cable definition line stays. A turn of 270° is squared once, as one quarter turn back ([#826](https://github.com/nilres/OpenECraft/issues/826)).
- **Sections moved with their numbers:** `set_section` with `before` moves the section together with its number, description and pages: sections added as A, B, C, F, E become A, B, C, E, F with "E before F", and no page is renamed. Renumbering stays with `move` (up or down, which swaps place and number) and `renumber_pages` with `sections`; dragging a section in the editor's page list still renumbers as before ([#830](https://github.com/nilres/OpenECraft/issues/830)).
- **Address functions in formats:** `address_byte`, `address_bit`, `address_add`, `address_byte_add`,
  `address_word_add` and `address_next_even_byte` step PLC addresses written `byte.bit`, also after their
  operand (`I0.6`, `%IX1.7`), for example `address_add("I0.6", 3)` gives `I1.1`; with a start bit and a bit width
  per byte the unused bits are skipped.
- **error() in formats:** `error("text")` ends a format with an error value; the property shows `#ERR` with the
  text as its tooltip (and as `error` in `get_properties`), and `on_error` catches it.
- **Freeze to a value:** the command `freeze_property` (command line, MCP and the Plugins tab) and a freeze button in
  the property panel turn the value a format computes into the object's own value in one undo step, where the
  property allows a value of its own at an object and no value already wins over the format; resetting the value
  lets the format apply again.
- **Format dialog:** the format of a block property is edited in a dialog (**Format…** in the
  property database, its draft editor, the attribute block rows of the symbol editor and the
  Master data ribbon) as text or as a list of its elements: parts and variables with move,
  delete and add (property, text, function, condition, separator, variable). Errors and the
  estimated steps are shown as it changes; saving is one undo step. Moving an
  element rewrites its list (variables or result) without the comments between its elements;
  other edits keep the text around the elements as it was.
- **No repeated IDs from repairs, comparisons and subprojects:** the repair of the
  project check now also gives new IDs to repeated reference drawings, and inserting
  a subproject renumbers its reference drawings too. A page taken over from another
  project gives its dimensions, pictures, connection and cable definitions,
  T-junctions and structure boxes new IDs where they clash, and uses an ID it repeats
  only once. A symbol, wire, text, shape or reference drawing taken back from a
  baseline keeps its ID instead of getting a new one, so the difference is gone. The
  comparison with a revision names changed reference drawings of a page.
- **Cables and harnesses grouped in the project files:** a project folder or split project keeps its cables and harnesses in files by ranges of 16 IDs (`data/cables/0.16-31.json`, a cable larger than 64 KB in a file of its own) instead of one file each; as every kind of object takes its IDs from one counter, a file holds few cables for now, with their order in `data/cables/order.json`. The merge driver merges such a file cable by cable, so two branches that change different cables of one file merge without a conflict, and the editor merges a file the command line changed meanwhile the same way. Folders and split projects of earlier versions are read as before; the first save or commit writes them in the new form, and earlier versions cannot open the result.
- **Harnesses and cable accessories name their devices by hidden id:** the connectors at the nodes of a harness, its end treatments, the devices of its connection points and the end of a field cable accessory now follow the device, so a renamed device shows its new tag there without a text edit (a connection keeps its pin), and a tag entered there that names a device joins it. Files and exchange formats are unchanged.
- **Project check and repair for harnesses and cable accessories:** the check warns when one shows a tag other than the name of its device, and the repair binds it to the device of its tag.
- **Equipotential bonds keep their ends when a device is renamed:** the ends of a bond name bonding points, not devices, so renaming a device with the same text no longer changes them.
- **A device tag can no longer hold a colon:** a `:` separates the pin of a connection point (`-K1:13`), so a tag such as `-A1:B` would name the wrong device in a harness.
- **Git files in a new project folder:** a new project folder `Name.oecproj` gets a `.gitignore` that leaves out `/journal/`, `/.cache/`, `/.session/`, `/.save/`, `.lock`, `*.tmp`, `/output/` and `/backup.oecz` (`history/` is committed) and a `.gitattributes` that keeps the line ends of `history/` and of `*.jsonl` files unchanged.
- **Library item hashes:** the new command `list_library_items` lists the library items of
  a project (parts, symbols, title blocks, macros and the other kinds) with their kind, key,
  ID and content hash, which changes with every change of an item, a rename included where the
  item holds its name; an entry that has an empty key, shares its key with another entry, or
  has a key that gives the file name of another entry is named under `skipped`
  ([#663](https://github.com/nilres/OpenECraft/issues/663)).
- **More library items as files:** in a project folder, the forms of the report kinds, the rule sets, the plot style table and the dictionary are now files of their own in `library/general/<kind>/`, with a hidden ID each, like the other library items. A report form is named by its report, the plot style table and the dictionary are one file each; the dictionary gets the merge driver, so two branches that translate different texts merge without a conflict, and the first save of an existing folder adds its line to the `.gitattributes`. Folders of earlier versions open as before and their first save moves these items into the new files; items that a merge with a branch of an earlier version left in the older place are kept and moved too. Earlier versions refuse the folder and its archives instead of opening them without these items. A new rule set gets the first free name, so that every rule set keeps a file of its own.
- **Labeling schemes as library files:** in a project folder, the labeling schemes of the marking export are now files of their own in `library/general/labeling_scheme/`, with a hidden ID each that follows a rename, like the other library items; the other marking settings stay in `project.json`. Folders of earlier versions open as before and their first save moves the schemes into the new files; schemes that a merge with a branch of an earlier version left in `project.json` are kept and moved too, and an item that such a merge left in both places with different content (a scheme, a rule set or a report form both branches added under one name) stops the open with a message naming both files instead of being dropped. The order files of the library kinds now get the merge driver, so two branches that each add a scheme merge without a conflict; the first save of an existing folder adds the line to its `.gitattributes`. Earlier versions refuse the folder and its archives (archive version 6) instead of opening them without the schemes.
- **Library items with their own ID:** in a project folder, property arrangements, function definitions, property definitions, global replacement tables, page templates and layers are now files of their own in `library/general/<kind>/`, like parts, symbols, title blocks, plot frames, report schemes and macros. Every item file names a hidden ID (a UUIDv7) that stays with the item when it is renamed. Folders of earlier versions open as before, their items keep the IDs their files name, and the next save writes them in the new form; earlier versions refuse a folder or an archive written by this one instead of opening it with items missing.
- **Marking columns, report columns and favorites keep the order you give them:** the columns of an own labeling scheme move with *Move left* and *Move right* (new command `move_marking_column`, also on the command line and over MCP; a built-in scheme stays as it is: copy it to change it; `set_marking_scheme` now refuses a column listed twice). In a report form, *Move up* and *Move down* move only the shown columns, so a move is never lost behind a hidden column; for the built-in reports this is the new command `move_report_column`. Known limit: the command does not reach the columns of a report of a plugin, which the editor still moves. The favorites of the Insert center move with *Move up* and *Move down* in their context menu, over the favorites shown there, and the favorite plugin commands with the arrows beside them in the Plugin commands pane; this order is that of the Plugins tab, and favorites stay per user. The project files stay as they are.
- **Layers and cable cores are moved by commands:** *Move up* and *Move down* in the Layers pane change the order of the layer list (command `move_layer`; it is for display only and does not change what draws on top), and renaming and deleting a layer there run the new commands `rename_layer` and `remove_layer` (also on the command line and over MCP). The cable navigator lists the cores of a cable in their order, each with its wires, and moves them up and down (command `move_cable_core`; a core whose designation the cable has twice is not moved); wires keep their cores, and the next wire assigned to the cable takes the first free core in the new order. The project files stay as they are. Known limit: when two branches each change the layer list, or each move a core of the same cable, merging their project folders reports a conflict.
- **Terminals and plug pins are moved by commands, and new ones take their place by designation:** the commands `move_terminal` (a terminal before another of its strip, by designation or by its key such as `3@2`; in a strip with levels on its symbols its whole block moves) and `move_plug_pin` and `sort_plug_pins` (the pins of a plug) do what *Move up*, *Move down* and *Sort by designation* do in the terminal strip window and the plug window, now as typed undo steps; nothing is renumbered, and an empty `order` of `set_strip` sorts a strip by designation again. A terminal or pin that is not in the stored order of its strip or plug, such as one drawn after the order was changed, no longer goes to the end: it takes its place among its neighbours by designation (stored 1, 2, 3, 7, 8 and a new 5 shows 1, 2, 3, 5, 7, 8); one of a kind the order does not list, such as PE among numbers, still goes last. This changes what existing projects with a manual order show where such terminals or pins exist; the project files stay as they are. Known limit: when two branches each move a terminal of the same strip, or a pin of the same plug, merging their project folders reports a conflict in the file of that strip or plug.
- **Structure identifiers keep the order you give them:** *Move up* and *Move down* in the structure management move an identifier among the identifiers of its level (also the command `move_structure`, which moves codes of a page aspect too). The order is stored in the project; the device navigator, the structure overview report and structure templates follow it at once, the pages (and with them the page tree) at *Sort pages by designation*. It stays after a save, a rename within the level and a merge; nothing is renumbered. Identifiers in a level you never reordered stay sorted by text; in a reordered level, a new identifier goes to the end of the level, and one renamed onto another level loses its place there. Identifiers taken from a structure file into a level the project already has go to its end by text. A project you do not reorder is saved as before. An older version reading a reordered project shows the identifiers by text again and drops the order when it saves. Known limit: when two branches each reorder the same level for the first time and hold different identifiers in it, merging their project folders reports a conflict in the structure file.
- **Supplier STEP models:** models with elliptical or polyline edges import, and keep
  their surface colours; so do Rittal's enclosures, whose blends lie on self-intersecting
  tori.
- **Drawings apart in the project files:** a page of a project folder or split project is two files: `pages/<id>.json` with everything checks, reports and connections read (symbols, wires, definition points, texts, page properties) and, only when the page has any, `pages/<id>.graphics.json` with its lines and shapes, dimensions, pictures and the document of a document page. Changing a drawing changes only the graphics file, and two branches that change the drawing and the engineering of one page merge without a conflict. Folders and split projects of earlier versions are read as before; the first save or commit writes them in the new form. Project folders, split projects and archives (`.oecz`, also those of a single project file) written by this version cannot be opened by earlier versions.
- **New terminal strips and spare terminals:** New terminal strip… (Devices › Terminals,
  the strip list of the terminal strip window and the button of the Strips / plugs
  navigator) makes a strip without terminals; Add a spare terminal in the menu of a strip
  in the navigator adds one at its end, to be dragged into a page. The command line and
  MCP have them as `add_strip` and `add_spare_terminal`.
- **Panel layout pages grouped by panel:** the Pages navigator shows the mounting layout,
  drilling pattern and model view pages under Panel layout, one group per enclosure.
- **Page tabs in page order:** the page tabs, Ctrl+Tab and the tab shown after closing
  one follow the order of the pages (Move page up / down) instead of the order they were
  opened in.
- **Schematic page icon:** schematic pages have an icon of their own in the Pages
  navigator and on New schematic page.
- **Enclosures and panel items name their devices by hidden id:** the device of a panel item, the device an enclosure is the article of and the owners of both now follow the device, so a renamed device shows its new tag in the cabinet layout without a text edit, and a tag entered there that names a device joins it. Files and exchange formats are unchanged.
- **Project check and repair for the cabinet layout:** the check warns when an enclosure or panel item shows a tag other than the name of its device, and the repair binds it to the device of its tag.
- **One file per part, named by its number:** a project folder or split project keeps each part in a file named after its part number, in a folder per manufacturer prefix (`library/general/part/SIE/3RT2015-1BB41.json` in a project folder, `data/parts/SIE/3RT2015-1BB41.json` in a split project). The file holds the exact number; characters a file system or the browser could change or refuse, all characters beyond ASCII and reserved names of Windows are escaped, and a number with lower-case letters gets a short hash in its name, so two numbers that differ only in case never share a file. The merge driver merges a part file field by field, and two branches that change different parts merge without a conflict; the first save of an existing project folder adds the lines for the part files to its `.gitattributes` and keeps the others. Folders and split projects of earlier versions are read as before; the first save or commit writes the new names and removes the old ones, and earlier versions cannot open the result.
- **Parts server imports large catalogs faster:** the check for part numbers that
  differ only in case uses an index instead of reading every part, so importing a
  large manufacturer catalog (tested with 357,000 parts of an EPLAN export) no longer
  slows down as the database grows. The first start with an existing database builds
  the index once, which takes a moment on a large one.
- **More search filters in the data portal:** facets list up to 150 values, the most frequent ones where there are more (were 50 in alphabetical order, so on a large server manufacturers late in the alphabet could not be picked). The technical data offer *Series*, the product series from the type number (`3RT2015-1BB41` → `3RT20`; a part's own *Series* line wins), and *3D model*, *2D view*, *Datasheet* and *EPLAN macro* (`yes` for the parts that have one), in the editor's part browser and on the web page. Technical values without content (`-`, `?`, file paths an import put in the wrong field) are no longer offered, and HTML entities of imported texts (`&le;`) are shown as characters.
- **Parts server on large catalogs:** lists, searches, the dashboard and the accessories of a part are computed from a slim copy of the parts kept in memory, and only the parts shown are read in full: with 357,000 parts (about 90 GB) they answer in under a second instead of tens of seconds, and the dashboard no longer loads every part with its models. The index takes about 1.5 to 2 kB a part; on a host with little memory `search_index = false` (`--search-index false`, `OPENECRAFT_SEARCH_INDEX`) builds it for each request instead.
- **Parts server starts faster:** the clean-up of unused files at startup is skipped while nothing changed since the last one, and where it runs it reads the parts on all processor cores (on 357,000 parts: 600 s → 144 s).
- **Smaller PDF exports:** an image shown on several pages, such as the logo of a
  title block, is written into the PDF once and shared by the pages, and images and
  attached files are ASCII85 encoded instead of hex (1.25 instead of 2 characters a
  byte). A project of eight pages with a logo in its title block shrinks from 8.2 MB
  to 0.5 MB; the pages look the same.
- **Project IDs of copies:** a project folder written by *File › Save as…* (and `save_project --path` of the command line) starts as client 0: its new objects get a client number registered with its own project ID instead of going on with the client number and counter of the working copy it was saved from. A project folder copied by hand is recognised when it is opened while the folder this computer opened first with the same project ID is still there: the editor asks whether it gets a new project ID (*Give new ID*) or keeps it (*Keep*), and *File › Project information › New project ID* gives one later; the command line's `open_project` names the original in `copy_of`, `new_project_id` gives the folder an ID of its own and `new_project_id --keep` keeps it. A moved folder goes on as the same project, and no folder inside a git work tree is ever asked about, since a copy there cannot be told from a clone. Folders of earlier versions open as before.
- **Projects of a newer format are not opened:** the editor, the command line, the MCP
  tools, the project server and the git merge driver refuse a project written in a
  newer file format, name the format and the newest this version opens, and tell you
  to update OpenECraft ([#512](https://github.com/nilres/OpenECraft/issues/512)).
- **Imported single-line macros carry one conductor per pole:** an EPLAN single-line macro is now a single-line symbol of its device, so the single-line / multi-line check and the device status of the single-line diagram see it. A single-line wire between two points with stacked poles (`1/3/5`, `2/4/6`) stands for one conductor per pole, and the check reports a pole the schematic does not connect, such as `-Q1:6 – -Q2:5` (#418).
- **Symbols dropped onto a wire are inserted into it:** a symbol placed or moved onto a
  straight wire so that two of its connection points sit on it and face along it cuts
  the wire there; the pieces end at the connection points and the piece across the
  symbol goes. Before, the wire ran on across the symbol and left it unconnected.
  The command line's `place_symbol` and `place_part` report the wires cut.
- **Text contrast:** a slider next to the theme and the UI scale (*View › Appearance*, *File › Settings › Appearance*) makes the text of the user interface lighter in the dark theme and darker in the light one, up to about 10 : 1; at its left end the colours stay as before.
- **Older projects are written over on the command line only when you agree:** a project of an older file format opens and is read as before, converted in memory, and nothing is written. `open_project --upgrade` or `save_project --upgrade` agrees: the first write keeps the original as `<file>.format<N>.bak` (a project folder or split project as a copy of its whole folder, without `.git`) and then writes the current format; until then `open_project` and a change of a project folder say that nothing is written. `--project` reads such a project but refuses to write it and names `convert_project`, which now also converts a project folder in place. `vault_open --path` asks for `upgrade` before it writes over a local project of an older format. The batch of project properties, on the command line and in the editor's project management, skips such a file with an error instead of rewriting it (a dry run still lists its changes) ([#512](https://github.com/nilres/OpenECraft/issues/512)).
- **Checks in a worker of the web page:** in the web editor the project check runs in a
  worker beside the page after a project was opened, after an edit and after a change of
  the language, so the page keeps answering while it runs, and *Cancel* beside
  *Checking the project* in the status bar stops it at once; the results shown stay
  those of the state before until the next change; after pages, devices or wires were
  added or deleted, messages that point at a place are hidden until the project is
  checked again; after *Cancel* the counts of the status bar are marked as those of an
  earlier state, with *Check again* beside them, as are the title of *Messages*, the
  pane itself, whose CSV export waits for the next check, the counts of the backstage
  and of the assistant, and the messages the assistant sends along
  ([#771](https://github.com/nilres/OpenECraft/issues/771)).
- **Accepted messages while checking:** while the project is being checked or after a
  check was cancelled (on every platform), *Check settings* neither offers to remove
  accepted messages that the results of the earlier state lack nor shows them as still
  reported.
- **Check again:** *Project data › Check › Check again* (command `check_again`) checks
  the project as it is now, on every platform.
- **Translated status of the check:** *Checking the project* in the status bar and its
  tooltip are translated into the further languages.
- **The editor no longer freezes while it analyses an edit:** after an edit the netlists, wiring and device index of the project are built on a thread beside the window, and an edit during the build stops it and starts it again for the newest state. Until it is done the views show the analysis before (after a move or a text edit), or stay empty where pages, devices or wires were added or deleted; the status bar shows "Checking the project" meanwhile. Report tables are made beside the window too. Commands that write from the analysis (number wires, import a table, take over cable lengths, connection definitions, integration exports and imports) build it first.
- **The editor no longer freezes while checking:** after an edit the project check runs on a thread beside the window and the status bar shows "Checking the project" until it ends; the list of messages keeps the earlier results meanwhile. A new edit stops a check that is still running and starts it again for the newest state.
- **Block properties:** a property definition can have a format (the format language) that computes its value
  for every object. Names in the format are bound to the properties' ids when the definition is saved, so a
  renamed property keeps the same value and only its name changes in the format text (comments and layout stay).
  A name is read by the property it is bound to, whatever the text says now; a rename that the text cannot
  write (a key with a `-`, a word of the language) is refused, and a merge or a macro keeps every binding
  right when the ids change (a macro also brings the properties its formats read). A computed value is
  checked against the type of its property (a quantity keeps its full precision).
  Formats that read each other share one budget of 10,000 steps (the steps of the properties a format reads
  count in it) and nest at most 16 deep and 64 levels of syntax in all; a format that is
  over budget, reads itself in a cycle or reads a removed property shows `#ERR` with the reason instead of a
  value, and the other block properties are still computed. A value set at an override level the definition
  allows wins over the format; where no level is allowed, setting a value is refused. `define_property` takes
  `format`, and the new command `eval_format` shows the value, the steps and the properties a format reads
  (command line, MCP and the editor's plugins).
- **Names of devices, cables and harnesses saved as rows:** project files now keep the own part of each tag (`-K1`) once, beside the ids of its structure levels, so a renamed level changes one row and no tag; older files are upgraded when opened.
- **Check for irregular tags:** the project check lists device, cable and harness tags that cannot be built from structure and name (an aspect twice, the aspects in another order, blanks around the tag); they are kept as written.
- **Symbols name their device by its hidden id:** the tag a device symbol shows now follows the device, so a renamed device shows its new tag on every symbol of every page, and a tag typed into a symbol that exists joins that device. Files and exchange formats are unchanged.
- **Compiled formats:** every format of a block property now runs as a compiled program (constant work is
  folded and a `let` value is computed once), kept by the bound text so it is compiled once and again only
  when the format changes. The estimated cost of a format, the steps of its longest way through the program
  (what a set it reads may weigh in the project is counted), is shown in the property definition editor, and
  the new check "Expensive formats" warns about a format estimated at more than 2000 steps (a fifth of its
  budget). The new command `check_format` (command line, MCP and the editor's plugins) checks the text of a
  format without evaluating it: its syntax, the properties its names stand for and its estimated steps. The
  star-delta example has a block property, the drive label, computed from the drive power.
- **One expression language under the template formulas:** the formulas of project templates are now read by
  the new format language core (units, `let`, `match`, a step budget and a limit on the size of texts and
  lists; the base of the block properties of roadmap 2.7). Formulas written as before give the same values and
  the same messages; the one difference is that a formula nested more than 80 levels deep (a sum of more than
  80 terms, more than 80 `if` calls inside one another) is refused with "The formula is nested too deeply".
- **Function library of the format language:** a format of a block property can now call more than sixty functions, the
  same in the editor, in the command line and on the web. Text: `upper`, `lower`, `title`, `trim`, `part`, `left`,
  `right`, `pad`, `pad_left`, `pad_right`, `repeat`, `length`, `starts_with`, `ends_with`, `contains`, `index_of`,
  `count_of`, `split`, `like` and `ilike` (wildcards `*` and `?`), `digits`, `lang` (one language of a multilingual
  text) and `format(value, pattern)` for numbers (`#,##0.00`), dates (`dd.MM.yyyy`) and quantities (`0.0 mA`).
  Mathematics: `exp`, `ln`, `log`, the trigonometric functions (they take radians or an angle such as `90 deg`),
  `deg`, `rad`, `trunc`, `round_even` (half to even), `round_to` (to a step such as 0.5), `clamp`, `gcd`, `lcm`,
  equality within a tolerance (`near`, `near_percent`) and the logic functions `nand`, `nor`, `xnor` and `implies`.
  Also `lookup` in a list of pairs, `on_error(value, fallback)`, the units `convert`, `unit_of` and `value_of`, and
  dates (`date`, `year`, `month`, `day`, `weekday`, `day_of_year`, `days_between`, `add_days`, `add_months`,
  `add_years`), which only know the dates they are given and never read the clock. The mathematics comes from one
  portable library, so a result has the same last digit on every platform. Every call counts in the step budget by
  what it does and by the size of the texts it looks at, and a call with constant numbers or dates is computed when
  the format is compiled. The formulas of project templates keep the functions they had.
- **Regular expressions in formats:** the format language of block properties has `regex_match`, `regex_find`,
  `regex_find_all`, `regex_replace` (with `$1` and `${name}` for the groups), `regex_split` and `regex_captures`.
  Patterns have Unicode classes, named groups, the flags `i`, `m`, `s` and `x`, and also backreferences and
  look-arounds. A pattern that backtracks past the steps a format has left gives an error value instead of
  freezing the editor, the same on every computer. A pattern written in the format is checked when the format is
  saved.
- **Replacement tables:** `replace(value, "colours")` maps a value to another text, for example `PE` to
  `green-yellow`, from a table of the project or of the property library; a table written in the format
  (`replace(value, [["PE", "gn-ye"]], "colours")`) is asked first and may fall back to a stored one, and a table of the
  project may fall back to the global one of the same name. A value no table lists stays as it is. The commands
  `define_replacement_table` and `remove_replacement_table` (command line, MCP and the Plugins tab) keep the
  tables; the global ones travel with the exported property library. A table that a format uses cannot be removed.
- **Sets, filters and aggregates in formats:** a format of a block property can now read sets of objects and
  calculate with them. A path leads through the functions of a device (`device_functions`), the connection points of a
  function or a device (`connection_points`), what a connection point is wired to (`target`, through the points
  where wires meet), and to the page and the project, so that `sum(connection_points.target.cross_section)` adds
  the cross-sections of everything a device is wired to. A condition in square brackets filters a set
  (`connection_points[kind = "PE"]`), and `filter`, `map`, `sort`, `distinct`, `first`, `last`, `nth`, `any`, `all`
  and `none` work on sets and on lists, with the names of the element read first inside them. The aggregates
  `count`, `sum`, `avg`, `min`, `max`, `median`, `mode`, `stddev` and `distinct_count` take a set or a list; of an
  empty set they give 0 for `count`, `sum` and `distinct_count` and an empty value for the others, never an
  error. A set is read as one read and every element costs one step of the budget, so the estimated cost of a
  format grows with the sets it reads in the project. The editor, the command line and the web run the same code
  on the tree and on the compiled program, with equal results.
- **Exports can be cancelled:** an export that runs beside the window now shows how far it is in the status bar, with a Cancel button that stops it at its next step. The layout of the 3D view runs on the same cancellable jobs; imports of large files still run to the end, without a Cancel button.
- Internal: the find, potentials, languages, inspection, tables and compare panes work on the open project (session) and their own state instead of the whole editor, and change the project through edits of the session.
- Internal: the requests, revisions, report blocks and cables panes work on the open project (session) and their own state instead of the whole editor, and change the project through edits of the session.
- Internal: the pre-planning, process, harness and project template panes work on the open project (session) and their own state instead of the whole editor.
- **Property arrangements as library items:** a placement scheme is a library item of the project folder (`library/general/property_scheme/`) and goes through property library files with its new entries and defaults. A scheme can name a default for each symbol variant (`set_default_property_scheme`; a function definition has its scheme already): a symbol placed without a scheme gets it. Schemes have entries for the connection point designations and the contact image of a coil (text settings, height, angle and shift; the contact image stays upright), drawn on screen, in SVG, PDF and DXF; `arrange_symbol_text` sets them at a symbol and a scheme keeps them.
- **Editing and finding arrangements:** `edit_property_schemes` changes a setting of many schemes at once and places them again at their symbols, the editor applies the settings of a placed property to all schemes, `list_unused_property_schemes` and the check "Property arrangements" find schemes nothing uses, and the editor lists and removes them.
- **Property arrangements with every placement setting:** a placed property text has the settings of an
  arrangement, grouped as text (font, width factor, bold, italic, underline, colour, layer, visible, name),
  format (12 alignment positions, angle, line spacing, languages stacked, side by side, one or neutral),
  text box (frame, fill, leader line), alignment box (fixed width and height, line breaks removed, no
  hyphenation, shrink to fit), value and unit (display unit, decimal places, zero as blank, date format)
  and position (docked to another text above, below, left or right so that docked texts move together
  and never overlap, centring, base point, X and Y from the page path). Every setting is drawn on screen,
  in SVG, PDF and DXF, kept by schemes and set with the existing command `place_property`; the editor shows
  them under each placed property. Files without the settings load and draw as before.
- **Faster after an edit:** the editor now reads only the pages and enclosures an edit changed into its analysis (netlists, device index, panel wiring) instead of comparing every page of the project again; a language switch compares none.
- **Changing released pages through the next revision:** an edit that would change released pages (renaming a device, cable or structure identifier, a table cell, a symbol on a page, the letter codes) is no longer just refused. The editor names the released pages and offers to start the next revision, which keeps what they look like, unlocks only those pages and makes the change as one undo step; release it again afterwards. On the command line and in MCP every command that changes the project takes the parameter `start_revision` for that yes. Pages that a subproject holds stay locked.
- **Report blocks and pre-planning follow a renamed structure level too:** the project file (format 7) names the structure identifiers of report blocks and pre-planning segments by the id of their row as well, so renaming a level changes one row and none of their texts (fewer changes for version control, project folders and the project server). Files of the formats 0 to 6 open as before (converted when opened); an older version of OpenECraft cannot read a format 7 file, so open it with this version.
- **Renaming a structure level no longer rewrites page files:** the project file (format 6) names the structure identifiers of pages and structure boxes by the hidden id of their row instead of by text, so renaming a level changes one row of the structure data and none of the structure fields of any page file (pages with device tags of that level still change until the tags follow, a later step; fewer changes for version control, project folders and the project server). Files of the formats 0 to 5 open as before (converted when opened); an older version of OpenECraft cannot read a format 6 file, so open it with this version.
- **Structure identifiers in the file format 5:** every level of a structure identifier (`A1` and `A1.P2` of `=A1.P2`) has a permanent hidden id, and the project file holds one row per level with its own text. Renaming a level changes one row and keeps its id, also across undo, save and reload. Files of the formats 0 to 4 convert when they are opened (a copy stays as `<file>.format<N>.bak`); older versions open a file of the new format read only. Structure template files keep their form.
- **Renaming a device follows it everywhere:** after a rename of a device or of a structure level, these still named the old tag and now take the new one: wiring marks, frozen routes, control points and the laying of wires, tubes and cables, inspection results and sources, solar arrays on the plot and on roofs (device, earthing, combiner, inverters of the strings), the busbar of earth electrodes, the motor that drives a pump or compressor, the source and target of cables, and the connectors and end treatments of harnesses.
- **Renaming a structure level** also changes the report blocks and the pre-planning segments that use it.
- **Tags with the aspect `#`:** a device tag such as `#S1-K1` and a page designation such as `#S1` are accepted.
- An edit of the editor (a move, a drag, a command on one page) now costs time in proportion to the pages it changed instead of comparing and copying the whole project; a frame without an edit compares nothing.
- **3D routing follows the edits it depends on:** the routes of cabinets, rooms and line-ups that share no space are searched in groups; moving a part in one cabinet routes only its group again, the others keep their routes.
- **Overrides per property:** a property definition names the levels at which a value may
  be set (project, function definition, single object; all by default, so no existing
  property changes). A value set for the whole project (`set_project_defaults`) applies
  to every object of the property's kinds below the function definition and the object's
  own value; a value overridden on one object stays when the project default changes. The
  properties panel marks an overridden value and offers Reset to inherited
  (`reset_property`); the definition editor has a check box per level. Formats follow
  with roadmap 2.7.

- **Faster 3D view without a graphics card:** the painting order of the equipment only
  compares boxes that overlap on the screen (zoomed out on 10,000 boxes about 11 ms
  instead of 420 ms).
- **Report tables are kept between edits:** the rack elevation and the PV strings report are computed again only when the panel layout, the parts or the language changed; the other reports are computed again after every change, as before.
- **Defined properties in the editor and the tables:** the property definition editor sets
  the object classes a property applies to, a quantity with its unit group and display
  unit, bounds and a pattern; the value of a quantity is typed as `5.5 kW` or as a number
  with a unit chosen in a list. The tables of devices, cables and pages get a column for
  every property defined by the project, in the unit asked for (`table_get` takes
  `units`), edited, filled and exported as CSV like the others. The star-delta example
  gains a drive power in kW on its motor.
  A number typed into such a column is read in the unit the column shows, a CSV names the
  column by its property key, and the device list report gets the same columns.
- **Search and filters read defined properties:** Find has a kind "Properties" that matches
  the values of the properties the project defines, and the `find` command takes `property`
  (key, short name or title) and `compare` (`> 2 kW` matches 5500 W, in any unit of the
  property); the table filter accepts `power > 2 kW` as well as text, in the editor,
  `table_get`, `table_replace` and the command line. An unknown property or a unit of
  another group is refused with a message. `{prop:...}` in forms also takes short names.
- **Property values resolve through one chain:** a property without an own value takes the
  default of the function definition, then part data, then the definition default, in an
  order fixed in code; the properties panel and `get_properties` now name part data as
  its own origin (`part`) instead of `default`.
- **Forward-only file versions:** fields of a project file this version does not know
  (from a newer version or a plugin) are kept when the file is saved, at the project, its
  pages, symbols, wires and texts, devices, cables and property definitions, also in split
  projects and archives. Older files are converted when opened, with a backup of the
  original, and `convert_project` converts them without opening the editor.
- **Faster clicks in large 3D layouts:** a click in the 3D view finds the device under the
  pointer through the tree of the boxes instead of projecting the whole scene (about a
  microsecond on 10,000 boxes).
- **Smoother large 3D layouts on the graphics card:** the 3D view draws only the equipment in view
  (about a fifth to half of the vertices of a 10,000 box field, for a few tens of microseconds on
  the processor), the picture stays the same.
- **Checks say what they read:** a check of a plugin can say `"scope": "local"` or `"global"` in its answer to `describe` (default `global`), and a check in Rust can declare the part of the project it reads and then runs again only when that part changes ([plugins](docs/plugins.md)).
- **Library items are files:** a project folder holds the parts the project uses, its user
  symbols, title blocks, plot frames, macros and report schemes as readable files, one per item,
  in `library/general/<kind>/` (pretty JSON, the same bytes under every save, so they
  merge as text in git). A save rewrites only the items that changed, keeps an item file
  another program changed, and moves the items of a folder written before out of its
  `data/` files. A project archive (`.oecz`) carries the `library/` files.
- **Property paths and queries:** `query_property` finds the objects of a class whose property has a value or satisfies a comparison such as `> 5 kW` (paths like `device.rated_power`, `rated_power` or `device.part.manufacturer`; quantities are compared in SI). `define_property` takes `id`, `kinds`, `unit_group`, `bounds` and `pattern` and the type `quantity`, `list_property_definitions` shows id, kinds and unit group, and `rename_property` gives a user property a new key and keeps its id and values.
- **Commands are recorded:** a command of the Plugins tab, the command line, the MCP
  server and the website demos runs as one transaction of the project's operation log,
  named after the command and the front end. A command that fails changes nothing; the
  devices following structure boxes and the cable glands added after it are undone
  with it. Opening or replacing a project starts the log anew.
- **Property values as rows:** the values of custom and unit properties are stored as
  property rows (file format 4, converted when a file is opened) and merge per object and
  property in shared projects. Values of properties this version does not know, for example
  from a newer file, are no longer lost when the project is saved: they are kept, and
  Project information and `project_info` show their number. Redefining a custom property
  with another unit group (or a quantity as another type) is refused while it has values,
  also by a property library import, and saving a quantity property again no longer
  multiplies its default. Inserting a subproject brings the custom values edited in it,
  and revisions and project comparisons see changes of custom values.
- **Macros carry their property definitions:** a saved macro keeps the user defined
  property definitions its values use. When it is inserted into a project that lacks
  them, the project setting *Property definitions of inserted macros* (Settings ›
  Further project settings: ask, take over, do not take over) decides; the editor asks
  with a dialog, the command line and MCP take them over unless the setting is
  "never". Older macro files load as before.
- **Property catalog on the website:** `reference/properties/` lists every built-in property by object
  class and category, and a page for every property (`reference/property-<key>/`, in English,
  German, French and Spanish) gives its key, permanent id, object classes, data type, unit,
  selection list and whether it is read only; a new property gets its page with the next
  build, a test fails otherwise.
- **Polish texts of copper bars and drilling patterns:** the checks of copper bars and
  busbars, the drilling pattern report (holes, slotted holes, threads, holes and
  cutouts) and the bill of materials options of assigned parts are translated into
  Polish.
- **Title blocks from DXF and DWG drawings** (#420): `title_block_from_dxf` (a command
  of the sheets plugin, with the `content` of a DXF file; `title_block_from_file` reads
  a DXF or DWG file on the command line) makes a title block of the project from a
  block of a DXF drawing (or the drawing itself) inside a rectangle (`area`, else its
  extents): lines cut at its edges, with their weights (own, by layer, by block or the
  constant width of a polyline), polylines (their bulges as arcs of lines), circles and
  arcs as lines, texts with their alignment, height and width factor (also that of
  their text style; multiline texts on their attachment point), attributes and
  attribute definitions as the placeholders given for their tags or texts (`map`:
  `DRAWINGTITLE1={page.description};JOBNO={project}`), aligned and fitted texts fitted
  into their length, nested blocks exploded (on layer 0 their elements take the layer
  of the block reference), layers that are not plotted (off, frozen, not to plot,
  `Defpoints`) and invisible attributes left out. A rectangle lower or narrower than
  the title block area sits in its bottom right corner; a higher one needs its height
  as the frame's `title_height`. It goes in through `set_title_block` and answers its
  size and the attributes without a placeholder.
- **Copper bars in the panel layout** (#421): `place_copper_bar` places a copper bar in
  its enclosure: the middle of its start on a face (`x`, `y`, `z`) or at a connection
  point of a device (`to=-Q1:2`), the direction of its first segment (`along`) and of
  its width (`across`, by default the one for which a bend up turns the bar into the
  enclosure), the offset between the equal bars of its count (`pitch`, by default side
  by side across the bar, the busbar distance of the class rules apart; at most 16 are
  placed) and what its ends are joined to (`start_joint`, `end_joint`; `to` joins the
  start to its device); `clear` takes the place away, and a bar made anew with
  `add_copper_bar` keeps it. The bar's profile is swept along its segments and bends as
  a solid: the 3D view and the 3D exports (glTF, STEP, IFC, …) show it bent as it is
  made, and the mounting layout draws the bars placed on its face. The panel checks take
  the bars as items of the collision class *Busbar system*: collisions with the items
  (with the 3D models of devices that have one) and with the other bars, between the
  equal bars of a count, with the walls, the door clearance, the mounting plate and the
  sheets of the mounting planes, the distances of the class rules, and the ventilation
  clearances and the service space of the devices; a joined end is not checked against
  what it is joined to over its joint (as far as its end holes reach), nor the bar
  against the clearances and the class distances of what it is joined to. `copper_bars`
  lists the place of each bar.
- **Drawing of the copper bars** (#421): the new report *Copper bars* (`copper_bars`)
  lists the copper bars with profile, count, developed length, bends, holes, slotted
  holes and problems. On a report page it is drawn for the workshop, two bars a page:
  the flat pattern of each bar with its outline, bend lines, holes and slots with their
  sizes, dimensioned from the start of the bar and from its lower edge, the bent shape
  with the outer length of each segment, and the bends with angle, direction, radius and
  place in their bending order; a report form without `graphic` shows the list. Like
  every report page it is in the PDF and DXF exports; a page output to another project
  draws the bars of the project it comes from.
- **EPLAN symbol definitions from a project export** (#398): given an EPLAN project
  export (PXF, known by its content whatever its extension), `import_eplan_symbols
  --path <export.epj>` reads the symbols of the symbol libraries it carries and adds
  them as the definitions `user:eplan-lib:LIBRARY:NUMBER:VARIANT` that give the
  placements of window macros their connection points: the connection points with
  their directions and the graphics of each variant, Y down. `--symbols` names the
  symbols (`IEC_symbol/20/0`, `SPECIAL/70` for all variants); without it the tool reads
  the masters its parts' macros could not map that the project has no definition of,
  so definitions drawn by hand stay, and with `--refresh` also the project's
  definitions. A definition of the same key is replaced, so a changed library symbol
  is refreshed (the command `merge_symbol_definitions` adds it under a new key
  instead), and the result names the replaced keys. The drawing plugin's command
  `import_eplan_symbol_definitions` does the same with the text of the export, so the
  editor and other plugin hosts can run it. Only the symbols asked for are parsed: a
  project export of 400 MB is read without a tree of the whole file.
- **Every drilling pattern of an EPLAN part, front cutouts of plate devices** (#417):
  the EPLAN parts reader took only the part's own drilling pattern. It now reads every
  `constructionPosition` with its offset: the first further pattern of cutouts only is
  the part's front cutout (`front_cutouts`, part data `Front cutout`), the others (rear
  connection, turned by 90°, further cutouts) are kept in its mounting data
  (`patterns`), also when their definitions are in files of their own beside the parts
  XML. A device on the mounting plate whose part has a front cutout gets it in the door
  in front of it, so `drilling_pattern`, `machining_plan --face door` and `cnc_program`
  of the door include the front of a circuit breaker on the plate (not for an assembly,
  which has no door), and the manufacturing checks cover them also in a door with
  nothing mounted in it; a part's door cutout stays its cutout when it is mounted in the
  door. The part editor draws the front cutouts in its preview and has a table of them.
- **A device fitted with a further drilling pattern of its part** (#417): a device or
  accessory takes one of the further drilling patterns of its part instead of the
  part's own (*Drilling pattern* in its properties, `pattern` of `set_panel_item`, the
  item lists the `patterns` of its part): a circuit breaker for rear connection gets the
  holes and the stud cutouts of that pattern in the plate, its hole size where the
  pattern has none. A device in the door keeps its door cutout when the pattern has no
  cutouts. A part that does not have the pattern (anymore) is drilled with its own, and
  the manufacturing checks warn about it; changing the part of the item drops a pattern
  the new part lacks.
- **EPLAN connection symbols in window macros** (#419): T-nodes, angles and double
  junctions of an EPLAN window macro become T-junctions, corners and crossings of the
  page, interruption points the interruption point symbol with their name (turned
  towards the connection point in line with them), connection definition points without
  graphic connection definition points and structure boxes structure boxes with their
  aspects, instead of unresolved placements. The arms of a connection symbol come from
  the connection points of its definition `user:eplan-lib:SPECIAL:NUMBER:VARIANT` and the
  placement's rotation, the source and targets of a T-junction from their order; without
  the definition it stays unresolved. A macro with such objects is a window macro also
  with a single device, also untagged, and inserting it (`insert_macro`, `place_part`,
  the editor) draws the automatic connections between its items, so its wires appear;
  they belong to its macro box, so updating and saving the box keep them. `place_part`
  turns and mirrors its connection symbols with the devices. With *Auto-connect* on, the
  editor also connects the connection points still free with the page.
- **Project description on several lines** (#420): `{project.description}` joined the
  lines of the project description into one, while `{page.description}` and
  `{prop:project.description}` kept them. It now keeps them too, so a job title of
  site, board and tag stands on three lines in a title block, a drawn form or a
  special text. A cell sized for one line takes the new `{project.description.line}`,
  which joins the lines as `{project.description}` did before: change own title
  blocks whose description cell has room for one line only.
- **Copper bars with hole patterns and slots** (#421): a hole of a copper bar has a place
  across the bar as well as along its segment, and may be a slot, so bolted joints with
  two or four holes across a wide bar and slots for adjustment can be entered
  (`add_copper_bar --holes "0:40:13.5 a-25; 0:40:13.5 a25; 1:200:11 s30"`: `a` the
  distance from the middle across the bar, `s` the length of the slot). The checks keep
  a web to the edges and between the holes and slots (the new rule `min_web` of
  `copper_bar_rules`, a multiple of the thickness: 0.5, at least 1 mm), and keep slots
  out of the bending zones over their whole length;
  `copper_bars` lists `across` and `slot`; the busbar machine program punches each hole
  where it is across the bar (new last column `Across`, mm from the middle of the bar,
  only when a hole is off the middle, so programs handed off before stay the same)
  and a slot with a
  punch of its size, otherwise with hits of the round punch of its width at most half
  of it apart.
- **Texts of DWG drawings keep their characters**: a DWG drawing imported as a page
  lost every character beyond ASCII (`mm²` became `mm�`), because its texts, written in
  the drawing's code page, were read as UTF-8. They are now read in the code page the
  drawing names (`$DWGCODEPAGE`), characters beyond it included.
- **DXF and DWG sheets** (#401): the DXF and DWG exports take the option *Sheets*
  (`sheets`): every page becomes a paper space layout of its own, named after the
  page, with its paper size and on the layers of the export, in a DXF or DWG of
  AutoCAD 2004 (AC1018) in millimetres that opens on the first page; model space stays
  empty. Texts keep characters beyond ASCII (`mm²`). Without it the pages stand side by
  side in model space as before. In the editor the export asks for both: a
  page left empty exports every page.
- **Symbols as blocks in DXF and DWG** (#401): the DXF and DWG exports write every placed
  symbol as a block reference, so a device is picked as one object in AutoCAD. Its
  device tag, function text, connection point designations, label and placed
  properties are attributes (`TAG`, `FUNCTION_TEXT`, `PIN_1` …) that can be read and
  edited as data, with the full device tag and the symbol as hidden attributes
  (`OEC_TAG`, `OEC_SYMBOL`). Equal symbols share a block named after its content, the
  same in every export; on sheets the blocks are defined once for all layouts. The
  option *Explode* (`explode`) writes single lines and texts as before. The DXF import
  leaves hidden attributes out.
- **DXF of AutoCAD 2004** (#401): the DXF export is a drawing of AutoCAD 2004 (AC1018)
  instead of R12, like the DWG export, in millimetres and ASCII (characters beyond it as
  `\U+XXXX`), with OpenECraft's layers by kind, its solid and dashed line types and
  the text style `OEC` (Arial) that every text and attribute uses, also on sheets.
  drawing names (`$DWGCODEPAGE`), characters beyond it included. The same holds for
  DXF files of AutoCAD 2004 and older that are not UTF-8, and the DXF file the website
  converts a DWG drawing to keeps its texts in the code page it declares.
- **Symbols from a picture** (#423): *From image…* in the symbol editor makes a user
  symbol of a PNG or JPEG picture, or of the lines, shapes and texts of an SVG drawing,
  40 mm wide with its top left corner as the insertion point; its connection points are
  then set in the editor. The command `create_symbol_from_image` (command line, MCP)
  does the same with a width and height in mm, named connection points
  (`VIN:0,8;GND:40,8`) and a library.
- **Plot frames with strips on all sides** (#420): a plot frame can repeat its row
  labels right of the drawing area and its column labels below it, above the title
  block (*Row labels also on the right*, *Column labels also at the bottom*), and keep
  its own distance of the border from the top and bottom paper edges (a 400 x 280 mm
  border on A3: 10 mm left and right, 8.5 mm top and bottom). Columns and rows, and with
  them the cross references, divide the drawing area between the strips; older frames
  stay as they were. `set_frame` takes `margin_y`, `right_strip` and `bottom_strip`.
- **Narrow lettering in title blocks** (#420): texts of title blocks and drawn report
  forms have a width factor like the texts of the pages (0.8: the narrow lettering of
  CAD title blocks), drawn so on screen and in the SVG, PDF and DXF / DWG exports, in
  the form editor's *Width factor* and as `width_factor` of `set_title_block`. The
  maximum width of a text measured its value with an estimate narrower than the
  letters the exports draw (`DRAWING SCALE` at 1.5 mm: 12.1 mm estimated, 15.7 mm
  drawn), so capitals ran over their field; it now takes the widths of the letters as
  the PDF and SVG exports draw them (Helvetica-Bold for bold texts), with the width
  factor. Title blocks imported from EPR files no longer keep a tenth of a field free
  for the old estimate.
- **Plain holes are through holes in the drilling pattern** (#417): a hole of a plain
  diameter (`Mounting holes: Ø6: …`, an EPLAN drilling position of type 1) where the
  plate takes tapped holes was listed as *Tapped hole* with an empty thread, and as
  `Drill + tap` in the NC data (CSV), although it is only drilled. The drilling pattern
  report and page now call it *Through hole*, the NC data `Drill` and the enclosure
  configurator export `through`.
- **Paste on another page at the same place** (#413): elements copied or cut on one
  page and pasted on another went to the pointer or the last point clicked, so a
  circuit moved to another page lost its place in the columns and rows. On another
  page Paste now puts them at the coordinates they had, as long as they and the
  graphics of their symbols lie in the drawing area of the page; on their own page, on
  a page that already holds them at that place, or when they do not fit, they go to
  the pointer as before.
- **Maker's enclosure models with fixing lugs** (#405): the 3D model of a maker's
  enclosure part was used only when it had the enclosure's size within 2 %, so a
  wall-mounted enclosure whose model includes its fixing lugs, hinges or lock showed
  plain walls. A model larger than the enclosure is now used when its body (found by its
  outer walls) has the enclosure's size: moved so that the body lines up with the
  enclosure, never scaled. A model of another size is still not used: the check
  *Maker's enclosure models* warns, and the answer of `add_enclosure` / `set_enclosure`
  says so (`model_not_used`: both sizes).
- **Parts files stay off the public parts server** (#402): the command line and the MCP
  server read the public parts server when no server is given, but no longer send
  changes there. `parts_import`, `parts_save`, `parts_attach`, the catalog, user and
  access tools and the other writing parts tools need a server named with `--server`,
  `OPENECRAFT_SERVER` or `parts_connect --url`; without one they stop before anything
  is sent and say so. Sign-in data (`--token`, `parts_connect` with a user and password
  or a token) are not sent to the preset server either.
- **Fuse disconnection times within their curves** (#400): far beyond its band a gG
  or aM fuse got an extrapolated disconnection time of nanoseconds (2.7e-9 s for a
  10 A gG fuse at 4 kA). The bands of the fuses now end at 4 ms, the time the
  let-through energy already took there, and a manufacturer's curve at its last time:
  a fault current beyond them is shown as `< 0.004` in *Short circuit and
  disconnection* and as `disconnection_below_curve` by `short_circuit`, and the
  disconnection and withstand checks compare that shortest time. Selectivity by the
  time-current bands no longer counts on times below it.
- **DXF / DWG import keeps curves and layers** (#399): circles, arcs and ellipses of
  an imported drawing became runs of short lines, a polyline separate lines, and the
  drawing's layers were dropped. Circles, arcs and full ellipses now stay such shapes
  (also in blocks turned, mirrored or scaled alike in x and y), a polyline one
  polyline with its bulges as arcs, a spline a polyline along its curve (from its
  control points, knots and weights) and a part of an ellipse a polyline along it. The
  layers of the drawing become layers of the project with their state (off or frozen:
  hidden, locked, not plotted) and colour; layer 0 is the page's default layer, and
  elements on layer 0 of a block take the layer of the block reference. A layer of the
  project of the same name in another case takes the elements of a drawing's layer; a
  drawing exported by OpenECraft brings its elements back to the layers they came from
  (white layers keep the default colour). The import tells
  the drawing elements and the layers (`shapes`, `layers` of `import_dxf` /
  `import_dwg`).
- **Missing 3D macros are reported** (#398): a 3D macro a part of an EPLAN parts XML
  file names (`P_ARTICLE_MACRO`) that is not found next to the file, or that has a name
  found more than once, is reported in the part's EPLAN diagnostics (import dialog,
  `import_eplan_symbols`, `parts_import`) like a missing 2D macro, instead of being
  skipped without a word. A note on the 3D macro of a part with a 2D macro is no longer
  lost when the 2D macro is read. Such a note alone does not replace the representations
  of the project's copy of the part, nor list the part among the devices of the Insert
  center.
- **A folder of EPLAN macros into the symbol library** (#398): `import_eplan_symbols
  --path <folder>` without `--part` imports every window macro (`.ema`) below the folder
  into the project's symbol library, with one report per file (symbols added, the
  report of each representation, or why the file was not read). The symbol library holds
  no 3D models: a 3D window macro imported on its own gives its model to the project
  part named with `--part` (`import_eplan_symbols --path relay_3D.ema --part ACME.RELAY`);
  without one its size and triangles are reported.
- **Workspaces per monitor setup:** the places of the main window, the windows of panes
  and the windows of projects (position, size, maximized) and the arrangement of the
  panes are kept in one JSON file per setup of the monitors (`workspaces` folder of the
  data of the app), as you move them. When a monitor is unplugged or plugged in again,
  the file of the new setup comes back by itself, with its windows brought onto a monitor
  that exists; the workspace, the ribbon and the navigator tab stay as they are.
  Desktop only, and only where the system lists its monitors (Windows so far); the
  places of dialogs are not kept.
- **Several projects open at once:** *File › Open › Open project in new window…* and
  *View › New project in new window* open a project in a window of its own beside the
  open ones; each window names its project (and marks unsaved changes with a star), the
  page of the first project stays in the main window. The panes without a project of
  their own (navigator, properties, tools) show the project of the window in front, a
  pane moved into a project's window belongs to it. Closing a window closes its project;
  with unsaved changes the window stays and says so. Desktop only: the browser has one
  window and keeps one project.
- **Project folder (`.oecproj`):** a project can live in a folder with `Name.oecproj` (name,
  file format, project ID, standards), `project.json`, `pages/`, `data/`, `documents/` (embedded
  files by their hash), `models/` and `library/` (see *Library items are files*). `convert_project` (command line, MCP) turns `.oec`, `.oecp`
  and `.oecz` files into one (a backup of a converted original stays beside it) and a folder
  exports to `.oec` (library). The editor (Save As with a `.oecproj` name), the command line, MCP
  and the project list open and save `.oecproj` files; a save keeps files that another program
  (a pull) changed meanwhile and tells so; old files open unchanged.
- **Archive of a project folder (`.oecz`, version 3):** the archive of a project opened from a
  `.oecproj` folder holds the files of the folder (`Name.oecproj` with its project ID and standards,
  `project.json`, `pages/`, `data/`, `documents/`, `models/` and `library/`, never locks, temporary
  files, journals, `.cache/`, `output/` or `history/`), written by the editor and by `archive_project`
  and `convert_project`. Opening it as a project folder (`ProjectFolder::import`) unpacks it into a
  new or empty folder and keeps the project ID; names that leave the folder are refused. Archives of
  version 1 and 2 and of projects without a folder are read and written as before.
- **Saved per operation (project folders):** a project opened from or saved to a `.oecproj` folder
  writes every finished change (also undo and redo) to the folder at once, only the files that
  changed, so Save is no longer needed and nothing is lost when the program stops. A failed write
  leaves the project marked unsaved and says so; files another program changed are kept. The
  command line and MCP write after every command. On the desktop a new project is saved as a
  project folder by default (Save and `new_project` with a path without extension); other project
  files are saved by Save as before, and the web editor keeps its single file. Limit: the files
  of one save are written one after the other and not journaled across files yet (unlike a
  split project), so a crash in the middle of a save can leave a mix of old and new files.
- **Model view pages with section, exploded view and hand dimensions:** *Layout
  space › Production › New model view page* adds a page with a parallel projection of
  the enclosure and everything in it (front, right side, top or isometric). The page
  properties cut it open at a plane (*Section*, any axis, either side), move the parts
  apart along an axis (*Exploded view*) and carry hand dimensions between two points of
  the model, measured in mm; *Section view on or off* and *Exploded view on or off*
  switch the first two on the page at hand. The settings are kept with the page
  (older files open unchanged). Commands: `add_page --kind model_view --enclosure`,
  `set_page --view --section_axis --section_at --section_flip --explode --explode_axis
  --dimension`.

- **Plot style tables and output modes:** File › Import › *Import plot styles…* reads an
  AutoCAD plot style table, colour-dependent (`.ctb`) or named (`.stb`), and keeps it in
  the project. The PDF and SVG exports print through it: the table changes the colour,
  screening and line weight of the lines (named styles follow the plot style of a layer).
  The new export option `output` prints in `colour`, `grey` or `bw` (black and white),
  also for the HTML print document; the tool `import_plot_styles` reads a table from the
  command line and MCP. Light fills of plates and panels follow the output mode alone.
- **Start page in File › Home:** the Home page of the File tab lists the recent projects
  and the example projects together; a click opens one.
- **DXF / DWG import as symbols:** `import_dxf` and `import_dwg` with `symbols` turn the
  blocks of a drawing into user symbols (library DXF), their references into placed
  symbols and their attributes into the device tag, function text, label, article and
  properties of the device (`TAG` and `NAME` set the tag by default; `attributes` chooses
  the mapping, e.g. `NAME=tag,RATING=device.technical`). Scaled or mirrored references
  stay graphics.
- **PDF/A and PDF layers:** the PDF export (File > Export, `export pdf`) has two new
  options. *PDF/A-3b* embeds every font, writes XMP metadata, the file identifier and an
  sRGB output intent (an ICC profile written by the program from the sRGB primaries, no
  third-party profile); part 3 is used because the files of document pages are attached.
  *Layers* put the drawing into optional content groups a viewer can switch, one per
  layer of the drawing and per kind of line (wires, texts, frame, cross references …).
  Stream lengths of all PDF files are now exact. To check a file with veraPDF:
  `verapdf --flavour 3b file.pdf` (`cargo test -p openecraft-core -- --ignored pdfa_passes_verapdf`).
- **Warnings instead of reconnecting moved devices:** the new wire setting "List a
  warning per line instead of reconnecting moved devices" (wire settings, command
  `wire_settings`, `warn_moved`) leaves the lines of a moved device where they are.
  The check "Lines left by a move" lists a warning for each one that still ends open.
  Off (the default), moving reconnects the lines with corners as before.
- **Layer manager:** a layer sets the line type (solid, dashed, dash-dot), line weight,
  text height, bold and italic, transparency and plot style name of its items, besides
  colour, visibility, locking and printing. Screen, SVG, PDF and DXF draw the same
  (transparency mixes the colour with the paper; in DXF the settings are on the layer
  itself). An item keeps a weight or dashing of its own. *New items go onto these layers*
  chooses the default layer of shapes, texts, dimensions and images; the layer chosen in
  the editor wins. Older projects open with the settings unchanged.
- **Cross-probing reaches the bill of materials and the PLC overview** (#266): clicking a part
  number in the bill of materials or a card in the PLC points selects its device on the page, in
  the panel layout and in the 3D view, and what is selected in the schematic or the layout marks
  the device's lines in the bill of materials and its card in the PLC points. The probed device is
  one shared state of the session (`openecraft_core::cross_select::probe`).
- **Page in a window of its own:** *View › Page in new window* (or the pane menu of the
  page tab) shows the page in a window with its own ribbon, to move to another monitor;
  every command works there and edits stay in step with the main window, which keeps
  the start page when the page was its only document. *Page back to main window* (or
  closing the window) puts it back. Dragging a tab out of the window is not done yet.
- **Wires between two points of one device** (#404): a wire from one connection point
  of a device to another of the same device (a link between two auxiliary contacts of a
  contactor, `-K1:53` – `-K1:83`) was left out of the panel wiring. It is now routed
  like any other wire, with its length, in the panel wiring report, the wiring
  checklist and the wire list (once, also where the schematic runs from the one point
  to the other and back); the 3D routing leaves it out and the 3D views draw it only
  when it is selected. Wires between two devices on one item (the coils of a valve
  terminal) are still laid and drawn in 3D. Only the same point drawn twice and points
  bridged inside the symbol stay without a wire.
- **Multi-pole single-line EPLAN macros** (#418): a single-line placement names one
  connection designation per pole and side (`1;2;3;4;5;6` for three poles) on the two
  points its symbol draws. With a definition `user:eplan-lib:LIBRARY:NUMBER:VARIANT` of
  the two points it is no longer refused for a different pin count: every point gets one
  pin per pole in the order of the designations (`1` top, `2` bottom, `3` top, …), so
  one definition serves every pole count. The designations of the pins on one point are
  written once, as `1/3/5`, instead of on top of each other (on every symbol), and are
  placed together (Property placement shows one row for them).
- **Connection point fields wide enough** (#409): the *Connection points* of the
  Properties pane showed every designation in a field two characters wide, so `X4.24V`
  or `X2:15` were cut off. A symbol with one connection point (a device connection
  point) gets a field as wide as the other fields, wider for a longer designation;
  with several, each column of the rows of four is as wide as its longest designation,
  also with the larger spacing of tablet mode.
- **Plug tag once per row** (#410): plug pins and sockets of one plug placed side by
  side in a row (same tag, at most 20 mm apart) show the plug tag only at the first of
  them, like the terminals of a strip; before, every pin and socket wrote it and the tags
  ran into each other.
- **Wire processing machine formats:** the wire processing list of a harness is also
  exported for Komax (`wire_komax`, CSV), Schleuniger (`wire_schleuniger`, XML) and
  Rittal Wire Terminal (`wire_rittal`, CSV): one wire per row in processing order with
  cut length, colour, cross-section, stripping lengths, terminals and seals; every row
  names its harness and both ends, so wires that share a number stay apart. The vendors
  publish no complete file specifications, so the column names are the commonly
  documented shape and may need mapping in the machine's import profile.
- **Faster import of EPLAN catalogs whose parts share macros**: `parts_import` reads and
  decodes a macro shared by a family of parts once for all of them, and the files of
  the parts no longer make it send the parts a few at a time. Each folder of a catalog
  is listed once when looking for the macros and pictures of its parts, which makes an
  import from a network share or a mounted folder several times faster.
- **Faster 3D view of large layouts:** both the processor and the graphics card draw
  only the equipment in view, and a click searches only it for what it picks; zoomed out
  on 10,000 boxes the processor drawing takes about 11 ms instead of 420 ms. Nothing
  looks different.
- **PLCnext export:** *File › Export* writes the PLC points as global variables of a
  PLCopen XML file (IEC 61131-10) with their `%IX` / `%QX` addresses, which Phoenix
  Contact PLCnext Engineer imports (exporter `plc_plcnext`); analog points have their
  data type, an elementary one of PLCopen or else a derived type of that name.
- **Object snaps and a spatial index per page:** *Edit > Object snap* snaps the pointer to
  endpoints, midpoints, intersections, perpendicular feet, tangent points and centres of
  wires, lines, polylines, circles, arcs and the connection points of symbols, with a marker
  and the name of the snap at the pointer (perpendicular and tangent start from the last
  point of the wire or graphic being drawn). Selecting and snapping look only at the items
  near the pointer through an R-tree of the page, so both stay under 1 ms on a page of
  50,000 objects.
- **Hidden object ids and file format 3:** every object of a project carries a
  permanent hidden id of a client number and a counter (the devices too: by tag, so a
  rename keeps it), and the project holds the table of its clients. A local install is
  client 0 with the ids 1, 2, 3 and so on; copies and pasted objects get new ids.
  Projects are written in format 3 only; files of the formats 1 and 2 are converted when
  opened and the original is kept beside them as `<file>.format<N>.bak`.
  Older versions open format 3 files and warn that saving loses data.
- **Units module:** `openecraft_core::units` knows the units of 15 groups (length, power,
  temperature, pressure, flow, ...), converts between them, reads typed values such as
  `1,5 kW` or `20 °C` (decimal point or comma, grouped thousands) and shows a value in a
  unit. It has no user interface yet; later features use it for properties.
- **PLCnext export:** *File › Export* writes the PLC points as global variables of a
  PLCopen XML file (IEC 61131-10) with their `%IX` / `%QX` addresses, which Phoenix
  Contact PLCnext Engineer imports (exporter `plc_plcnext`).
- **Wire processing machine formats:** the wire processing list of a harness is also
  exported for Komax (`wire_komax`, CSV), Schleuniger (`wire_schleuniger`, XML) and
  Rittal Wire Terminal (`wire_rittal`, CSV): one wire per row in processing order with
  cut length, colour, cross-section, stripping lengths, terminals and seals. The vendors
  publish no complete file specifications, so the column names are the commonly
  documented shape and may need mapping in the machine's import profile.
- **Arrow keys in the ribbon:** with the key tips on (Alt or F10), the left and right
  arrow keys move through every ribbon tab, wrapping around at the ends.
- **Command line (roadmap 1.17):** the status bar has a command line (Ctrl+Shift+K or
  Home › Find › Command line). Type the name of any command of the editor or of a plugin
  (`save_as`, `zoom in`, `align_items`) or a short alias (`l` line, `rec` rectangle, `c` circle, `m` move, `sa`
  save, `u` undo, and more) or a word of its title in your language, and press Enter;
  the best match is shown while you type, Esc clears. Typed points of the status bar
  also take a length and an angle: `@50<30` is 50 mm from the last point at 30 degrees,
  counter-clockwise from the right. Window selection (drag from left to right: items
  inside) and crossing selection (from right to left: items touched) were already in the
  page editor and are covered by more tests. Still open: dynamic input at the cursor.
- **Faster 3D view when zoomed in on a large panel layout:** the processor drawing of the
  3D view and the picking of a click leave out the equipment outside the view, found with
  a bounding volume tree over the boxes (`openecraft_parts::bvh`). In a field of 10 000
  boxes, a view of a part of it takes 19 ms and the whole field 420 ms. The whole field
  is still slow (ordering all pairs of boxes), and the graphics card drawing is unchanged. Nothing looks different.
- **Add pane in the pane menu:** the three-dot menu of a pane lists the closed panes
  (tools, navigators, Insert center, properties, layout panes), by area as in
  *View › Panes*, and adds the one picked as a tab beside the pane.
- **The parts server's dashboard no longer runs out of memory:** opening the web page
  read every part with its 2D and 3D models into memory to draw the dashboard, which a
  database with large models could not afford; the server was stopped by the system
  and the page answered with an error. The dashboard now counts the parts one at a
  time.
- **Internal separation of assemblies** (#416): partitions and the new **barriers**
  (covers of insulating material; *Layout space › Draw › Barrier*, `add_mounting_plane
  kind=barrier`) divide a cabinet into compartments, drawn edge on as solid strips in
  the front views and a barrier in amber in the 3D view. Each cabinet takes a form of
  internal separation to IEC 61439-2, 8.101 (1, 2a, 2b, 3a, 3b, 4a, 4b; the section
  *Mounting planes* of its properties, `set_enclosure separation=2b`), and the check
  *Internal separation* reports busbar systems, devices of functional units and
  terminals in a compartment the form does not allow; the functional units come from
  the main circuits of the schematic at the busbar systems. `list_compartments` lists
  the compartments with what is in them. A device on a busbar system may reach through
  a partition or a barrier. The industrial main distribution example declares form 2b
  for its distribution cabinet.
- **Busbar ratings** (#416): the check *Busbar ratings* compares each busbar system of
  the panel layout with the short-circuit currents at its bars: the rated short-time
  withstand current (`Rated short-time withstand current: 25 kA 1 s`, `Icw`; above it
  the energy the protective device upstream lets through counts) and the rated peak
  withstand current (`Rated peak withstand current: 52.5 kA`, `Ipk`), and the rated
  currents of the devices it feeds with the diversity factor with its rated current.
  The busbar systems of the catalog have the data. The climate panel of an enclosure
  is called *Cooling estimate (IEC 60890)*: it sizes the cooling and is not the
  temperature-rise verification of IEC 61439-1. A load calculation without loads no
  longer shows `-0.00`.
- **Assembly ratings** (#416): an enclosure, or the left enclosure of a line-up for the
  whole line-up, holds the ratings of its assembly (IEC 61439): rated current InA,
  rated diversity factor, Icw with its time, Ipk, Icc with the largest protective device
  it holds for, degree of protection and form of separation, in the panel *Assembly
  ratings (IEC 61439)* of its properties and with the command `assembly_ratings`. The
  check of the same name compares InA with the incoming protective devices, the current
  that can flow in (through them, the devices upstream or from the supply) and the
  outgoing circuits with the rated diversity factor (IEC 61439-2, table 101), and Icw
  (or the energy the protective device before the incoming terminals lets through),
  Ipk and Icc with the short-circuit currents at the incoming terminals and on the
  busbars; Icc needs a protective device at or upstream of them, not larger than the
  one it holds for. The new report *Assembly ratings (IEC 61439)* lists them for each
  assembly like a rating plate, with what it is built into. The project template
  *Distribution board (IEC 61439)* now starts with a small board: the enclosure +DB1
  with its ratings and mounting layout, the supply, an incoming fuse and three outgoing
  circuits, and the assembly ratings report.
- **Temperature-rise verification** (#416): the report and the check *Temperature-rise
  verification (IEC 61439-1)* verify every enclosure by calculation (10.10.4), with
  every circuit at 80 % of the rated current of its devices: a single compartment up to
  630 A within the permissible power loss of its enclosure part (`Permissible power
  loss: 250 W`, `Power loss at 20 K: 87.2 W`), otherwise up to 1600 A by the method of
  IEC/TR 60890, the air temperature rise at mid-height and at the top from the effective
  cooling surface, the ventilation openings and the horizontal partitions, compared at
  every device with the highest ambient temperature of its part (or the limit of the
  layout checks for devices without data). The enclosure
  panel *Temperature-rise verification (IEC 61439-1)* takes the partitions and openings
  and shows the result, the command `temperature_rise` the factors; the template
  *Distribution board (IEC 61439)* lists the report.
- **Short circuits through fuse switches and current transformers** (#416): the
  short-circuit, selectivity and load calculations follow the mains through fuse switch
  disconnectors, fuse disconnectors and the primaries of current transformers, so the
  devices behind a metering get their currents through the supply cable and their
  device upstream (the short-circuit report of the industrial main distribution lists
  every strip and breaker). A conductor ending at a smaller protective device, a tap
  from a busbar, is protected against overload by it (IEC 60364-4-43, 433.2.2). New
  catalog parts: Hager NCN miniature circuit breakers of 10 kA (the examples use them
  where 6 kA are too little) and NH1 solid links (the isolation before the generation
  meter of the metering example, whose conductors behind the 160 A coupling switch are
  now 70 mm²). The wires to the incoming fuse switch of the pump cabinet in the
  building example are 16 mm², the switch turned over beneath a higher duct.
- **Devices fed at their even connection points** (#416): the short-circuit,
  selectivity, overload and busbar calculations and the distribution board reports
  find the line side of a device from the supply instead of its designations, so a
  fuse switch or a switch turned over (fed at 2, 4, 6) protects and feeds what lies
  behind its odd connection points. The distribution busbar, the coupling switch and
  the busbar of the inverters of the metering example get their currents through the
  supply cable; its feeder of the general consumers has 63 A fuses, selective to the
  125 A fuses before the meter, and the message that its coupling switch is not
  selective to them is accepted with the reason. Accepted selectivity messages stay
  accepted when the language changes, and the commands that check a project on their
  own (harnesses, wiring, project figures) apply its check settings like the editor;
  the summary of a project on the command line counts only the open messages.
- **T-junctions turn to their wires when placed** (#395): a T-junction placed on a
  straight wire kept the direction of the tool (stem down), so a connection point
  above a horizontal wire got no wire, and on a vertical wire the T did not fit the
  wire through it. The T-junction and corner tools now turn the symbol so that its arms
  take the wires already there and, with Auto-connect on, the most connection points
  facing it (the tool's own direction where several turns do as well); the preview
  shows the wires Auto-connect will draw. Without anything to connect, the message
  says that Auto-connect found nothing instead of asking for the three wires by hand,
  and "1 connection drawn automatically" is translated into all languages.
- **Updates on macOS that cannot replace the app** (#506): an app the editor cannot
  write (started from the disk image, from the read-only copy macOS starts of an app
  not moved to Applications with the Finder, or in an Applications folder of a
  standard user) is only told of a new release instead of failing to replace it. When
  macOS refuses the replacement, the downloaded disk image is kept: *Install OpenECraft
  … by hand* in the status bar opens it to drag the new app into Applications, the
  message names the setting that allows it (System Settings › Privacy & Security ›
  App Management) and *Install update* tries again without downloading it again.
- **Windows updates with OpenECraft programs still running** (#509): the silent setup
  of an update could not close a program of the installation that went on running (the
  command line or an MCP server of an AI client, another OpenECraft window asking about
  unsaved changes), so it rolled back and the editor stayed at its version without a
  word. The setup now moves the running programs aside first: they keep running until
  they end, the new version is installed, and the next setup removes the old files. It
  writes its log to `%TEMP%\openecraft-update\setup.log`.

## [0.1.5] - 2026-12-04

- **Circuit simulation** (#263): the circuits of a project are simulated. Push buttons,
  switches and protective devices are operated, relays pick up and drop out after their
  times, on- and off-delay contacts follow, lamps light, motors run, power supplies and
  transformers feed their circuits; every potential has its voltage and every device its
  current and power (direct, single- and three-phase circuits). Values the project has no
  data for are assumed and listed (report *Simulation: assumed values*). A project keeps
  **scenarios**: steps that operate devices, let time pass and say what is expected
  (`press -S1; wait 0.2; release -S1; expect -K1 on; expect -P1 current > 0.05`); the
  check *Simulation scenarios* plays them and reports what they did not expect, the
  reports *Simulation: voltages and currents* and *Simulation: scenarios* list the
  results. Command line and MCP: `simulate`, `list_simulation_devices`,
  `set_simulation_scenario`, `list_simulation_scenarios`, `delete_simulation_scenario`
  and, step by step, `simulation_step`, `get_simulation_state`, `stop_simulation`.
  Plugins add **device models** that tell the simulation what a symbol is in the circuit
  (`Registry::device_model`, `device_models` of external plugins). The editor has a
  **Simulation workspace** (Tools › Simulation, F5 runs and ends it): the page shows the
  running simulation, live wires red, the return path blue, dead wires grey, working
  loads orange and actuated contacts green with the paths they close. A click on a push
  button presses it for a moment (Shift+click keeps it pressed), a click on a switch, a
  protective device or a sensor changes it over. The time can be paused, stepped by
  10 ms, reset and slowed down to 1/100; the pane *Simulation control* lists the devices
  with their state, voltage and current and the scenarios of the project, which are
  written, played and checked there. While the simulation runs the pages cannot be
  edited; a changed project starts at rest again. The pointer over a wire or a symbol
  reads **voltage, current and power** there, beads run along the wires in the
  direction of the current, and the pane *Timing diagram* shows the states of the
  devices over the time; Alt+click on a wire or a symbol adds its voltage or current as
  a probe. Export saves the page or all pages in the simulated state (SVG, PDF), the
  timing diagram (SVG) and the recorded values (CSV); the same are the exports
  `simulation_svg`, `simulation_pdf`, `simulation_timing` and `simulation_traces` of
  the command line, after a scenario or steps. The **PLC runs a program in Structured
  Text** (IEC 61131-3: assignments, IF, CASE, FOR, WHILE, REPEAT, the timers TON, TOF
  and TP, the counters CTU and CTD, the edges R_TRIG and F_TRIG, SR and RS) cycle by
  cycle: its inputs read the voltages of the circuit, its outputs feed it. The pane
  *PLC program* holds the program and its cycle time and lists the inputs, outputs and
  variables to watch and to set by hand; a click on an input or output on the page
  sets it too. Scenarios set and expect variables of the PLC (`set Reset on`,
  `expect Count = 3`), the project check reports a program that cannot be read, and
  the commands `get_plc_program` and `set_plc_program` read and write it from the
  command line and for AI agents. **Protective devices trip**: a circuit breaker, a
  fuse or a motor protection switch with a part carries an overload for the time of
  its characteristic and opens a short circuit at once; the short-circuit current of
  the supply point limits what the mains deliver. **Faults** are put into a device
  with the right mouse button in the pane *Simulation control* or by the steps of a
  scenario (`fault -M1 short`, `fault -K1 open`, `fault -P1 earth`, `repair -M1`): a
  short circuit, an interruption or an earth fault. **Diodes and LEDs** conduct in one
  direction only, and a motor that runs shows whether it turns forward or in reverse
  (`expect -M1 forward`). **Motions**: what the circuit moves takes its time and
  actuates its position switches. A cylinder of the fluid plan extends while the coil
  of its valve is on and goes back by its spring or by the second coil; the position
  switches linked to it are actuated at the ends of its way. A project adds motions of
  its own (a slide, a part on a conveyor, a level: pane *Simulation control* ›
  *Motions*, commands `set_simulation_motion`, `list_simulation_motions`,
  `delete_simulation_motion`) with the devices that move them, the time for the way
  and the part of the way each position switch is actuated on. The pane shows where a
  motion is and puts it there by hand, the timing diagram draws its way, and scenarios
  put and expect it (`set -MM1 100`, `expect -MM1 on`, `expect Slide > 50`). A position
  switch put by hand stays until its motion passes it.
  **Cables lose voltage**: a core of a cable with a length and a cross-section has the
  resistance of its conductor, what it feeds gets less voltage and a relay behind too
  long a cable does not pick up; the pointer reads the loss in volts and percent, and
  the report *Simulation: voltage drop of the cables* lists it. **Motors start**: a
  motor takes its starting current (property *Starting current ratio* or `Locked rotor
  current` of its part, otherwise 5 times the rated one) until it has come to its speed
  in its *Run-up time*, and a motor that is **blocked** (`fault -M1 blocked`) keeps it
  until its protective device trips. **Contacts bounce** with the option *Contacts
  bounce when they close* (pane *Simulation control*, command `set_simulation_options`):
  a contact that closes opens and closes twice more within the *Bounce time* of its
  device. **Pressures and flows**: the fluid power plans are calculated with the
  circuit. Sources, pumps and compressors feed their lines, 3/2, 4/2 and 5/2 valves
  follow their coils, non-return valves, flow control valves and pressure regulators do
  their work, and a cylinder moves by the pressures on its piston as fast as its valves
  and hoses let it (properties *Piston diameter*, *Piston rod diameter*, *Stroke*, *Flow
  rate*, *Operating pressure*). Hoses under pressure are red and vented ones blue, the
  pointer reads pressure, flow and the speed of a piston, Alt+click records the pressure
  of a hose, and the report *Simulation: pressures and flows* lists them. The symbol of
  the 5/2 directional valve shows its positions by its port numbers (1 to 2 at rest).
  The **demo project** (example
  *4 · Conveyor with PLC and control cabinet*) has a PLC program, a part that travels
  on the conveyor past the proximity switch and four scenarios; the **website** runs
  the simulation live (*Simulate* in the schematic demo: click the push buttons on the
  page, read voltages and currents under the pointer, play the scenarios). The
  documentation has a chapter [Circuit simulation](docs/features/simulation.md), and
  the texts of the simulation are translated into all 20 languages.
- **AI subscriptions in the assistant**: the AI assistant of the desktop editor also
  works with a Claude, ChatGPT or Gemini subscription instead of an API key. *Settings ›
  AI assistant › Add an AI service* offers *Claude subscription (Claude Code)*,
  *ChatGPT subscription (Codex)* and *Gemini subscription (Gemini CLI)*: the editor runs
  the agent program installed and signed in on this computer for each request, so it
  never sees the account. The program reaches the open project only through the tools of
  the editor (an MCP endpoint of its own), its changes wait for approval like those of
  the assistant, each request stays one undo step, and a chat goes on with the session
  of the program.
- **Split projects in the web editor**: opening the index file (`.oecp`) of a split
  project asks for its folder, and the browser reads the files of the project from it
  (other files and hidden folders such as `.git` are not read); a browser that cannot
  hand over folders says so as before.
- **Saving back in the web editor**: in Chromium browsers (Chrome, Edge) *Save* writes a
  project opened in the browser back where it came from: a project file (`.oec`), an
  archive (`.oecz`, written anew) or the folder of a split project, where only the
  changed files are written and those of deleted pages and records removed. The
  browser asks for the right to write at the first save. A save into a folder is
  refused when another program (git) changed a file it would write or remove since
  the project was opened, and a folder with a stopped save of the desktop program is
  not opened. After *Save as*, *Save* no longer writes to the file opened before.
  Other browsers download a project file.
- **Macros of EPLAN catalogs in folders below**: a parts XML file that lists the
  parts of several folders (such as a vendor's catalog of a product family next to the
  folders of its products) finds the macros and pictures it names in those folders by
  their path. Before, only the files next to it were found and the parts got the error
  "Missing EMA" instead of their macro. Only files below the folder of the XML file
  are taken, and macros of the same name in different folders stay apart.
- **Large EPLAN catalogs import with little memory** (#408): `parts_import` of an EPLAN
  parts XML file reads the macros, pictures and 3D models of a few parts at a time,
  merges them and uploads them before it reads the next ones, in requests of at most
  8 MB (also from the parts manager). A catalog of 132 parts with 139 macros took 2 GB
  of memory and now takes about 140 MB, the parts server about 120 MB instead of
  460 MB; the parts, files and renames on the server are the same. The parts server
  needs less time for an import:
  it reads only the file lists of a part and its history to see which files are left,
  searches the database for unused files only when a change drops a file, and reads
  and writes the models of a part at once (the same import now takes 15 s of its
  processor time instead of 31 s, importing it again 24 s instead of 119 s).
- **Faster start of the parts server**: on start the server deletes files no part
  refers to. On SQLite it now finds the files still in use in one pass over the parts
  and their history instead of one pass per file, so a server with thousands of
  attachments (macros of a vendor package) starts in seconds instead of not coming up
  for many minutes.
  Imports get faster for the same reason: a change of many parts with attachments
  makes one pass instead of one per file.
- **3D macros of current EPLAN versions** (#398): the meshes of EPLAN 3D macros with
  normals, as most macros saved by EPLAN 2026 and 2027 have, are read. Their parts got
  no 3D model before, and the import said their bodies had no mesh this version reads.
- **History retention of the parts server**: how much history each part keeps is a
  setting now, `--history-keep` (default 20, as before) and `--history-max-age-days`
  (no limit by default), also as `OPENECRAFT_HISTORY_KEEP` /
  `OPENECRAFT_HISTORY_MAX_AGE_DAYS` and `history_keep` / `history_max_age_days` in the
  configuration file. The newest entry of a part always stays; lowering the limits trims
  the history at the next start. Administrators trim it and compact the database at
  once with *Compact database* on the web page (*Export and backup*) or in the parts
  manager (*Users*), the command line tool
  `parts_compact` (optionally with lower limits) or `POST /api/v1/compact`; files only
  the removed versions used are deleted, and SQLite makes the compacted copy while the
  server goes on serving, so that large EPLAN imports no longer leave gigabytes of old
  versions behind.
- **Compressed parts database**: the SQLite storage of the parts server keeps the part
  data, models and macros, the history and the files (EPLAN macros, XML, text; images
  and archives as they are) compressed with zstd. Databases of earlier versions are read
  as they are; *Compact database* compresses their rows. **This is one way:** a server of
  an earlier version cannot read a database (or a `GET /backup` file) this version wrote,
  and would hand out compressed bytes as files, so take a backup before updating if you
  may need to go back to an earlier version.
- **SolidCraft designs** (#387): the native files of the parametric CAD SolidCraft
  (`.sc`) are read and written wherever 3D files are. A part takes a design as its 3D
  model (part editor, parts manager, Autodesk Vault): the bodies of the model SolidCraft
  keeps with the design, placed by its components, B-rep faces tessellated from their
  exact NURBS form, mesh bodies as they are. The panel layout and the harnesses are
  exported as designs (*Panel layout in 3D (SolidCraft)*, *Harnesses in 3D
  (SolidCraft)*; exports `solidcraft` and `harness_solidcraft`): a component per
  enclosure or harness with a coloured mesh body per item, z up. The data portal files
  `.sc` files as 3D models.
- **Readable T-junctions**: the wire to the second target of a directed T-junction now
  bends into the junction's diagonal instead of starting at its point, so the branch
  leaves the through wire at an angle and no longer looks like a small triangle. The
  diagonal takes the wire's colour (wire colours by potential, two-colour wires) and
  its selection; a wire between two T-junctions on neighbouring grid points bends at
  both ends. The variants in the Properties pane and the T-junction tool show the same.
  Crossings and bridges are drawn as before.
- **Contact images that can be placed** (#386): the contact image of a thermal overload
  relay no longer lies on the conductor of its third pole: coils and overload relays draw
  it right of all their connection points. Dragging the contact image of a selected
  symbol places it by hand, *Reset* in *Property placement* puts it back.
  *Connections › Cross references…* draws contact images below the symbol or at the
  bottom of the page (a symbol can have its own place), and *Also for other devices with
  auxiliary contacts* gives motor protection switches, circuit breakers and the other
  main functions a contact image of their contacts too. Commands `place_contact_image`,
  `set_cross_references --contact_image_place --contact_image_devices`.
- **Order data in the device list** (#363): the device list and the panel legend show
  the manufacturer, type number and order number of a device's parts (columns
  *Manufacturer*, *Type number*, *Order number*, shown when a listed part has a value;
  in report forms and drawn forms as `{Manufacturer}` …). A device with several parts
  has one row per part, its own values in the first row and its tag in every row; the
  form option *Leave repeated values of the first column blank* shows the tag once.
- **Structure overview, cable totals and duct and rail totals** (#354): three new
  reports. *Structure overview* lists every structure identifier and page aspect code
  (`=POWER`, `+CAB1`, `&EFS` …) with its description and the number of pages and
  devices that use it, in the order of the page tree: the legend at the front of the
  documentation. *Cable totals per type* sums the cable lengths per part, or per type,
  cores and cross-section, for ordering from drums. *Duct and rail totals (stock bars)*
  sums the cut lengths of the wiring ducts and mounting rails per part and gives the
  bars to order: of the part's `Stock length`, of the length of a part sold by the piece
  or of the panel rule *Stock length*; the panel rule *Busbar systems in the duct and
  rail totals* (`panel_rules --busbars_in_totals`) lists the busbar systems in it too.
  The check of profiles longer than the stock takes
  the length of a part sold by the piece too. Report names `structure_overview`,
  `cable_totals`, `ducts_rails_totals`.
- **Copied PLC symbols stay analog** (#388): a copy of the PLC analog input or output
  made in the symbol editor kept its drawing but became a PLC digital input, with bit
  addresses (`I0.0`) instead of words (`IW64`). A PLC connection point now carries its
  signal type (digital or analog input or output), which a copy keeps and the symbol
  editor sets for a symbol of the function *PLC connection point*. Copies made before
  get theirs back there.
- **Parts server behind Cloudflare Access**: with `cloudflare_access` in the access
  settings the parts server signs users in with the token of a Cloudflare Access
  application (Entra ID or another identity provider): it checks the signature with
  the team's keys, creates the account of the user at the first request and takes its
  groups from the token; the users list shows when Access last signed each one in.
  `--trusted-proxy` (`trusted_proxies`) counts failed sign-ins
  for the client a reverse proxy such as cloudflared names. See
  [docs/access-control.md](docs/access-control.md). The project server takes the same
  setting and `--trusted-proxy`: its web page and a web editor on the same host sign in
  through Access, and the desktop editor signs in with *Sign in with Cloudflare Access*
  in the project server settings; a user the server knows needs no user name for
  locks. The servers fetch the keys of Access at the start, refuse changes that
  pages of other sites send with the cookie of Access (behind a trusted proxy that
  rewrites `Host`, its `X-Forwarded-Host` names the host asked for), and keep email
  addresses for the users of Access when users register themselves.
- **Remembered parts-server sign-ins**: the editor and the parts manager save the sign-in
  of a parts server in Windows Credential Manager (*Remember sign-in*, removed by
  *Sign out*); the command line and the MCP server use it when no token is given.
- **Sign-in with Cloudflare Access** (managed OAuth): the editor and the parts manager
  show *Sign in with Cloudflare Access* when Access in front of the parts server asks for
  a sign-in (in the data portal and in the server settings of the parts management,
  which also gained the user name and password of the data portal); the web browser
  opens the sign-in of the identity provider (e.g. Entra ID),
  and the sign-in is kept in Windows Credential Manager and renewed, one program at a
  time. *Cancel* ends the wait for the web browser, and the other functions stay usable
  meanwhile. The saved sign-in comes before a token typed in, as Access lets no other
  token through. The command line and MCP sign in with `parts_sign_in_access`
  (`parts_sign_out_access`) and use it for every request, also when a token of the
  server is given (`OPENECRAFT_TOKEN`); a refusal of Access says to sign in. The sign-in pages must be
  https, and a sign-in is never sent to another server when its address is edited.
- **Servers and web editor under a path**: `--base-path /parts` (`base_path`) lets the
  parts server and the project server answer under a path, for a reverse proxy that sends
  the whole address on (one Cloudflare Tunnel hostname for all of them), and still at the
  root. Their web pages and the web builds of the editor and the parts manager use
  relative addresses; the editor's Docker image takes `OPENECRAFT_BASE_PATH`.
- **Server pages behind caches**: the web pages of both servers name their scripts,
  styles and logo with the hash of their content (`common.js?v=…`), so browsers and a
  cache in front such as Cloudflare keep them for a year and never mix a new page with
  old scripts; a version that is not the one of the file served is not kept. Behind Cloudflare Access the page shows the user Access signed in
  instead of its sign-in form; *Sign out* ends the sign-in of Access.
- **Servers of a hosted web editor**: `partsServer` and `projectServer` in `config.js`
  beside the page (`OPENECRAFT_PARTS_SERVER_URL`, `OPENECRAFT_PROJECT_SERVER_URL` in the
  Docker image) are the servers the web editor and the web parts manager start with,
  e.g. `/parts` for a parts server on the same host. A server address the user never
  changed gives way to them, and the requests of the web builds send the cookies of
  their own site, so servers behind the same Cloudflare Access as the page work with
  its sign-in.
- **Part pictures in symbols** (#367): the symbol editor's tool *Part picture* draws a
  placeholder for the product picture of a part of the device, as fields are for texts:
  the picture of its main part, of the part at a position of its parts list or of the
  part assigned to the function, fitted into the placeholder keeping its aspect ratio,
  centred and upright. One symbol so shows the picture of any part on overview, network
  or bus pages; a part without a picture shows a fallback image of the symbol, or
  nothing. Drawn on the page and in PDF and SVG exports (DXF: its frame); a changed
  picture of the part shows up at once.
- **Cross references of interruption points with the device they land on** (#364):
  *Connections › Cross references…* sets the text of the cross reference of
  interruption points as a pattern with placeholders: `{ref}` (the reference as before,
  the default), `{page}`, `{column}`, `{label}`, `{device}` and `{device.short}` (the
  device the conductor reaches first from the counterpart: a terminal, plug pin or
  device connection point) and `{pin}` (its connection point, `1:a`, `3@2`), so that
  `{device.short}:{pin} {ref}` shows `-XD1:1:a /3.2`. A placeholder without value drops
  its separator; a point can have its own text in its property *Cross reference text*.
  Command `set_cross_references --interruption_text`.
- **PDM document links stay with their page:** the document number, revision and state
  a PDM system gives a page belong to the page itself, no longer to its name, so pages
  of different structures with the same name (`=A1/1`, `=A2/1`) each keep their own and
  a page keeps its link when it is renamed or moved to another structure or document
  kind. Report and configurator pages generated again keep the links of the pages they
  replace. Exchange files name pages by their full name; an import also finds a page
  renamed or moved since the export. A link of an older file belongs to the one page
  with its name and moves to it when an import changes it; links no page or several
  pages have are kept and the check names them. Projects with links by page are saved
  in file format 3.
- **Letter codes of the project's own** (#358): *Structure management › Letter codes ›
  Codes of the classes* lists every letter-code class with the letters of its symbols
  and its code, and the codes can be changed there (`-QA1` for a contactor, `-SJ1` for a
  push button): the scheme becomes the project's own, starting with the codes of the one
  chosen before, and a project template passes it on to the projects created from it.
  Commands `list_letter_codes` and `set_letter_code`; `renumber_devices --letter_codes`
  first gives the devices whose letters do not fit the code of their class.
- **Macros from the command line and MCP** (#360): `save_macro` saves items of a page
  or a whole page as a macro, or a further variant of one, in a macro library file with
  the project data it uses, as the editor does; `list_macros` and `delete_macro` show
  and remove the macros and variants of the file; `insert_library_macro` inserts one of
  its macros in a variant. `insert_macro` takes a library too, with the macro's name and
  variant; both place a window macro as a macro box, as the editor does, and insert a
  page macro as a new page. `make_macro` returns a macro as JSON.
- **Macros keep their strip, plug and PLC data** (#361): a copied selection or window
  macro carries the order, jumpers and levels of its terminals, the pin order of its
  plugs and the PLC cards of its points with their stations. Inserted terminals and
  pins take the next free numbers in that order, with the jumpers under new numbers and
  the spare terminals on a new strip; a jumper to a terminal outside the macro is left
  out. A plug the project has already gets a new tag, like a device, instead of growing
  past the pins of its part; PLC points on a card the project has take its next free
  addresses, and a card the project lacks is added with its station.
- **Report pages of plugins in exports** (#366): the rows of a plugin's report may say
  which page they lead to (`targets` of the answer to `report`), so a table of contents
  built by a plugin is clickable in the PDF like the built-in one. A frozen table keeps
  where its rows lead (`links`, page ids). The PDF of a project archive now has the
  report pages of the loaded plugins too; a report page whose plugin is not loaded and
  that has no frozen table says so instead of staying empty. Every request to an
  external plugin names the language the texts are generated in (`lang`).
- **Meter cabinet wizard and the rules of the grid operators** (#265): *File › New ›
  Meter cabinet wizard…* plans a meter cabinet and its distribution from a few answers
  (site and grid operator, building, units, general supply, heat pump, charging points,
  PV) and creates the project: single-line diagram, main supply with the meters,
  circuit pages, the cabinets with their panels and devices, bill of materials. It works
  out the meter places, selective main circuit breakers, main switches, circuits and
  module spaces without a manufacturer, then takes the parts of the manufacturer chosen
  for each role (cabinet system, selective main circuit breakers, protective devices,
  surge arrester), generic ones where it has none. Grid operator profiles (national
  rules of Germany after VDE-AR-N 4100 and the TAB 2026 with the additions of seven grid
  operators, national entries for Austria, Switzerland, the Netherlands, France and
  Spain, the areas of 93 German, 14 Austrian and 17 Swiss grid operators by postcode,
  town or region) are
  JSON data with their documents and the day they were checked; a postcode or a town
  suggests the operator, else the one serving most of the postcode's region, and an
  operator missing from the list is entered by name (a profile of the project's own with
  the national rules). The wizard reminds that the user answers for the correctness of
  the rules and the part data. The new check *Grid operator rules* compares any project's
  meter cabinets with them. Meter cabinets, panels and device roles are read typed from
  the part data; generic meter cabinets after DIN VDE 0603-1 and the selective main
  circuit breakers of Hager, Siemens and ABB join the catalogs, as do Hager's univers Z meter
  cabinets with their meter, distribution, APZ and media panels. Meter panels carry a
  mounting rail in the connection room after the meter, where the main switches go. Commands:
  `grid_settings`, `grid_operators`, `grid_requirements`, `import_grid_profiles`,
  `export_grid_profiles`, `module_fill`, `parts_company_forms --library grid_operators`, `plan_meter_cabinet`,
  `generate_meter_cabinet`, `new_project --wizard`
  ([panel layout](docs/features/panel-layout.md#meter-cabinets-the-wizard-and-the-rules-of-the-grid-operators)).
- **AI assistant** (#337): *Plugins › AI assistant* (Ctrl+Alt+I) opens a chat beside
  the page with the AI service of your choice and your own key: Anthropic (Claude),
  OpenAI, Google Gemini, Mistral, OpenRouter, Ollama and LM Studio on this computer, or
  any service with the OpenAI interface. In *Ask* mode it reads the project and answers,
  in *Agent* mode it changes it with the commands of the plugins, the project check,
  reports and exports; every change waits for your approval (once, for the chat or
  always), every request is one undo step and *Restore* goes back to before it. The
  page shown, the selection and the messages of the check go along when you choose,
  `#` names a page or device, `/` starts a prompt, chats are kept per project, and a
  message of the check or the selection can be handed to it from their menus. Keys are
  kept in the credential store of Windows, elsewhere for the session only. Agents on
  this computer (Claude Code, VS Code, Cursor, Claude Desktop with
  `openecraft-cli mcp --attach`) can use the project open in the editor through its
  MCP endpoint. Plugins add prompts, tasks for AI assistants (`Registry::prompt`,
  `prompt` of the external protocol), offered as MCP prompts and by `list_prompts` /
  `get_prompt`; the built-in ones review the project, fix its errors, explain a page,
  draw a circuit and suggest parts
  ([user interface](docs/user-interface.md#ai-assistant),
  [command line](docs/command-line.md)).
- **The editor starts on File › Start** (#260): the start page became the first page of
  the File tab and the title screen of the editor. Every start shows it without opening
  the last project (unsaved work of the last session stays open behind it; *Settings ›
  On startup › Reopen last project* brings the old behaviour back), and so does *File ›
  Close project*. The projects opened last are listed beside the demo and the example
  projects. While no project is open, the tools that need none (parts management, data
  portal, project management, project server, Vault, plugins, help) open as windows over
  it, also when they are docked in the workspace; before, they did not show. What needs
  a project is greyed out until one is open: besides the ribbon also the commands of the
  plugins (Plugins tab, *Find a command*), the project pages of *Settings* and the
  project parts of *Parts management*.
- **Cross references name the page within its section:** *Cross references › Page of
  the target* can name a target page in the section of the page the reference is on by
  its number within the section (`/19.4` instead of `/1.4.19.4` on page `1.4.14`);
  targets in other sections keep the full name, as do
  short names that are also the full name of another page and lists of locations
  (reports, PLC overview, terminal strips, position properties). *Default for new
  projects* sets it for projects created with *New project* (user setting). Command:
  `set_cross_references --page local`
  ([schematic](docs/features/schematic.md#live-cross-references)).
- **Interruption points in a chain:** the new mode *Chain* of *Interruption points
  refer to* links a potential such as `+24V` from page to page: an outgoing point
  (arrow right or down) refers to the incoming points of the next page with the name,
  an incoming point to the outgoing points of the previous page, instead of every
  other page in a long list. Command: `set_cross_references --interruptions chain`.
- **Mounting planes in the cabinet** (#297): beside its mounting plate, its door and its
  walls a cabinet takes plates on stand-offs, partitions and swing frames
  (*Layout space › View › Mounting planes*, `add_mounting_plane`). Both sides of such a
  plane carry devices, mounting rails, cable ducts and cutouts in views of their own;
  the sheet is in the 3D view, the 3D exports, the drilling pattern and the NC data, the
  stand-offs in the bill of materials (M6 stand-offs of 10 to 200 mm are in the
  catalog). Wires and cables to a device on a plane are routed in 3D round its sheet or
  through a cutout in it and through the cable ducts of the plane, so their lengths are
  those of the real way; a wire from the door runs along the door and over its hinge,
  then through the space to the plane. Cable ducts on the walls of a cabinet are ways
  of the 3D routing too. A swing frame is checked for the room it needs to swing out,
  what leaves it is led past its hinge with a loop, and *Layout space › Show › Swing
  frames out* swings it out in the 3D view with what is mounted on it. The tools
  *Layout space › Draw › Plate on stand-offs*, *Partition* and *Swing frame* place a
  plane with a click on a face of the cabinet in the 3D view; the plane selected there
  is moved, set to its distance and resized by its grips. 19-inch parts
  are mounted from the rear of a rack on its rear rails (`mount_in_rack` with `side`
  `rear`, or *Insert › 19-inch part* with the rear wall shown). The new example
  *Cabinet with a plate on stand-offs* shows it. A project that uses mounting planes is
  written in the newest file format; older versions cannot open it, and from this
  version on a file of a newer format that cannot be read says so
  ([panel layout](docs/features/panel-layout.md#mounting-planes)).
- **Wiring follows the mounting plate where it is:** in an enclosure whose mounting
  plate is not at the usual place (a maker's enclosure with its own mounting origin, an
  open assembly), the wires along the plate, the ways of the door wires, routing paths
  and reservations drawn over the plate and the heights above the floor were measured
  from the usual place of a plate. They now take the plate where it is.
- **Letters in PDF bookmarks:** the bookmarks of a PDF export, its document title and
  the names of embedded files keep letters outside Western European scripts (`ł`, `ő`,
  `ч`, `Ω`, CJK) and dashes, which readers showed as `?` or other letters; the text
  on the pages was right already.
- **Document kind of a page (`&`, IEC 61355):** a page can carry a document kind as
  the fourth part of its designation (`=F1+MC&EFS/3`). Its codes are project data in
  the structure management, in the order of the pages: DCC of IEC 61355-1 (a template
  with examples), ICC of IEC/ISO 81355-1 or a customer list. It names the page in cross
  references, PDF bookmarks, page selections (`&EFS`), title blocks
  (`{page.document}`, `{page.document.description}`, `{page.designation}`) and the
  table of contents; devices do not inherit it. The new *Page tree* chooses the levels
  of the pages grouped by structure (e.g. `=` → `+` → `&`) in the navigator, on the web
  page of the project server, in the PDF bookmarks and the table of contents; page
  numbers can count per designation (`&EFS/1` and `&EMA/1`), and *Sort pages by
  designation* orders the pages. Projects without a document kind keep file format 2;
  older versions open the others and warn that saving loses it. Commands:
  `set_page --document`, `add_page --document`, `define_structure` with aspect
  `document`, `set_page_tree`, `sort_pages`
  ([schematic](docs/features/schematic.md#structure-identifiers-iec-81346)).
- **Letter codes of the device tags (IEC 81346-2):** *Structure management › Letter
  codes* chooses how the letters of the tags are written: IEC 81346-2:2009 with one
  letter (`-Q1` contactor) or two (`-QA1`), IEC 81346-2:2019 (`-SJ1` push button) or the
  older DIN 40719-2 (`-H1` signal lamp). New devices and cables get the code of their
  class, the check *Letter codes of the device tags* reports tags that do not fit, and
  *Rename devices* renames them with all their functions. A device has its class from
  its property *Letter-code class*, else from its symbol (user symbols get a class in
  the symbol editor), else from the product group of its part, so black boxes and
  devices of the panel layout are checked too. Plugins add schemes of their own, also
  with classes of their own (`Registry::letter_scheme`, `letter_schemes` of external
  plugins). Commands `letter_schemes`, `list_letter_classes`. The symbols give the letters of the edition of 2009 instead of the
  older ones (diode `-R`, solenoid `-M`, valve coil `-QM`, brake and thyristor `-Q`,
  inductor `-R`, optocoupler and transistor `-K`); the contactor of the pump station
  example is `-Q2`
  ([schematic](docs/features/schematic.md#structure-identifiers-iec-81346)).
- **More aspects, levels and types:** pages, structure boxes and tags carry a
  functional assignment (`==`) and another aspect (`#`) too. Identifiers with levels
  (`=A1.P2`) are a tree in the structure management and in the device navigator, and
  renaming a level renames the levels below. The device navigator groups the devices
  by their type (`%`, the type aspect of IEC 81346-1:2022; `list_type_designations`):
  the type set in the device's property *Type designation (%)*, else the type number
  of its part. A device can carry further reference designations, one in each other
  structure it belongs to (*Further reference designations*, `=B2-K5`): the device
  navigator shows it there too, and the device list shows them and the own types.
  Projects that use the new aspects or letter codes are written in file format 3. New
  structure templates for a manufacturing line, a power supply system and a building.
  The website explains reference designations and the letters of the edition of 2019.
- **Auto-connect wires every pole** (#338): placing or moving a multi-pole symbol
  such as a 3- or 4-pole main contact under another one drew a wire for the middle pole
  only, because the outer poles of the wide symbol were taken to face sideways. The
  connection points on the top and bottom edge of a symbol now face up and down
  however wide it is, so every pole is connected.
- **The editor keeps the values it shows** (#365): a number field with limits put a
  value outside them back into the limits as soon as it was shown. Selecting an element
  of a title block moved it into the 400 × 32 mm area, so a cover page built as a title
  block reaching above its area lost its pictures (an image got a height of 0); opening
  an imported plot frame with a wider margin or more columns than the fields offer
  changed the frame. Positions in forms are no longer limited to the area, and no field
  of the editor, the panel layout or the part editor changes a value until it is edited;
  the limits apply to what is typed or dragged.
- **Large pictures no longer end the program:** a logo, a page image or a part picture
  larger than the graphics card takes as a texture (8192 or even 4096 pixels on old
  drivers) ended the editor, also on every start while the last project was reopened.
  Such pictures are now shrunk for the screen; prints and exports keep the file.
- **A wire from a connection point is not joined to a wire running across it** (#317):
  where terminals are staggered by one grid step, the wire from the side of one terminal
  runs across a connection point of the next. A wire drawn from that point used to
  branch off the passing wire, so both potentials became one and a connection dot
  appeared. A wire ending on the connection point of a device now belongs to that point
  only; a wire that runs across it is connected there only by a connection symbol. A
  wire end on a wire elsewhere still makes a T-connection.
- **Every cable definition line gets its own cable** (#373): after a line was drawn,
  the cable definition tool kept its cable, so the next lines across other wires were
  tagged with the same `-W` number, found no free core and renaming one of them renamed
  them all. The next line now continues the cable only while it has free cores (a cable
  chosen with *Draw another line for this cable* that is not full yet); otherwise it
  makes a new cable with the next free tag.
- **A wire number for every wire:** for pre-cut wires the wire numbering can give
  every wire between two device connection points its own number instead of one
  number per connection (*One number per wire* in the wire numbering,
  `set_wire_numbering --per wire`): a connection looped from A over B to C gets two
  numbers. The schematic, the connection list, the wire list, the checks, connection
  definition points and the number in a wire's properties follow the setting
  ([connections](docs/features/connections.md#wire-numbers)).
- **Page names several pages share:** pages of different structures may have the same
  name (`=A1/1`, `=A2/1`). A command, an export (`--page`, `--pages`), a property object
  (`page:1`) or a subproject that is given such a name refuses it and lists the full
  names, instead of taking the first of the pages; a full name several pages have (merged
  projects) is refused too. The full name of a page names it as before, and commands such
  as `set_page` now take full names too. An import of change requests (CSV or JSON) that
  gives such a name in *Pages* is refused before it changes anything.
- **Title bar of the system:** *Settings › Appearance › Use the title bar of the system*
  gives the main window on Windows and Linux the title bar of the system back. Some
  graphics drivers draw a window without it shifted, with a black edge at the top and
  left and clicks that land below the mouse pointer
  ([#339](https://github.com/nilres/OpenECraft/issues/339)). Started with
  `--system-title-bar`, the editor opens with the title bar of the system and turns the
  setting on, for a window whose clicks miss. With an Intel graphics driver up to build
  20.19 (HD Graphics 4400, 4600 and the other chips of 2013 to 2015) the main window keeps
  the title bar of the system without asking, as these drivers are known to draw it
  shifted otherwise.
- **Updates when you want them:** *Settings › Updates* chooses between *Install updates
  automatically* (as before), *Tell me of new releases, install them when I say so* (the
  status bar offers *Install update*) and *Do not look for updates* (only *File › Help ›
  Check for updates* looks). *Skip this version* passes a release over until a newer one
  is out, *Not this time* keeps a downloaded Windows setup from running when the editor
  is closed ([docs](docs/installation.md#updates)).
- **Bug reports name the system and the graphics:** the technical details give the
  version of the operating system (the build of Windows), the graphics card with the
  version of its driver and OpenGL, and which title bar the main window has.
- **Open a server project from a link:** the web editor at `…/#server=<address>&open=<project>`
  opens that project on that project server as a shared project, also with `#wiring`
  for a tablet in the workshop (`#wiring&server=/projects&open=1E62`). The address is a
  path of the editor's own site, never another server. If the project does not open,
  the dialog offers to try again, and asks for a user name when the browser has none yet.
- **Copyright notice of the symbol drawings:** the picture data of the page of a
  symbol names the copyright of its drawing (`copyrightNotice`, the line of
  `LICENSE-MIT`) beside its license; Google Search Console reported the field as
  missing ([website](docs/website.md#search-engines-and-link-previews)).
- **Distribution board overview, terminal diagram with the wiring:** the report *Distribution
  board overview* (`board_overview`) lists board by board (the cabinet a device is
  placed in, else the location of its tag) every protective device of the mains, every
  residual current and surge protective device and the main switches and switches on
  the mains as a tree – every device below the one it is fed from, so that it shows what
  a residual current device cuts off – with kind (circuit breaker, fuse, RCBO, arc fault
  detection device by the tech data `Arc fault detection: yes` of its part, …),
  type (`B 16 A`, `40 A RCD 30 mA`), phases, the residual current device protecting it,
  function text, *Spare* or what it feeds, the rooms of its circuit, its outgoing
  cables and where it is drawn; what it lists the part decides (its tech data
  `Distribution board overview: Show | Hide`, else its functions), the new device
  property *Distribution board overview* (tab *Device*) overrides it. The terminal diagram also names the devices wired directly to each
  terminal with cable and core (by default only those; a page can name all devices of
  the potential), its conductor – the outer conductor of the circuit breaker's pole a
  terminal is wired from, every N of a residual current device by its own potential –
  and the kind of its jumper, the devices as links to their page in the blue of cross
  references; a page can hide the numbers of the jumpers (`set_report_page
  jumper_numbers`) and draw the conductors in the colours of IEC 60445
  (black as printed without, the conductor written at every terminal), the jumpers lie
  on the terminals, every kind by its shape, with a legend. The new jumper kind *Busbar
  bridge* (`busbar`) is the N or PE busbar terminals sit on (PE terminals allowed, no
  jumper part); an interrupted N busbar is one busbar per section, a busbar passing a
  terminal not on it is reported, and the bill of materials counts busbars by their
  length (tech data `Busbar` of the terminal part, new part `GEN.TB-BUSBAR-10X3`).
  *Renumber jumpers 1 … n* (`renumber_jumpers`) numbers the jumpers of a strip in its order. The strip option *PE over the mounting rail* (`set_strip pe_rail`)
  connects the PE terminals of such strips of a board (the cabinet they are placed in, else
  their tags without the last product aspect); the check *Wires at terminal
  clamps* gives a hint where more wires end at one clamp of a terminal than it takes;
  the new symbol *Terminal with four connection points* (`term_4`) takes two wires a side.
  The import of Elektroplanung makes its fuse overview sheets pages of the distribution
  board overview, which replaces the report *Fuse overview* of the import (pages of it
  in saved projects open as the overview) ([#277](https://github.com/nilres/OpenECraft/issues/277)).
- **Translations of terminal texts:** "Strip" is the terminal strip, not the stripping of
  a wire, "Level" of a terminal no fill level (the measured variable of process
  engineering has a text of its own) and the saddle jumper no plug-in jumper in German,
  French, Spanish and further languages.
- **Report pages show what is wanted:** the page properties of a report page choose the
  groups shown (boards, strips … ticked one by one or as a pattern), the columns (a
  tick each; with the graphical form, chosen first, those the graphic can leave out), the
  aspects of the device tags, the tree of a report that has one and the graphical form
  or the table (`set_report_page`), each page its own; a tree is drawn with lines from
  branch to branch, texts too long for their column are wrapped (long words between
  their syllables with a hyphen, by the rules of the language). The rows of the
  distribution board overview link to their device by its cell only, in the blue of
  cross references. The page properties open as a tab beside the properties at the
  right and show the page chosen.
  *Continue on following pages* (`continue_report_page`) adds pages for the rows that do
  not fit and removes them when the rows shrink, optionally every group on pages of its
  own; a page after the first is named after it (`S3`, `S3.1`, `S3.2` …). Report blocks can follow the project the same way (*Follows the project*): they
  are generated again after every change that changes their pages, in the undo step of
  that change, and their pages stay where the user moved them.
- **The start page after discarded changes:** with *Settings › On startup › Show the start
  page* the editor no longer opens the project of the last session behind File › Start
  when its changes were discarded on closing. Unsaved work the editor kept (the window
  was not closed through the dialog) still stays behind it.

## [0.1.4] - 2026-11-29

- **Lower title blocks:** a plot frame sets the height it keeps for its title block
  (*Title block height* in the frame dialog, `set_frame --title_height`; 0 keeps the
  standard 32 mm). A one-row title block of 16 mm sits on the bottom border and the
  drawing area reaches down to it, instead of floating 16 mm higher. The check *Title
  blocks and plot frames* warns when a title block is taller than its frame keeps, and
  `list_title_blocks` gives the height of every title block and the height every frame
  keeps.
- **Installation plan pages of existing buildings from the page view:** *Start › New
  page › New installation plan page* lists the levels of the buildings that have rooms
  and adds the page of one of them, or with *All levels of …* a page for every level
  that has none yet (command `add_installation_plan_pages`)
  ([panel layout](docs/features/panel-layout.md#installation-outlets-switches-lights-and-their-circuits)).
- **Installation plan pages are edited by dragging:** with the select tool a device is
  dragged along the walls of its room or across its ceiling, a door or window along its
  wall and a wall of a room across itself, on the page itself. A door is grabbed at its
  gap, leaf or swing, and the walls of rooms that share a wall move together. What lies
  under the pointer and what was clicked is marked. The change is made in the layout, so
  the floor plan and the 3D view follow
  ([panel layout](docs/features/panel-layout.md#installation-outlets-switches-lights-and-their-circuits)).
- **Projects of Elektroplanung:** projects of the freeware program *Elektroplanung*
  (`.epr`) are opened as a project (*File › Import › Import project of another
  program…*, *File › Open*, `import_project`): the plants as functions, the sheets as
  pages, the symbols of the file as project symbols with their drawing and connection
  points, wires, busbars, terminals with their levels, references, drawings, texts and
  pictures. The title block of the file is the title block of the pages; the cross
  references and the fuse overview are report pages (device list and the new report
  *Fuse overview*). Contacts with the tag of a coil become its auxiliary functions,
  wires are joined exactly where the file names a connection, and a wire that ends on a
  reference goes on at the reference of the other sheet that points back. Sheets larger
  than their page are scaled down on request (`fit=true`): the dialog of the import says
  how many sheets do not fit and by how many percent each reaches over its drawing area
  (`import_project --inspect` on the command line). On request (`rooms=true`) the
  floor plans among the sheets become a building of the layout: a level with the
  rooms, doors and devices of each sheet, whose page is then the installation plan of
  that level and follows what is moved in the layout; the import window says how many
  rooms, doors and devices each floor plan holds. A message lists what the file
  holds and the project does not. Plugins can add importers of further project files
  (`Registry::importer`, with parameters `Registry::importer_with`, with what to know
  about a file before the import `Registry::notes`; requests `import` and `import_notes`
  of external plugins)
  ([#277](https://github.com/nilres/OpenECraft/issues/277),
  [data exchange](docs/features/data-exchange.md#projects-of-elektroplanung),
  [file format](docs/epr-format.md), [plugins](docs/plugins.md)).
- **Grips in the symbol editor:** a selected element of a symbol shows grips like the
  shapes of a page: rectangles are resized at their corners and edge middles, images at
  their corners (keeping their aspect ratio), lines and polylines move their points,
  circles change their radius. A round handle turns the element in steps of 15° (1°
  with Alt held), and the properties take the width and height of rectangles and
  images and the length of lines
  ([#329](https://github.com/nilres/OpenECraft/issues/329)).
- **Grips in the other drawing views:** the title block editor and drawn report forms
  resize rectangles, images and QR codes at their grips, lines at their ends, and turn
  lines and texts with a round handle; their properties take width, height and length.
  An outline of the field wiring is selected at its edge, moved, reshaped at its corners
  and turned. In the panel layout a selected cutout or opening, and a routing path or
  reservation selected in its list, is changed at its grips; in a room's floor plan the
  corners of the room are dragged (both walls follow) and the selected inner wall at its
  ends.
- **A dialog after every import of parts:** importing a parts file (CSV, JSON, BMEcat,
  EPLAN XML, EDZ, the ZIP package of an enclosure configurator) ends in a dialog
  instead of a box that disappears. It lists the parts and, for each of them, what it
  got: function templates, connection points, drilling pattern, picture, 2D front
  view, 3D model and the representations of its EPLAN macro, and what could not be
  read (a 3D macro without a mesh, connections missing in the symbols of a macro, a
  macro the file lacks). *Show in parts management* opens the part there. A failed
  import says why, and *Report a bug…* opens the bug report filled in with what the
  import knows about the file: its kind, the files of an archive, the versions of
  its macros and the parts with their problems; the file itself is not sent
  ([#280](https://github.com/nilres/OpenECraft/issues/280)).
- **Part models from EDZ, STEP and SVG files:** an EDZ file whose 3D macro was written
  by EPLAN 2.7 or 2.8 gave its part no 3D model; its mesh is read now. Where a part has
  no 2D front view of its own, the *Graphics* tab, the connection points and the data
  portal show the one of its EPLAN macro, as the panel layout draws it. STEP assemblies
  written by SolidWorks place their parts where they belong (they were placed the
  other way round and came out scattered). An SVG file imported as 2D front view is
  read with the transforms of its elements and groups and with its Bézier curves, and
  the view is the drawing instead of the page it lies on, so that a view exported from
  FreeCAD's TechDraw fits the part
  ([#280](https://github.com/nilres/OpenECraft/issues/280)).
- **Share links:** *File › Copy share link* copies an address of the web editor that
  holds the whole project (`…#project=…`, compressed): whoever opens it sees the
  project in the browser, with nothing uploaded, as the part of an address after `#`
  stays in the browser. The desktop editor opens such a link given as its argument;
  the command `share_link` writes one on the command line and for MCP clients
  ([user interface](docs/user-interface.md)).
- **More on the website:** common control circuits explained with the sheets of the
  example projects (self-holding circuit, direct on line and star-delta starters,
  frequency converter, electro-pneumatic control), each opening in the live demo;
  reference tables of the trip curves of circuit breakers, the utilisation categories
  of IEC 60947, cable designations after HD 361, ferrule colours after DIN 46228-4 and
  AWG to mm²; comparisons with KiCad, SOLIDWORKS Electrical and ProfiCAD; exercises for
  schools with questions, answers and solutions. Every symbol of the library can be
  downloaded for KiCad, the whole library as one KiCad symbol library, and releases
  pack it for KiCad's Plugin and Content Manager ([releasing](docs/releasing.md#kicad-packages)).
- **Parts without function templates protect:** a part from the EPLAN Data Portal
  comes without function templates, so a circuit breaker or motor protection switch with
  such a part had no rated current for the sizing of its wires, the protection and the
  check. When no part of a device has a protective template, its main part (the first
  that is no accessory) now takes the protective function of the symbol the device is
  drawn with, if it has no function templates at all; accessories and a part whose
  templates name other functions do not protect, and a fuse base without templates is
  left to its links.
- **Rated voltage and current in the parts table:** the parts table of a project has
  the columns *Voltage* and *Current*, editable there, with `table_import` and as the
  properties *Voltage* and *Current* of the part. A part from a portal without technical
  data, such as the EPLAN Data Portal, gets the rating the sizing of wires and the
  protection read from it (`16 A`, `400 V AC`); a value they cannot read (`16`) is
  refused (`400/690 V` is read), and applying a portal update keeps a rating the new
  revision does not carry.
- **PLC overview:** every input and output has a row of its own again (the rows of
  several points ended up side by side in one row), an address used more than once is
  shown in red with the cause, and a new start byte or slot of a card readdresses it at
  once. Analog inputs and outputs get word addresses (`IW0`, `IW2`, …) instead of bit
  addresses, continue the prefix and size of the card's own (`AIW0` → `AIW2`, `AID0` →
  `AID4`), are typed *Int* / *DInt*, readdressed on cards without digital points of the
  same direction, converted with the address scheme of the station and exported with
  their direct addresses (`%IW64`). A new card starts after the bytes the other cards
  use instead of at `I0.0` / `Q0.0`, and an address used twice on one card is reported
  by the check ([#311](https://github.com/nilres/OpenECraft/issues/311)).
- **Upright texts at interruption points:** the name and the cross reference of an
  interruption point can be turned, so that those at the ends of vertical conductors
  read from bottom to top along the conductor. *Turn along a vertical conductor* does it
  in the automatic placement, `place_interruption_texts` takes `along`, `label_angle`
  and `xref_angle` for a text of its own angle. The PDF, SVG and DXF exports and the
  editor draw them turned, the cross reference stays a link to its page, and projects
  without angles load as before
  ([#315](https://github.com/nilres/OpenECraft/issues/315)).
- **Terminals with one designation on several levels:** the level of a multi-level
  terminal can be set on the terminal symbol (`set_terminal` with `id` and `level`, a
  terminal number typed as `3@2`, the new field *Terminal level* of the properties,
  `level` in the project file), so that terminals with the same designation on several
  levels of a block stay separate: each is a terminal of its own in the netlist under
  its key `3@2`, the strip lists it on the block of its designation, and the references,
  the terminal connection diagram, the KiCad netlist, the search and the terminals table
  call it `-X1:3@2`. Jumpers belong to the key of a terminal, where the last symbol with
  the designation used to win, and follow it to another level. A designation takes its
  levels from the strip or from its symbols, not both; the check reports mixed levels, a
  block with two terminals on one level and levels in the file that are not 1 to 9 (they
  count as no level, as 0 does; one that is no whole number up to 255 is left out when the project
  is saved). The terminals table, `set_properties` and the properties show the key of a
  terminal and take what is written there as its key, so a bare number takes a level of
  its own back to 1; the designation of a terminal keeps a level of its own. A
  placed terminal strip takes the length of its blocks after a change of level (also
  from the terminals table), after
  `set_strip` with `order` or `spares` and `renumber_strip`, and after a new designation, a
  number of spare terminals, moving, sorting and
  renumbering in the terminal strip window, instead of spreading them over the old
  length; accessories leave it as it is, and `set_strip` with an
  order it refuses changes nothing. `symbol_json` (the answers
  of `place_symbol`, `update_symbol` and the like) always has `level`.
  For projects without levels on their symbols, reading and renaming stay as they were;
  what changes: typed input such as a terminal number ending in `@1` to `@9` right after
  a designation is a number with a level (`@1` takes a level of its own back to 1), and
  in the terminal strip window and the properties it is taken with Enter or when the
  field is left; the level field of the terminal strip window offers levels up to 9 (it stopped at 4) and
  hands its level over when dragging stops or the field is left; and the check warns
  about a block with two terminals on one level, also when the levels come from the
  strip.
- **Cross-select between the schematic and the panel layout:** *View › Cross-select
  mode* (`Ctrl+Shift+X`) keeps the selections of the page, the panel layout and its 3D
  view in step, both ways and across the windows of panes, for devices, terminals,
  wires and cables. *Show in schematic* (`Ctrl+Shift+E`, in *Layout space › View* and
  the right-click menu of the layout) goes from the layout or the 3D view to the main
  function of a device, the wires of a connection or the cores of a cable; *Show in 3D
  view* (`Ctrl+Shift+D`) and *Show in panel layout* take cables and wires too. Ctrl +
  click on a cross reference of a coil or a contact selects the contact or the coil it
  names, and a double-click on a cross reference follows it. *Settings › Keys and
  gestures › Mouse* chooses what a double-click on a device does: open its properties
  or show it in the other view. What one view deletes is no longer selected in the
  others; *Delete completely* (`Ctrl+Delete`, also in the right-click menus of the
  layout and the 3D view) deletes a device from the whole project: its functions on
  all pages, its places in the layout and its device data (command `delete_device`)
  ([#266](https://github.com/nilres/OpenECraft/issues/266),
  [user interface](docs/user-interface.md)).
- **Exchange with KiCad and FreeCAD:** a board designed in KiCad becomes a device of
  the project from its netlist (*File › Import › Import KiCad board as device…*,
  `import_kicad`): a device box with a connection point for every pin of its
  connectors, the nets of the board written at the pins, and a part with the size of
  the board. The devices and potentials of a project are written as a KiCad netlist
  for the PCB editor, the symbols as a KiCad symbol library, and KiCad symbol
  libraries (`.kicad_sym`) are read as user symbols. The panel layout is written as a
  FreeCAD macro that builds it with a named solid per device; devices moved in FreeCAD
  come back from the saved document (`.FCStd`). Both tools have a connector in the
  enterprise integration, with the review of changes and the conflict detection of
  the others ([#264](https://github.com/nilres/OpenECraft/issues/264)).
- **Several monitors:** pane menu › *Open in new window* shows a pane in a window of
  its own that moves to another monitor, maximizes and goes full screen (`F11`,
  *View › Full screen*); a window holds several panes as tabs or side by side, *Move to
  window* and *Back to main window* move them on, closing a window puts its panes back.
  *View › 3D view in new window* does it for the 3D view, *Page beside the 3D view*
  shows the page and the 3D view side by side on one monitor, *Split right* /
  *Split down* in the pane menu put any tab beside its tabs. The windows belong to their
  workspace and open where they were, also in saved workspaces and when the app starts
  again: on the same monitor with their size, maximized or full screen as they were,
  also on monitors of another scale (an upright monitor at 100 % beside a 4K monitor at
  150 %); the main window no longer opens off screen or tiny after the app was closed
  while minimized. *View › Gather windows* brings them back after a monitor was
  disconnected. The keys of the commands work in every window, *Show in 3D view* goes
  to the 3D view where it is
  ([#268](https://github.com/nilres/OpenECraft/issues/268), [user interface](docs/user-interface.md)).
- **One title bar:** on Windows and Linux the main window no longer has the title bar
  of the system above the quick access row: the row is its title bar. Dragging it moves
  the window, a double click maximizes it, *Minimize*, *Maximize* and *Close* are at its
  right end and the edges of the window resize it. The windows of panes keep the title
  bar of the system ([user interface](docs/user-interface.md)).
- **More room for the 3D view:** the door is opened with *Door open* in the row of
  buttons of the 3D view (and *Layout space › Show*), its angle is in the menu of a
  right click; the title of the panel layout's 3D view (`+CAB1 · 3D`) is drawn over the
  view and explains itself in a tooltip; the details of the current wire or item in
  the wiring and mounting assistants can be hidden
  ([#268](https://github.com/nilres/OpenECraft/issues/268)).
- **The website is easier to find:** its pages tell search engines the way to them
  (main page, section, page), the page of a symbol names its drawing as a picture that
  is free to use, and the main page names the site, the project and its screenshots,
  in the language of the page. A link to the page of a symbol, a symbol category or
  an example project shows a picture of its own in chats and social media: the
  symbol, or the first schematic page. The sitemap names the day a page last changed,
  and with a key (`OPENECRAFT_INDEXNOW_KEY`) the Docker image tells Bing, Yandex and
  other search engines of changed pages at once (IndexNow). `llms.txt` lists the pages for
  language models, an address without a page gets one that leads on, in the language
  of the browser, and the site and the web editor have a `favicon.ico`. The web editor
  has a title and a preview of its own for search results and links, a `robots.txt`
  and, with `OPENECRAFT_SITE_URL` of its Docker image, its canonical address
  ([website](docs/website.md#search-engines-and-link-previews)).
- **Cross references are followed in the editor:** Ctrl + click on a cross reference
  (the key that opens links) opens the page it names; the reference of an interruption
  point selects and centres its counterpart. While the key is held, the pointer is a
  hand over a cross reference. Until now only the PDF export linked them.
- **Ferrules for AWG wires and more colour codes:** a wire end gets the smallest
  ferrule that takes its cross-section instead of none where the size is not one of
  the catalog: 14 AWG or 2.08 mm² the ferrule of 2.5 mm², 18 AWG the one of 0.75 mm².
  Cross-sections are read in AWG (`14 AWG`, `AWG 2/0`) and kcmil too; before, `14 AWG`
  was read as 14 mm². The ferrules go from 0.14 to 50 mm² and come in the colour codes
  DIN 46228-4 (the colours of UL 486F), NF C 63-023 (French) and the special colour
  series (*Ferrule colour code* in the panel layout settings,
  `set_ferrules --color_code`). The new check *Ferrule sizes* names the wire ends no
  ferrule fits, which were left out of the bill of materials without a word; an end
  chosen *Bare conductor* is not reported. The examples keep their conductors above
  16 mm² bare, as they were
  ([#288](https://github.com/nilres/OpenECraft/issues/288)).
- **Undo no longer crashes the Buildings pane:** undoing or redoing the placing of an
  installation device while the tab *Electrical installation* was open crashed the
  editor, because the pane read the circuits of the netlist of the state before. The
  project is now analysed again right after *Undo* and *Redo*.
- **Discord server:** the community of OpenECraft meets on its Discord server
  ([discord.gg/hC4FRJt2fk](https://discord.gg/hC4FRJt2fk)) to ask questions, show projects and talk with
  the developers. The README, the issue chooser of GitHub and the website link it:
  a card on the main page and *Chat on Discord* in every footer, set by `community`
  of `config.js` (`OPENECRAFT_COMMUNITY_URL` of the Docker image; empty hides the
  links) ([website](docs/website.md)). New releases and videos are announced in its
  `#announcements` channel ([releasing](docs/releasing.md)). The editor has a
  Discord button beside *Report a bug*; its cross hides it, *Show the button of the
  Discord server* in the settings shows it again.
- **Own end brackets on terminal strips:** an end bracket part in the parts list of a
  terminal strip (product group `End bracket`) is the one the strip's automatic end
  brackets use, with its width and 3D model, in the panel layout, the glTF export and
  the bill of materials. Fixed: they always took `GEN.EB-35` from the tech data of the
  terminal parts ([#291](https://github.com/nilres/OpenECraft/issues/291)).
- **Bill of materials sums each currency:** when the parts of a project are priced in
  several currencies, the bill of materials ends with one sum per currency, each
  naming its currency (`8.86 EUR`, `10.00 USD`), in every format of the report. Fixed:
  all totals were added up into one sum without a currency
  ([#287](https://github.com/nilres/OpenECraft/issues/287)).
- **DXF downloads out of the search index:** the Docker image of the website sends
  the DXF drawings of the symbols with `X-Robots-Tag: noindex`; a search engine
  fetched each one and listed it as a page it does not index
  ([website](docs/website.md#docker-image)).
- **Insert center finds abbreviations:** the search also finds symbols, macros, devices
  and unplaced functions by common abbreviations and synonyms of their names, such as
  `RCD`, `RCCB` or `FI` for the residual current device, `MCB` or `LS` for the circuit
  breaker, `SPD`, `PSU`, `PLC` or `VFD`, also in translated names and part descriptions
  (*Fehlerstromschutzschalter*); the tooltip of an entry lists its keywords
  ([#273](https://github.com/nilres/OpenECraft/issues/273)).
- **Devices on the door shown in 3D:** *Show in 3D view* centres the view on a device
  on the door where the opened door holds it, also in the mounting assistant. Fixed:
  the door opened, but the view was centred on where the device is with the door closed.
- **Colours of part models in the glTF export:** a part's 3D model painted in several
  colours keeps them in the glTF file, a primitive with its material per colour,
  instead of one colour for the whole device; the drives of machines keep theirs too
  ([#290](https://github.com/nilres/OpenECraft/issues/290)).
- **Thermal simulation of an open mounting assembly:** an assembly without enclosure
  walls is no longer calculated as a closed box. Its plate stands in the room air: the
  heat map has only the plumes rising above the devices, no warmer inside air and no
  stratification, the climate calculation asks for neither cooling nor heating, and
  the hot spot of the checks is told against the room air. `panel_thermal` gives the
  model it used (`enclosure` or `open_assembly`), `climate` gives `open_assembly`
  ([#289](https://github.com/nilres/OpenECraft/issues/289)).
- **Close project:** *File › Close project* (Ctrl+Shift+F4) closes the open project,
  asks to save unsaved changes first, releases the pages of a project of the project
  server and closes its schematic pages, panel layouts and tool windows: the start page
  is left alone, and the commands that need a project wait until one is opened or
  started ([tutorial](docs/tutorial.md#1-a-new-project)).
- **Door opening angle and orbit direction of the 3D view:** the door of an enclosure
  opens as far as chosen, from 90° to 180°, beside *Open door* / *Close door* and in
  *File › Settings › Appearance*, so that it no longer blocks the view onto the
  mounting plate. The settings also invert the direction a drag orbits the 3D view,
  to the side and up or down. Both are kept like the other user settings
  ([user interface](docs/user-interface.md)).
- **Buttons for the view settings in the 3D view:** a row of buttons at the top of the
  3D view switches the settings of *Layout space › Show* at a click: wires, duct fill,
  heat map, open cable ducts, walls in front, line-up and all enclosures, for a room
  also the ceiling, open walls, installation zones, PV modules and the whole building.
  *File › Settings › Appearance › View buttons* hides the row. The *Show* group folded
  in a narrow ribbon has an eye as its icon instead of the wire symbol of *Wires*.
- **Typing the length of a rail or duct:** the length of a mounting rail or cable duct
  and of a wall in the panel layout is applied when the field is left or Enter is
  pressed, no longer at every key, and a length below the cross-section no longer turns
  the rail or duct round (typing `100` gave 10 mm, [#259](https://github.com/nilres/OpenECraft/issues/259)).
- **Semiconductor components:** diodes, LEDs, transistors, thyristors, triacs, optocouplers
  and the bridge rectifier have a category of their own in the Insert center and the
  function definitions instead of being listed under *Passive components*; the diode of
  the shipped catalog is in the product group *Semiconductors*.
- **Wires and cables without cable ducts are tied into bundles:** in a cabinet without
  cable ducts on its mounting plate, and in a room without cable trays, the 3D routing
  lays thin wires and cables that go the same way together, as a bundle held by cable
  ties, instead of each on a way of its own a cell beside the next, and keeps them to
  the mounting plate (the back) and the side walls of the cabinet where it can.
  Clearances and bend radii are kept as before; conductors thicker than a quarter of a
  cell of the routing grid keep a way of their own. The 3D view draws the bundles with
  their cable ties, the bundle list and `list_routing` count them. Cabinets and rooms
  with cable ducts are routed as before
  ([panel layout](docs/features/panel-layout.md#3d-routing)).
- **Drag and drop from the Insert center:** a symbol, device or unplaced function
  dragged from the Insert center or the navigator onto a schematic page is placed there
  once, and the tool in use stays (a click still starts a place tool). Symbols can also
  be dragged from the tile view. Fixed: dropping a symbol placed nothing.
- **Installation plan pages:** a new page type prints the installation of one level of
  a building, or of some of its rooms, with the column and row strips of the frame: the
  walls of its rooms with doors and windows, the room names, the cabinets
  and distribution boards standing in the rooms (distribution board symbol with their
  name), the devices
  with their installation symbols (turned towards their wall) and tags, the connections
  of the circuits and a legend of the circuits in their colours, at the scale of the page
  (cut off at the edge of the drawing area) or fitted onto it; in the PDF a symbol links
  to the installation page of its circuit.
  *New installation plan page* in the tab *Electrical installation* of the *Buildings*
  pane, the page type in the *Page properties*, `add_page kind=installation_plan` and the
  options `tags`, `circuit_colors`, `connections`, `room_names`, `rooms` and `tag_parts`
  (the aspects of the device tags shown, e.g. only `-X1.6` of `=SD1+F1-X1.6`), `legend`,
  `legend_at`, `room_descriptions`, `tag_size`, `room_size`, `legend_size` (font sizes in pt),
  `symbol_scale` and `cabinet_scale` (symbol sizes in %) of `set_page` (only on
  installation plan pages, rooms only of the page's level, all options checked before
  any is set);
  rooms show the description of their location identifier (*Description* in the room's
  properties); long legend texts are wrapped inside their column (a word too wide by
  characters) so that they stay inside the frame, a legend above or below the plan takes
  at most half of the page and notes the circuits that do not fit; devices of circuits
  the legend does not list stay black; the caption writes the scale as the page
  properties do (`1 : 50`)
  ([panel layout](docs/features/panel-layout.md)).
- **Plan symbols from the symbol library:** installation plan pages and the site plan draw
  every device with a symbol of the library (IEC 60617-11), turned towards its wall: the
  plan symbol of its part (*Plan symbol* in the part's mounting data, `set_plan_symbol`,
  `plan_symbols`) or the one of its kind and subgroup, chosen by whole words of its
  subgroup, number and description (two-way, intermediate and blind
  switches, dimmers, double socket outlets, wall and recessed lights …). 23 new
  installation symbols: single, triple, switched, splash-proof and CEE socket outlets,
  intermediate, series and blind switches, wall, recessed, spot and emergency lights,
  device connection, data and antenna outlets, heating element, room thermostat, motor,
  fan, door intercom, bell, smoke alarm and window contact
  ([symbols](docs/features/symbols.md)).
- **What's new and version history:** at the first start after an update the editor
  shows the new features of the versions since the one used last in the window *What's
  new in OpenECraft*. *File › Help › Version history* (also on the Help tab) shows the
  changes of every version again in the Help pane: one page per version, grouped by
  series, with an overview of all of them ([user interface](docs/user-interface.md)).
- **MCP tools say what they do:** every tool of the MCP server has a title and the
  annotations `readOnlyHint`, `destructiveHint` and `openWorldHint`, so that a client
  knows which tools only read (`list_…`, `get_…`, `check`, `parts_search` and others),
  which may change or remove what is there and which reach the parts server, Autodesk
  Vault or an external plugin, and asks its user accordingly. An external plugin says it of a
  command with `effect` (`read`, `add` or `change`) in its answer to `describe`
  ([plugins](docs/plugins.md)).
- **Searching enclosures:** the *New enclosure* dialog searches the enclosures of the
  parts database, the project and the shipped catalogs by text, enclosure system,
  manufacturer, wall or floor mounting, width, height and depth, and the field widths
  and rows of meter and distribution cabinets, sorted by part number or size; a double
  click creates the enclosure. The navigator *Enclosures and rooms* opens it from its
  context menu, on a room for an enclosure standing in it.
- **Enclosures dragged into the navigator:** an enclosure dragged from the parts
  management or the data portal into *Enclosures and rooms* is created at once, in the
  room it is dropped onto; one only on the parts server is imported first.
- **Accessories dragged into an enclosure:** an accessory dragged from the parts
  management over the 2D or 3D view of an enclosure highlights where it fits: the free
  fields of a meter cabinet for its distribution panels (such as the Striebel & John
  FV17), the faces for other accessories of the enclosure, the placed devices for an
  accessory of their part. Dropped there it is placed, or added to the device. New
  command `fitting_places`. A distribution panel comes with a mounting rail for each of
  its rows, so devices can be placed in it.
- **Imports merge into known parts:** an EDZ file of the EPLAN Data Portal (or an EPLAN
  parts XML, an enclosure package) whose part is already in the database, on the parts
  server or in a shipped catalog is merged into it instead of replacing it, found by
  its number or its order number: the import's values win, the catalog's part data
  such as fields and rows stay.
- **ABB's EDZ files:** EDZ files packed as ZIP archives (as ABB publishes its EPLAN
  data, such as the Striebel & John ComfortLine cabinets and panels) are read; large
  imports go to the parts server in several requests, files larger than it takes are
  left out and named. The distribution panels of the Striebel & John catalog have
  their number of device rows and the row spacing of ABB's data sheets.
- **Enclosures of any maker:** parts of EPLAN's product group *Enclosure* are
  enclosures of the panel layout, such as ABB's cabinets missing from the catalog;
  enclosures of the EPLAN Data Portal get their size, enclosure system and a missing
  mounting plate from their description (tested with Rittal VX25, TS 8, AX and KX).
- **STEP models of CADENAS:** STEP files that give a part its solids through a further
  representation, such as the CAD models of Rittal's enclosures, are assembled as
  they are meant to be instead of each solid at its own origin.
- **Accessories of the EPLAN Data Portal:** a part of the portal lists its accessories,
  and its details show them with their description, maker and product group.
- **Double doors:** an enclosure's door can have two leaves, each hinged at its outer
  edge; the devices on the door open with their leaf in the 3D view and their wires run
  over its hinge, a rail or duct over the joint (and a maker's door in one piece) cut
  there. Each leaf is drilled as a sheet of its own: the drilling pattern, the
  NC data and the CNC programs take it from its own corner, a straight cutout over the
  joint is cut on both leaves, and the configuration for the enclosure maker lists the
  leaves and the leaf of everything on the door. The ComfortLine A cabinets of
  Striebel & John with three to five field widths and the univers cabinet FR25S2 of
  Hager have theirs.
- **Order of the navigator:** the rooms, enclosures and buildings of the navigator are
  dragged to change their order; a bayed enclosure moves within its line-up (bayed
  again) or with it, a room onto the level of the room it is dropped next to.
- **Panels of meter cabinets as they are built:** a distribution panel such as the FV17
  is a frame on brackets with its rails behind a plastic cover with a slot for each row,
  the other panels of the field grid too; the cover can be taken off, also of all panels
  of an enclosure or of the project at once (*Layout space › Show › Plastic covers off*).
- **Joining frames in their openings:** the insulating frame CZ3 that joins two
  Striebel & John cabinets goes only into the openings of their side walls made for it;
  it is drawn with its flange and collar (a busbar connector with its busbars), and an
  enclosure is attached at it from its context menu.
- **Mounting plate from its model:** the part editor reads the separate model of an
  enclosure's mounting plate (such as Rittal's `CAD_MPL` files) and gives the enclosure
  a plate of its size, centred.
- **Project templates with parameters:** *New project from template* lists the bundled
  templates beside those of the user, which *Save as project template…* now keeps in a
  templates folder shared with the command line (in the browser in the editor's
  storage); a template of the user with the name of a bundled one takes its place, and
  *Edit template* opens one to change it. A template can ask for parameters and work
  out further values with formulas, which fill `{NAME}` placeholders in the project,
  and leave out pages by a condition (pane *Master data › Template parameters*). New
  bundled templates: *Motor starter direct on line*, *star-delta* and *reversing*,
  sized from the motor power (7.5 kW: 14.6 A, motor protection switch 10 - 16 A,
  contactor, cross-section, catalog parts) with optional report pages. Command line and
  MCP: `list_project_templates`, `template_values`, `new_project --values`,
  `save_project_template`, `delete_project_template`, `--templates`
  ([project templates](docs/features/schematic.md#project-templates)).
- **Plugins build report pages and reuse the start page:** the plugin documentation shows
  how a page kind is written in a project (`{"Report": "terminal_diagram"}` for a report
  page), and a project a plugin or a file gets wrong is refused with the place of the
  mistake (`pages[2].kind.Report: …`). A command that builds a set of pages fills the
  empty start page of a new project instead of adding a second page `1`
  ([plugins](docs/plugins.md)).
- **Wires to the door stay while it turns:** opening or closing the enclosure door in the
  3D view keeps the wires laid out side by side; the part on the door turns with it,
  the part inside the enclosure stays and the short piece over the hinge bends between
  them. Before, the wires in the ducts fell onto one line during the turn, so that some
  of them seemed to disappear (#270).
- **Wires stay on mirrored and turned devices:** mirroring a symbol in the schematic
  (key M, *Mirror*) takes the wires at its connection points along and keeps them
  square, as rotating did; where the mirrored symbol still has a connection point, the
  wire stays. *Rotate left*, *Rotate right* and *Mirror* in the properties of a symbol
  and `update_symbol rotation=… mirror=…` move the wires too, instead of leaving them
  where the connection points were.
- **A straightened wire is one wire:** when moving wires, symbols or a wire end makes
  a step of a wire disappear, the pieces in a line are joined where nothing else
  connects and pieces of no length are removed, so the wire has one segment and moves
  as one again (editor, arrow keys, *Move by*, `move_items`, `move_wire_end`). A wire
  drawn in line with another, continuing it, joins it the same way (wire tool,
  `add_wire`, `connect`, `route`). Pieces in a line the edit did not change stay
  apart; *Join collinear wires* joins those.
- **Checksums as `SHA256SUMS.txt`:** a release carries the checksums of its files as
  `SHA256SUMS.txt` too, the name launchers of other projects ask for; `SHA256SUMS`
  stays ([releasing](docs/releasing.md)).
- **Command parameters named like an option:** on the command line, a parameter of the
  command after its name is no longer taken as the option of the same name:
  `parts_connect --kind Eplan --token <token>` connects with that token instead of
  answering "access denied", and `vault_download --version <id>` passes the version
  instead of showing the program's version. Before the command, `--token` and
  `--version` stay the options they were.
- **Contact images of 3-pole main contacts:** below a coil, the contact image moves
  right far enough for its widest designations, so that `1 3 5` of a main contact no
  longer runs over the wire leaving the coil.

## [0.1.3] - 2026-11-23

- **Mounting rails in 3D:** a rail of the panel layout shows its real profile instead of
  a flat box: a top-hat rail its flanges, walls and web, perforated with a slot every
  25 mm along its whole length; a G rail its high and low side. 3D exports carry the
  profile too.
- **Rails screwed or riveted:** a mounting rail is always fixed to its face, chosen in
  its properties (*Fastening*: tapped hole, through hole with nut, rivet nut, the new
  *Blind rivet* or weld stud; `set_panel_item fastening=rivet`), never clipped or glued.
  Its fixing points lie in the slots of a perforated rail, the 3D view shows the screw
  or rivet heads, and the bill of materials lists the screws or blind rivets.
- **Drilling pattern:** the report *Drilling pattern* lists every hole and cutout of
  every face with its letter, its dimensions from the bottom left corner of the face (as
  the NC data), size, thread and operation. A *Drilling pattern* page of an enclosure
  (*New drilling pattern page*, `add_page kind=drilling enclosure=+CAB1`, also
  `kind=mounting`) draws its faces with ordinate dimensions and the legend of the kinds.
- **Door devices in 3D:** indicator lamps, pushbuttons, the emergency stop, selector and
  key switches and the buzzer show their bezel, lens, button, mushroom, knob, key or
  dome in front of the door (part data `Outside`: how far they stand out of it), their
  holder and contact or lamp block behind it.
- **Switchboard meters:** analog ammeters and voltmeters (72 and 96 mm, dial with scale
  and pointer) and digital ones (LED display) with their models; the doors of the pump
  station cabinets show the supply voltage and the currents of both pumps.
- **Heater, thermostat and rail socket in 3D:** the enclosure heater shows its finned
  heat sink and the fan behind its grille, the enclosure thermostat its red (heating) or
  blue (cooling) dial with its scale, the socket outlet for mounting rails the round
  type F socket in its front.
- **MCP server without an installation:** every release has the MCP server as an MCP
  bundle per platform (`OpenECraft-MCP-<version>-windows-x86_64.mcpb`,
  `-linux-x86_64.mcpb`, `-macos-universal.mcpb`), which Claude Desktop and other clients
  install with a double click; it asks for the project folder and the tools to offer.
  A published release enters the bundles in the official MCP Registry as
  `io.github.nilres/openecraft`, from where other directories and clients list the
  server ([command line](docs/command-line.md)).
- **Wall cabinets of Striebel & John with their panels and accessories:** the catalog
  `striebel_john` has the ComfortLine A wall cabinets of 5 to 9 rows and 1 to 5 field
  widths (A15 to A59, among them the A37, 2CPX052032R9999) and 380 parts that fit them;
  a cabinet lists the panels of its height that are not wider than it is: distribution,
  media, meter, blind and mounting plate panels, among them the complete, wired meter
  panels for electronic meters (BKE-I) and for 3-point mounting with 1 to 6 meter
  places on 1 to 3 field widths, conversion kits and combination sets, EDF
  profile rails, doors, locks and handles, flanges, joining sets, the trim frame for
  flush mounting, N/PE terminals, busbar connectors and feed-in housings, with their
  EAN and list prices.
- Sheet wires can be bent between fixed terminals, reshaped with a midpoint handle, printed and straightened again. The CLI and MCP expose the curve through the wire properties.
- **Zooming in 3D stops at what is under the pointer:** the wheel, a pinch and the key
  for closer zoom in on the solid face under the pointer (a device, the mounting plate,
  the back of the enclosure, a wall of a room), coming ever closer to it but no longer
  through it; walls seen through and hidden walls in front are zoomed through as before.
- **Control points of wires, cables and tubes:** right-click a route over the mounting
  plate, on a wall of a room or in the 3D view and *Add control point*, then drag the
  point; the route is searched again through its control points, keeping its bend
  radius and clear of everything (a wire with control points is routed in 3D instead of
  in the cable ducts). A point the route cannot be led through (in a device, outside
  the enclosure, too tight for the bend radius) is an error, drawn in red, and the route
  is laid without its control points; the status line tells the result. Only the
  route whose control points changed is searched again at once (an arc runs round the
  point meanwhile), the whole routing follows in the background. The front view of a
  room now shows the routed wires, cables and tubes seen from the face. Commands `add_control_point`,
  `move_control_point`, `remove_control_point`
  ([3D routing](docs/features/panel-layout.md#3d-routing)).
- **Resize on the page:** a selected rectangle, ellipse, image, structure box or device
  box shows grips at its corners and edges, dragged on the grid to change its size
  (images keep their aspect ratio, the connection points on a moved edge of a device box
  go with it); lines, polylines, polygons and dimensions show grips at their points,
  circles at their radius, arcs at both ends
  ([schematic graphics](docs/features/schematic.md#schematic-graphics), #217).
- **Turn to any angle:** a selected shape, image or text shows a round handle above it,
  dragged to turn it about its middle in steps of 15° (1° with Alt), with the angle
  shown beside the pointer; rectangles, ellipses and images keep an angle (*Rotation*
  in their properties) and their grips follow it. A quarter turn (*Rotate*) keeps the
  size of an image instead of stretching it.
- **Sizes and a drawing scale:** the properties of a shape show its width and height,
  length or radius, typed to change it; a page has a scale (*Page properties › Scale*,
  `set_page scale`, 1 : 50), in which the sizes of its shapes are shown and its new
  dimensions measure.
- **Layers for other projects:** the Layers pane exports the layers with their settings
  (visible, locked, printed, colour) and imports them into another project; settings
  schemes (*Export settings…*, `export_settings`) carry them too.
- **Devices that fit their busbar system:** the check *Busbar systems* warns about a
  device made for another centre distance than the bars it sits on (mounting
  `Busbar 60 mm`) and about one that does not reach all of them. The 3-pole busbar
  systems of the catalog are wide enough for their 60 mm centre distance (150 mm), and
  example 11 has its NH fuse switch disconnectors on a 60 mm system, the supply
  terminals one on each bar. The Hager NH fuse switch disconnectors (LT) and strips
  (LVSG) and the busbar terminal KS30C have the sizes of their data sheets
  ([panel layout](docs/features/panel-layout.md)).
- **Videos on the website:** the new page `videos/` lists the videos of the project's
  YouTube channel with their pictures, and the start page and every footer link it and
  the channel. The server of the site fetches the list and the pictures four times a
  day (`installer/docker/website-videos.sh`, `OPENECRAFT_VIDEOS_CHANNEL`,
  `OPENECRAFT_VIDEOS_INTERVAL`); a visitor's browser reaches YouTube only by following
  a link ([website](docs/website.md#videos)).
- **More of the website to find:** every symbol of the library has a page of its own
  (`symbols/no-contact/`, …) with its drawing to download as SVG and DXF, its data and
  the other symbols of its category, in English, German, French and Spanish. The
  documentation of the site (tutorial, installation, features, command line, plugins,
  servers) is translated into German, French and Spanish (`docs/de/`, `docs/fr/`,
  `docs/es/`). New reference tables: the letter codes of IEC 81346-2, the wire colours
  of IEC 60204-1 and IEC 60445 and the IP ratings of IEC 60529. New tools that run in
  the browser with the calculations of the editor: cable size, short-circuit current
  and the fill of wiring ducts and conduits, and the DXF and DWG viewer as converter
  pages (DWG to PDF, DXF to SVG, DWG to DXF)
  ([website](docs/website.md#pages-the-build-writes)).
- **The installation in the schematic:** a socket outlet, switch, light or heating
  element put into a room of the floor plan for a protective device goes into the
  schematic: a device with its part on the installation page of the circuit, drawn
  with a cable from the device before it. The circuits in the *Buildings* pane are read
  from the schematic, with the devices behind each protective device (through switches,
  contacts and terminals), their connections and cables; the lengths are those of the
  3D routing (estimated until routed). Devices drawn in the schematic by hand are placed
  with a click, or take an outlet, switch or light placed before. Heating elements
  (panel heaters, towel radiators, infrared ceiling panels) are put in like the other
  devices. They are also placed with a click on a wall or the ceiling in the 3D view
  (*Insert › Outlets, switches, heating*, with the protective device chosen at the top
  of the menu, whose list now fills its height). In a net with several cables each
  connection now takes the cable of the
  wires at its connection points. Commands `place_installation`, `list_circuits`,
  `place_circuit_device`, `write_circuit_cables`
  ([installation](docs/features/panel-layout.md#installation-outlets-switches-lights-and-their-circuits)).
- **Installation of a house:** circuits branch at junction boxes (each device's cable
  comes from the device chosen, *Cable from*, `from`; the cable keeps its source and
  target, which its connections and 3D route follow), three-pole protective devices
  feed CEE socket outlets, cooker connection boxes and three-phase heaters, data and
  antenna outlets and smoke alarms are placed without a circuit, a point outside a room
  puts the device on the outside of its wall, and `place_installation` takes the device
  tag, mounting height and the cable's tag, type, part, cores, cross-section and a known
  length. `place_cabinet_device` puts a device into a distribution board with the size of
  its part. CEE socket outlets, junction box lids, device connection boxes, smoke
  alarms and sauna heaters have their own 3D models. After placing, the status says
  whether the device went into the schematic and with which cable; one placed without a
  protective device goes in later with *Put into the schematic* in its properties. Fixed: with two or more devices on a breaker the first cable was missing
  from the circuit and its cores were counted on the next one; a residual current
  device behind a feeder counted as protecting the feeder and all its other circuits;
  a two-way switch was drawn as an auxiliary contact without a main function (now a
  manually operated changeover switch, symbol `co_man`); `tag` was ignored without
  `breaker` and the mounting height on the outside of a wall; a junction box counted as
  a load of 16 A in the cable sizing (now it passes on the loads of the cables leaving
  it). A two-way switch fed from another one makes a two-way circuit, with intermediate
  switches (`GEN.SW-INTER-UP`, symbol `co_inter`) between them for more switching
  points: the installation page joins their travellers, and a light without `from`
  hangs on the last switch, which also takes the lights placed before it (other devices
  stay where they are fed from; a switch after a closed pair starts a circuit of its
  own). The cables
  between the switches have four cores and carry the neutral and the protective
  conductor on to the lights; the next switch is drawn on the page of the one before.
  A blind switch is no two-way switch. The spare traveller of a two-way switch working
  alone is left free on purpose: connection points named in the new function property
  *Unused connection points* (`function.unused_pins`) are not reported as open; those of
  an intermediate switch without a last switch stay open. A junction box passes on only
  the loads behind it (cables starting there, known by their source); a single-phase
  load behind a box on a five-core feeder is computed single-phase.
- **Placing in the 3D view:** a click on a wall or the ceiling of a room places the
  part there, also outside the installation zones: near its mounting height it goes at
  that height, farther off at the height clicked. While placing, the part is shown
  see-through where it would go. Delete removes what is selected in the 3D view; a right
  click opens a menu with *Delete* and *Properties*. While the 3D routing is searched
  again after a change, the 3D view says so. A full installation page is continued on
  a new page after it (from the twelfth single-phase device of a circuit the devices
  were left out of the schematic before).
- **CEE sockets of Mennekes and a cooker connection box of Merten:** the catalogs
  `mennekes` (CEE wall sockets 27005, 5515 and 7233 with circuit breaker and RCD; 16 A
  and 32 A, 5 poles) and `merten` (cooker connection box 520427 for flush mounting), in
  the installation menu for three-phase circuits.
- **Junction boxes of Spelsberg with WAGO connectors:** the catalogs `spelsberg`
  (junction boxes Abox 025-L to 350-L) and `wago` (splicing connectors 221 and 2273). A
  Spelsberg box placed on a wall hangs there as an enclosure of the room, opened and
  routed into like any enclosure, with a WAGO 221-415 inside that is its device (a
  connector per conductor in its parts).
- **Cable glands for new cables:** a cable that leaves a cabinet and finds no free
  cable gland gets one of its size (*Add cable glands for new cables* in the enclosure
  properties, `set_auto_glands`; on by default): in the roof for a device in the room
  the cabinet stands in, in the bottom for one in the field or of a cabinet hanging on
  the wall; where that face is full, in the next face the cable can leave through
  (bottom or roof, then the sides and the rear; not a side against the next cabinet of
  the line-up nor the sides of one less than 150 mm deep, not the rear of one hanging
  on the wall or standing against it, its bottom only for a place below it, measured as
  the routing heads for it: in the room or in a cabinet there, or the wall penetration
  to another room). A cable that finds no free place is
  reported with its cabinet and why (`glands_missing`, `missing`). *Add the missing
  ones* (`add_cable_glands`) adds them for all cables at once.
- **Smaller rooms from floor plans on paper:** *Smallest room* (`min_room`) sets the
  smallest room kept by the detection (1 m² before: a WC or a closet was lost).
- **Narrow lettering:** texts have a width factor, drawn so on screen and in the SVG,
  PDF and DXF / DWG exports (`add_text`, `update_text` with `width_factor`).
- **Coloured frame artwork:** a coloured logo in the artwork of a plot frame keeps its
  colours.
- **Lights and heaters in 3D:** ceiling lights, downlights, wall, panel and emergency
  lights, panel heaters, towel radiators and infrared heating panels get generated 3D
  models instead of plain boxes.
- **Floor plan on paper in the room's floor plan:** the scan or drawing under a level
  is drawn under the floor plan of each of its rooms too (*Show › Floor plan on
  paper*).
- **Buildings pane in tabs:** *Site*, *Building*, *Roofs*, *Earthing*, *Floor plan on
  paper* and *Electrical installation*, each with the site plan.
- **A website with more to find:** the build of the website now writes a page for
  every category of the symbol library with the drawings of its symbols, a page for
  every example project with its sheets, its PDF and a link into the live demo, the
  documentation (tutorial, installation, features, command line, plugins, servers)
  and the release notes with an Atom feed (`news/feed.xml`), beside new pages with
  questions and answers, guides (terminal diagram, wire list, bill of materials, DXF
  and DWG export) and comparisons with single products. Three tools run in the
  browser with the code of the editor, nothing is uploaded: a voltage drop
  calculator, a DXF and DWG viewer and converter (SVG, PDF, DXF, DWG) and a viewer
  for EDZ and other parts files (CSV, JSON). *Copy link* in the demos writes an
  address that opens an example at a page, a place of the panel or a report
  (`?example=conveyor&page=3#studio`), and the first screen shows a screen recording of the
  demos when the build is given one, and the stars and contributors of the repository,
  which the Docker image of the website asks GitHub for every hour. New crate `openecraft-site`
  ([website](docs/website.md#pages-the-build-writes)).
- **Less for a search engine to complain about:** the Docker images of the website
  and the web editor send the license files with `X-Robots-Tag: noindex`, the page of
  the web editor has a description, and the documentation says how the reverse proxy
  redirects `www.` to the address of the site
  ([website](docs/website.md#docker-image)).
- **The public parts server is preset:** the editor's data portal, the parts manager
  and the command line connect to
  [parts-server.openecraft.org](https://parts-server.openecraft.org) until another
  server is entered (before: `http://127.0.0.1:8090`); the privacy notices name it
  ([public parts server](docs/parts-server.md#public-parts-server)).
- **Reports found by their standards:** the filter of the *Reports* pane (and of the
  website, `list_reports` with `search`) also finds a report by the standards it
  follows, ignoring spaces and dashes: `VDE 0100 600` or `IEC 60364-6` find the
  inspection and test report, `ISO 13849` the safety functions. Plugins give their
  reports search terms with `keywords`.
- **Installation plans:** socket outlets, switches and lights (new generic ceiling
  lights, downlights and wall lights, in the schematic with the new symbol *Luminaire*:
  L, N and PE) are put into the rooms with a click on the floor plan of a level
  (*Buildings* pane) and drawn there with the symbols of installation plans. The cable
  lengths and the voltage drop from the supply (feeder cables to the board, cable
  reactance) of the final circuits are worked out, checked against the rule sets and
  written into the cable list. Report *Installation circuits*, check *Installation
  circuits*, plugin `installation` (`list_breakers`)
  ([installation](docs/features/panel-layout.md#installation-outlets-switches-lights-and-their-circuits)).
- **Floor plans on paper under the levels of a building:** a scan or drawing (PDF,
  PNG, JPEG, TIFF, …) goes under a level in the *Buildings* pane, to scale (measured on
  a dimension of the drawing) and in place; *Find rooms* finds the walls, doors,
  windows and rooms in it and *Make rooms* makes them rooms of the level with their
  doors and windows. Commands `import_floor_plan`, `set_floor_plan`,
  `calibrate_floor_plan`, `detect_floor_plan`, `trace_floor_plan`
  ([floor plans on paper](docs/features/panel-layout.md#floor-plans-on-paper)).
- **Inspection and test report (IEC 60364-6 / DIN VDE 0100-600):** a report of the
  initial verification of the installation, filled in from the schematic: every
  protective device fed from the mains is a circuit, with its description, cables,
  cross-section, tripping characteristic and rated current, the residual current
  device protecting it (type, selective or not, rated residual current) and the
  highest loop impedance that passes (TN: U0 / Ia or U0 / IΔn; TT: 50 V / IΔn; IT:
  the second fault). What the project does not give is marked *missing*, not
  assumed. The results measured on site (protective conductor, insulation with its
  test voltage, loop impedance, voltage drop, RCD tripping current, tripping times at
  IΔn and 5 × IΔn, contact voltage, polarity, phase sequence, function test, tester,
  date, instrument, remark) are checked against the limits. The power supplies and
  transformers are the sources of SELV, PELV and separated circuits, with their
  insulation and the highest voltage of SELV and PELV. The report adds its data
  (client, site, installer, reason, inspector, instruments, Ze, prospective fault
  current, earth electrode resistance, main bonding, insulating floors and walls, in
  IT systems the insulation monitoring device and the first fault current, next
  inspection), the visual inspection of 6.4.2 with own items, an overall verdict
  (*Passed*, *Not passed*, *Incomplete*, *Not tested*) and a signature that any later
  change takes away. Insulation is recorded L–PE, N–PE and L–N; the protective
  conductor is shown against its resistance calculated from the cables; the fault
  current measured at the origin is checked against the breaking capacities. Every
  limit is a setting of the report with its default and source, for the edition the
  installation is verified against. Entered in the editor's pane *Tools › Inspection
  and test report* (without a project server), in *Edit in table*, with the command
  `inspection_report` and **on a
  tablet or a phone** on the web page of the project server, where reviewers and
  editors save each card without opening the project and without a lock. The report
  exports as an Excel workbook ([#215](https://github.com/nilres/OpenECraft/issues/215)).
- **Website and public servers:** the website [openecraft.org](https://openecraft.org)
  with its live demos, the web editor at
  [editor.openecraft.org](https://editor.openecraft.org), a public parts server at
  [parts-server.openecraft.org](https://parts-server.openecraft.org) (the bundled
  manufacturer catalogs, readable without an account) and a public project server at
  [project-server.openecraft.org](https://project-server.openecraft.org) (with an
  account). The packages name the website as their homepage.
- **Pages of the website for comparing and for each kind of work:** OpenECraft beside
  EPLAN Electric P8, AutoCAD Electrical and QElectroTech (`/compare/`), and pages for
  panel builders, electricians and schools (`/panel-builders/`, `/electricians/`,
  `/education/`), readable without WebAssembly and in the languages of the website.
- **MCP server for agents:** it lists the about 50 tools for schematics (about 30 kB
  instead of 260 kB for all 446) and reaches the others through `find_tools`,
  `describe_tool` and `call_tool` (`OPENECRAFT_MCP_TOOLS=*` lists all of them as
  before). Relative paths are in `OPENECRAFT_MCP_ROOT`, also when a client such as
  Claude Desktop starts the server in a folder of its own; the instructions name the
  folder, and messages show Windows paths without `\\?\`. Cables: commands
  `add_cable`, `set_cable` (type, cores, cross-section, length, description) and
  `list_cables`; `add_cable_definition` creates the cable it names; a cable part with
  other core designations (`apply_cable_part`, also in the editor's *Cables* pane)
  moves the wires to the new cores instead of leaving "core 1 is not a core of the
  cable". Without a parts server `parts_search` and `parts_get` use the project and the
  built-in catalog, and `assign_part` names similar parts for an unknown number.
- **Contributing and AI agents:** a contributing guide, issue forms for bugs, features
  and parts, and a guide with a reproducible demo for using the MCP server with Claude
  Code, Claude Desktop, Cursor or VS Code ([AI agents](docs/launch/ai/README.md)); the
  store listing of the Linux packages has screenshots.
- **Legal notice, disclaimer and privacy notice in the editor and on the servers:**
  *Help › Legal and privacy* of the editor and *Legal and privacy* of the parts manager
  show the disclaimer of OpenECraft and a privacy notice (what the application stores
  and which servers it talks to); the web pages
  of the parts server and the project server have the links *Privacy* and *Legal
  notice* and the disclaimers below the page. The operator of a web editor or a server
  sets the legal notice (*Impressum*) and an addition to the privacy notice with the
  fields of the website: `legal` of the `config.js` of a web editor or a web parts manager, `[legal]` of a
  server's configuration file, or the variables `OPENECRAFT_LEGAL_…` of the Docker
  images ([web editor](docs/installation.md#legal-notice-of-a-web-editor),
  [parts server](docs/parts-server.md#legal-notice-disclaimer-and-privacy-notice),
  [project server](docs/project-server.md#legal-notice-disclaimer-and-privacy-notice)).
- **Smaller download of the web editor:** the Docker image of the web editor
  compressed the 61 MB WebAssembly anew for every visitor, quickly and therefore to
  24 MB. The build of the image now compresses it once and nginx sends that copy:
  12 MB with Brotli to browsers that ask for it (over HTTPS), 21 MB with gzip
  otherwise. The image of the website sends Brotli copies of its module and of its web
  editor as well. `worker.js` of the web editor, which has no hash in its name, is no
  longer cached for a year, so a new image is not run with the worker of the old one
  ([web editor](docs/installation.md#docker-image-of-the-web-editor)).
- **Faster start of the web editor:** the page shows the progress of its download
  instead of a text alone. It no longer carries the texts of all twenty languages:
  those of English, German, French and Spanish are built in, the file of another
  language is fetched when the language is used (`i18n/` beside the page). The
  settings of the editor are stored as JSON, which leaves the code for a second format
  out of the page; the desktop still reads the settings stored before, the web editor
  starts once with its default settings and an empty macro library (the open project
  and the parts database are kept). A release build of the page is optimised for size
  (cargo profile `web`), which makes a search of the 3D routing 7 % slower. Together
  the WebAssembly shrinks from 61 MB to 32 MB: 8 MB with Brotli, 12 MB with gzip.
  The web builds of the parts manager (28 MB to 23 MB) and of the website's module
  (40 MB to 28 MB) are optimised for size as well; the desktop programs stay
  optimised for speed.
- **Light theme on Linux:** with the theme *System* the editor and the parts manager
  started dark on Linux, where the window system does not report the desktop's theme.
  They now take the colour scheme of the desktop from the settings portal (GNOME, KDE
  and others, also in Flatpak and snap) or a dark GTK theme (`GTK_THEME`), follow a
  change of it while running and are light without either. A theme chosen in the
  settings stays as it is.
- **AppImage updates with AppImageUpdate:** the AppImage carries update information
  (`gh-releases-zsync`) and each release has its `.zsync` file, so AppImageUpdate,
  Gear Lever and similar tools update it from the latest release, downloading only the
  changed parts. The editor's own update keeps working.
- **Report a bug from the editor:** a *Report a bug* button at the right of the quick
  access row (also Help › Report a bug… and File › Help) opens a form for what
  happened, the steps and the expected result, with a screenshot of the window and
  the technical details (version, system, language, workspace, counts of the open
  project, the last messages; no project contents), all reviewable and editable.
  *Open GitHub issue form* opens a new issue on GitHub with the report filled in and
  copies it; nothing is sent from the editor. The screenshot is copied or saved as PNG
  to attach it there.
- **Logo in the editor:** the quick access row at the top of the editor (desktop and
  web) starts with the OpenECraft logo and name, as the website and the servers' web
  pages do; clicking them shows *About OpenECraft*. The web editor's browser tab shows
  the logo too.
- **Icons without stray lines:** the icons with an ellipse (Report a bug, language,
  cable, ellipse, database) drew a thin line through themselves and their
  surroundings, and the filled ones (select, star, theme) had faint spikes at their
  points. They are now drawn cleanly in the light and the dark theme.
- **Loading screen in the web editor:** opening a large project in the browser, such as
  example 11, froze the page for up to half a minute (Firefox reported the page as not
  responding). The web editor now shows the *Opening the project* screen, as the desktop
  app does, and searches the 3D routing of the cables, which took nearly all of that
  time, in a worker of the page (`worker.js`, a second instance of the module), so the
  page stays responsive meanwhile. So it does after an edit that changes the wiring
  and after a change of the language: the analysis follows at once, the routes once
  the worker found them, as on the desktop. The examples' routings come with the page
  (`routing/`, as on the website), so an example opens in about a second.
- **Website on phones and tablets:** the console section made the page several
  screens wide and the bar was cut off on a phone. The sections now fit the screen,
  the links of the bar are a menu on narrow screens, the demos follow the width of the
  screen and say how to use them with fingers, and buttons and list rows are larger
  on touch screens. With the browser's data saver the 40 MB module is loaded with the
  first tap, not while scrolling.
- **Website in all 20 languages:** the texts of the website were translated into
  English, German, French and Spanish only; the 16 further languages now have them
  too.
- **Compressed downloads behind a reverse proxy:** the website and web editor images
  sent the WebAssembly (40 MB instead of 15 MB for the website), the scripts and the
  style sheet uncompressed when a reverse proxy spoke HTTP/1.0 to them, as nginx's
  `proxy_pass` does by default. They now compress for HTTP/1.0 too and answer with
  `Vary: Accept-Encoding`, so that caches keep the compressed and plain files apart.

## [0.1.2] - 2026-11-15

- **Website with live demos:** `website/` is a page that presents the project and
  runs it: the schematic editor and the panel in 3D as canvases, the project check,
  the reports, a console with the commands of the command line and the exports, all
  on one example project in the browser, in the 20 languages of the editor. It is
  deployed as static files (`cd website && trunk build --release`) or with the Docker
  image `ghcr.io/nilres/openecraft-website`, which serves the web editor at `/editor/`
  as well ([website](docs/website.md)); where the links of the page lead (web editor,
  repository, downloads, documentation, issues) is set in `config.js` or with
  environment variables of the image (`OPENECRAFT_EDITOR_URL`, …). The 3D routing
  of the examples comes with the page; that of a changed project is searched in a
  worker, so the page stays usable meanwhile. The demos are the editor's own code: its
  shell tables, document state and drawing views moved into the library crates
  `openecraft-shell`, `openecraft-session` and `openecraft-canvas`.
- **Legal notice on the website:** the operator of a site sets a legal notice
  (*Impressum*: name, address, email, phone, representative, register entry, VAT ID,
  responsible person, further text) in `legal` of `config.js` or with the variables
  `OPENECRAFT_LEGAL_…` of the Docker image; the footer then links to it, labelled in
  the language of the page ([website](docs/website.md#legal-notice)). The image
  writes `config.js` with a start script, so any character is allowed in a setting.
- **Privacy notice, licenses and disclaimers on the website:** the footer links a
  privacy notice (what the page does: no cookies, no tracking, nothing sent; the
  operator adds the hosting and the server logs with `legal.privacy` /
  `OPENECRAFT_LEGAL_PRIVACY`) and the license files of OpenECraft, its fonts and its
  libraries, and says that OpenECraft is not affiliated with the owners of the
  product names it mentions and comes without warranty. The page has a Content
  Security Policy that keeps it to its own address, the Docker image sends
  `Referrer-Policy` and `X-Frame-Options`
  ([website](docs/website.md#privacy-notice-licenses-and-disclaimers)). The image
  sends the WebAssembly compressed by its build instead of compressing it for every
  visitor, and the page has an icon for the home screen of iPhones.
- **Website shown before its demos are loaded, and in every language for search
  engines:** the page shows a picture of the first sheet and loads the 40 MB module
  afterwards (at the first scroll, click or key, or when the browser has time). The
  build writes the page in every language beside the English one (`de.html`, …) with
  translated title and description; with the public address the pages name each
  other (`hreflang`) and the sitemap lists them. The image logs visits without whole
  IP addresses, and links to the page are previewed with the name and a screenshot
  ([website](docs/website.md#search-engines-and-link-previews)).
- **Website for search engines and link previews:** the page has Open Graph and
  Twitter card tags, structured data (`SoftwareApplication`), a translated title,
  texts for the pictures of the gallery, which are WebP files of a fourteenth of the
  size of the screenshots, and headings in order. With its public address
  (`OPENECRAFT_SITE_URL` of the Docker image, or `installer/docker/website-site.sh`
  on a page deployed by hand) it gets a canonical address, a preview image for links,
  a sitemap and a robots.txt naming it
  ([website](docs/website.md#search-engines-and-link-previews)).
- **Automatic saving of shared projects**: a project opened from the project server
  is saved to it by itself, 30 seconds after a change and every 30 seconds while the
  work goes on (*Settings › Servers* or the *Project server* pane: on / off, 10 to
  600 s). Unfinished drags and text inputs are not sent, saves run one at a time and
  release no locks; `Ctrl+S` still saves at once. The status bar and the pane show
  *Saved*, *Not saved yet*, *Saving…*, *Waiting for the server*, *Save failed* and
  *Partly saved* apart, with the time of the last save the server confirmed. During
  an outage the changes wait, the local recovery copy is written at once (and named
  only once it is written) and the save follows when the session goes on
  ([project server](docs/project-server.md)).
- **Properties and copies of server projects** (#186): the project list of the
  *Project server* pane selects a project; *Properties…* shows its properties as
  saved on the server and changes them without opening the project (for who may
  change the project data, while nobody has locked it; only the properties are
  written, never the whole project). *Copy project…* shows the properties of the copy
  at once: a free name on the server and the title, description, company, author,
  date, revision and project properties of the original to adjust; *Create and open*
  creates the copy from the saved state and opens it, *Cancel* leaves nothing on the
  server. The original, its sessions, locks and access rights stay untouched; the
  copy belongs to who created it and starts without the original's review records,
  released revisions and baselines unless asked for. Unsaved changes of the open
  project are asked about first; a project changed on the server meanwhile is
  reported before the copy is made. The server records the project and revision a copy
  was made from. Needs the updated project server.
- **View cube in the 3D views**: the 3D view of the panel layout shows a view cube
  in its top right corner and an axis triad (x red, y green, z blue) bottom left. A
  click on a face, edge or corner of the cube turns the camera to look from there
  (26 views, the corners isometric), a drag on it orbits; its buttons turn the view
  by 90°, go back to the starting view or show everything. It replaces the buttons
  of the standard views. The 3D previews of parts (part editor, data portal,
  installation) have a small cube without labels and glide to the view clicked.
- **Who created and last changed a shared project**: the project list of the
  *Project server* pane and of the server's web page shows *Created by*, *Last
  changed by* and *Last changed* for each project (`created_by`, `created_at`,
  `changed_by`, `changed_at` of `GET /api/v1/projects`). The project server records
  the signed-in user of the creation and of every save that changes the project;
  opening, keeping a session alive and saving unchanged content do not count.
  Projects of earlier versions show *Unknown* until their next change.
- **Docker image of the web editor:** `ghcr.io/nilres/openecraft-web` serves the
  web editor with nginx on port 8080, built by `installer/docker/Dockerfile`
  (target `editor-web`) and published with the server images;
  `installer/docker/compose.yaml` starts it with both servers
  ([installation](docs/installation.md#docker-image-of-the-web-editor)).
- **Web page of the project server**: started with `--web` (or
  `OPENECRAFT_PROJECT_WEB=true`, `web = true` in its configuration file), the project
  server serves a web page with the projects the user may see and a read-only view of
  each: the pages by section or by structure, the devices with their places and the
  pages drawn as on paper, with the locks of the users working on them. Project
  managers edit the permissions of their projects; administrators get an
  administration area for the users, the access rights (access without sign-in,
  roles, grants) and the directories (Active Directory, LDAP, with a test), and a
  view of the open sessions (user, project, saves, locked pages) with the history of
  the ended ones, which the server keeps in `sessions.jsonl` of its data directory. The
  server also offers the directories over its API (`/api/v1/directories`) and tells
  the caller's user and rights in `/api/v1/info`. The page shares its sign-in, access
  administration and styles with the parts server's data portal (new crate
  `openecraft-web`), and its project views with the editor's navigator (new crate
  `openecraft-view`).
- **Shared projects recover expired sessions** (#183): the editor tells a server
  that does not answer, an ended project session (expired, or the server restarted)
  and an invalid sign-in apart. An ended session opens the project again with the
  existing sign-in, without asking for the password; your unsaved changes are put
  onto the server's current project and lock again, while changes another user
  made meanwhile (or pages they removed) win and your version is kept in
  *Project server › Kept changes*. After an invalid sign-in, signing in again in the
  Project server pane continues the project. A failed save now shows the lost
  connection at once; the pane and the status bar show the connection apart from
  whether your changes are saved on the server, and a restored connection clears the
  old connection error but not an unsaved failed save. *Keep working on a local
  copy* ends the shared session and keeps the project with your changes locally.
- **Freestanding PV arrays:** ground-mounted PV arrays on the plot, added in the
  Buildings pane (*Freestanding PV arrays*) or clicked into the site plan: rows of
  tilted tables with modules on top of each other, on rails over table beams on rammed
  posts (generic `GEN.PV-POST-RAM` and `GEN.PV-TABLE-BEAM`), free of shade in winter.
  Their modules and mounting go into the bill of materials, they have strings like the
  arrays on the roofs, their leads run through a cable trench to the devices, and the
  site plan and the 3D view draw them. Checked for arrays on each other, on a room and
  outside the plot boundary. Commands `add_pv_array` / `set_pv_array` without building
  and roof, with `stack` and `clearance`
  ([panel layout](docs/features/panel-layout.md#buildings-levels-and-shafts)).
- **Roofs picked in 3D:** a click on a roof in the 3D view shows it in the Layout
  properties, where a PV array or a roof window is added at the point clicked. The
  PV array window adds a string to the array with *+ String* beside its strings.
- **Shared saves one at a time** (#182): a save to the project server waits for
  the answer to the one before it (Save or Ctrl+S again sends the project as it is
  then), and an answer marks only what its request sent as saved: edits or Undo
  made while saving stay unsaved. Save and release keeps a page edited again
  while saving and requests its lock again. Answers that arrive out of order no
  longer take the project back to an older revision, a failed save sends and
  releases nothing more, and closing or replacing a shared project ends its
  session only after the save under way. The live project server tests run with
  `scripts/test-project-server-live.ps1` (formerly `test-cable-rename.ps1`).
- **Keep me signed in** (#184): optional project-server sign-in persistence on
  Windows using Credential Manager, separately for each server and account. The
  editor validates the saved session and reads current account rights before
  using it. Sign out preserves open work as a local recovery copy, removes the
  remembered credential and ends the account session after pending project closes.
  Change user keeps the remembered sign-in for switching back. Reauthentication
  retains pending save confirmations; stale windows cannot delete newer tokens.
  Browser, macOS and
  Linux sign-ins remain in memory only; remembering does not extend server expiry.
  Remembered sign-in requires the updated project server; older servers still
  support manual sign-in.
- **Shared saves keep conflicting local edits** (#181): when the project server
  leaves changes out of a save (locked or changed by another user), when a lock
  is refused or lost, or when another user changed a target first, the editor
  keeps your version before it shows the server's. *Project server › Kept changes*
  lists these copies to compare with the open project, take over again as an
  undoable edit (not while another user holds the lock), export as a project file
  or discard; they are stored and survive closing the app or reopening the
  project. A partial save is reported as such and never marks the project as
  saved; the unsaved-changes question mentions the kept copies. Changes still
  waiting for their lock are no longer replaced by a refresh.
- **Cable core labels** (#172): automatic text clearance from definition lines,
  wires, nearby symbols and labels; direct text dragging without selecting the
  wire first, with a hover target. Align the crossed core labels of a definition
  with a page preview, common side and clearance. Applying replaces only those
  label positions in one undo step; manual offsets retain their original meaning.
  Unresolved placement conflicts are outlined in the editor and block alignment.
  The same positions are used by screen, SVG and PDF, and by the registered
  `preview_core_labels` / `align_core_labels` commands.
  **Rendering change for existing projects:** automatic labels without manual
  offsets use the new layout, including on released pages and in PDF/SVG exports.
  Release protection prevents edits; it does not select the previous renderer.
  Saved manual offsets retain their positions. Page drawing reuses the caller's
  index and the editor shares one label layout for drawing and pointer targets.
- **Quick cable rename** (#174): select a cable definition or its label and use
  *Rename cable…* in the context menu, the properties or the cable navigator.
  The dialog selects the complete tag, validates it before applying and updates
  references across pages in one undo step. Shared projects acquire all affected
  locks first. Also available as the `rename_cable` CLI/MCP/plugin command.
  Canvas context menus stay open during a left-button press so their commands
  actually run on release.
  Session-bound snapshots keep own locks identifiable when loading concurrent
  page changes. Older servers use their GET snapshot and an authenticated status
  at the same revision, preserving own locks without guessing from user names.
  Cancelling an in-flight rename releases its new locks after the request has
  finished; existing locks and locks protecting other local edits are kept.
- **Cable core assignment** (#173): preview crossed wires, free cores and the
  assignment order from the line start. Insufficient cores or conflicting wire
  assignments leave all pending assignments unchanged and show a persistent
  check warning. Correct the cable/core list before assigning again. Existing
  assignments and cores used on other pages are preserved. CLI/MCP can inspect
  `preview_cable_definition` and explicitly `apply_cable_definition`.
  Rejected new definitions do not create unused cables. Imported core names
  without a cable are preserved as conflicts; disabled assignment buttons explain
  the reason. Interactive previews reuse the session index.
- **PV arrays in 3D:** a click on an array opens its properties (modules and their
  data, peak power, mounting and material, earthing, strings with their values and the
  lengths of their leads, problems, and its settings). The cabling of the strings is
  drawn from module to module and down to the generator junction box (`combiner`) with
  the DC main cable on to the inverter: every module's plus lead (red) meets the next
  module's minus lead (black) at a connector; *Show › See-through PV modules* shows it
  under the modules. The mounting gets roof hooks
  and an earthing point with its clamp on each rail or row of mounting bases, bonded by
  the earthing conductor to an earthing busbar (`set_pv_array` `earthing`). *Show ›
  Hide PV modules* shows the mounting. A room under the roof shown alone shows the
  arrays and the roof windows over it; roof windows are no longer covered by the roof
  seen through from outside. Example 16 places the inverter and the bonding busbar in
  the attic ([panel layout](docs/features/panel-layout.md#buildings-levels-and-shafts)).
- **Earthing and lightning protection:** buildings get earth electrodes (foundation
  earth electrode in meshes, ring earth electrode, earth rods; connected to a main
  earthing busbar) and a lightning protection system of class I - IV (air-termination
  conductors on ridges and hips or as a mesh on flat roofs, air-termination rods, down
  conductors with test joints into the electrodes), added in *Site › Earthing and
  lightning protection* (rods clicked into the site plan), with their material,
  diameter and mounting hardware (conductor holders, rod holders or concrete bases),
  selected by a click in 3D or the site plan and set in their properties, drawn in 3D and in the site plan,
  their material in the bill of materials, checked (down conductors per class, PV
  arrays in the protection angle). Commands: `add_earth_electrode`,
  `set_earth_electrode`, `set_lightning_protection`, `add_air_rod`, `set_air_rod`
  ([panel layout](docs/features/panel-layout.md#buildings-levels-and-shafts)).
- **Moving buildings:** *Site › Move buildings* is an edit mode of the site plan in which
  buildings are dragged to their places and turned by 90°, with the rooms standing in
  them.
- **Outlets, switches and heating:** the menu has tabs, a search, filters by maker and
  type and a 3D preview of the part picked; outlets and switches are drawn with their
  models in the 3D view (frames, sockets with earthing clips, tilted rockers).
- **Split projects for version control.** A project can be stored as
  a folder of small files instead of one `.oec` file: the index `<name>.oecp`, one file
  per page, one per device, part, cable and other record of the project-wide data, and
  the embedded documents and images as plain files named by their hash. Every JSON
  file is one line and depends only on the content, so a change touches only the files
  it concerns and two people editing different pages do not conflict. `convert_project
  --format oec|oecp|oecz` converts between the project file, the split project and the
  archive; `--project <name>.oecp`, `open_project`, `save_project`, templates,
  subprojects, the project index and batch changes read and write split projects. In
  the desktop editor *File › Save as split project…* writes one (into a folder of its
  own when the chosen folder holds other files), *Open*, the recent files, templates,
  the comparison, subprojects and the project database read them, *Save* rewrites only
  the changed files, and the installers open `.oecp` files with the editor. The web
  version cannot open folders and keeps `.oec` and `.oecz`. **Archives (`.oecz`) are
  written in version 2**: they hold the files of a split project instead of one
  `project.oec`, so an embedded file used several times is stored once; the manifest
  names the version (`version`), archives of version 1 are still read, and versions
  of OpenECraft before this one cannot read the new archives. The **project server
  stores its projects as split projects** (`<name>/<name>.oecp` in the data
  directory) and writes only the files a save changed; project files of earlier
  versions are converted at the first start and kept as `<name>.oec.bak`. For **git**,
  saving writes a `.gitattributes` that keeps the files unconverted, and the merge
  driver `merge_project_file` merges the JSON files record by record (fields of a
  record, records by their id, the order of pages and records, the id counter);
  `check_project_data --repair` renumbers ids two branches gave twice
  (`docs/command-line.md`). Copies of a split project start the ids of their new
  objects at different random places, so that this is rare. A save writes only the
  files this side changed: what another program changed in the folder meanwhile (a
  `git pull`) is kept and read in, and a file changed by both is not overwritten.
  A file git merged as text is named when the project is opened. Large split
  projects stay fast: the records of a kind are spread over 16 folders, a save
  writes only the pages and data that changed, the folder is read once on all
  threads, and a save is one step that a crash either leaves undone or the next
  access finishes (journal `.oecp-save`). The `.oec` file stays the default (#149).
- **Parts server: groups, catalog permissions, directories and a dashboard.** Users
  are gathered in **groups** of the server (*Administration › Groups*, `/api/v1/groups`;
  the groups of local accounts become such groups at startup), and grants to a group
  apply to its members, local or from a directory. Each catalog gets **permissions**
  of users and groups (*Catalogs › Permissions*, grants on `catalog:<id>`), which
  apply to the catalog and its parts whatever their manufacturer. Users who may change
  parts create them on the web page (*New part*) and edit or delete those they may
  change. The **Active Directory / LDAP** connections are set up and tested in
  *Administration › Directories*. A **dashboard** shows graphs of the parts (per
  manufacturer, group, catalog, lifecycle, changes per month, completeness);
  administrators hide it on the web page, with `--dashboard false`,
  `OPENECRAFT_DASHBOARD` or `dashboard` in the configuration file. **Exports carry the
  version of the server** (`export` in `export.json`, which is now an object with
  `parts`, a first line in `export.csv`, the `meta` table of backups, the header
  `X-OpenECraft-Server-Version`). The web page shows the OpenECraft logo, its title
  leads back to the start page and the list shows 10 to 200 parts per page.
  **Catalogs have company logos** (*Administration › Catalogs › Edit*,
  `/api/v1/catalogs/{id}/logo`), shown on the catalog cards and on their parts; the
  bundled catalogs bring the manufacturers' logos (from Wikimedia Commons, name badges
  for COSMO, Janitza, MDT and Pylontech). The editor's *Data portal* shows the logo of a
  part's catalog and the parts manager the logos of its catalogs, where they are also
  changed or removed; *Settings › Appearance › Data portal* (editor) and *Logos* (parts
  manager) hide them ([parts server](docs/parts-server.md), [access control](docs/access-control.md)).
- **Enclosure packages of configurators** (#176): *Import parts* (editor, Parts
  Manager, `parts_import`) reads the ZIP archive of the Rittal configurator: the parts
  of its bill of materials, the configured enclosure with size, GTIN, configuration id,
  the preview of its EPLAN macro as picture, the bodies of the EPLAN Pro Panel macro
  (or else the STEP model) as 3D model, the place of its mounting plate (part data
  `Mounting origin`, used by new enclosures of the part) and its restricted areas, and
  the macro, EPLAN project, STEP file and PDFs as attachments
  ([parts](docs/features/parts.md)). **Restricted areas** of enclosure parts (mounting
  data, on the faces of the enclosure) are drawn hatched in the panel layout, which
  reports devices in a placing area and cutouts and holes in a cut-out area
  ([panel layout](docs/features/panel-layout.md#restricted-areas)), shown in the 3D view
  and edited in a table of the part editor. An enclosure of a maker's part that names
  its system keeps that part instead of the catalog's body (also in the bill of
  materials), and the **3D view and 3D exports show the maker's model** of the
  enclosure. Mounting plates that are not centred get their size (`Mounting size`,
  `mounting_size`). Importing a part again refreshes the project's copy with what the
  import brings (models, mounting data, technical data). Unpacked EDZ files and vendor
  folders take 3D models from their 3D macros, and macros with bodies in a form not
  read are reported. The 3D macros of EDZ files give their parts a 3D
  model. *Import parts* tells its result in a box at the bottom right. Cabinet doors
  can be hinged on the right (*Door hinge*, `door_hinge`, part data `Door hinge`; the
  Rittal import finds it from the hinge blocks): the door view, the 3D view and the
  door wiring follow it. STEP files whose arcs are given by their vertices
  only (as Open CASCADE writes them) are read now, and a body STEP cannot convert no
  longer fails the whole model.
- **Logos in title blocks** (#165): title blocks and drawn report forms get image
  elements (*➕ Image*), with a picture of their own (e.g. the company logo, kept in the
  title block and its file) or the new project logo of *Project properties › Logo*
  (e.g. the customer's), fitted with its aspect ratio; the cover page shows the project
  logo above the project name or at a place and size of its own (`set_cover_logo`). Texts of forms can be bold, italic and rotated, and new placeholders show the
  previous and next page (`{page.previous}`, `{page.next}`) and revision tables
  (`{rev.1.name}`, `{rev.2.date}` …). Commands: `list_title_blocks`, `set_title_block`,
  `delete_title_block`, `set_default_title_block`, `set_page` (`title_block`),
  `add_title_block_image`, `set_project_info` (`logo`)
  ([reports and checks](docs/features/reports-and-checks.md#forms)).
- **Customised forms and drawings:** elements of title blocks and drawn forms can be
  limited to page types or to a filled placeholder (revision tables), get their own
  colour and dashes, and QR codes encode texts with placeholders. Title blocks follow
  the page type and the plot frame (*Title block by page type*, frame property). A
  **stamp** across every page follows the revision workflow (DRAFT, FOR APPROVAL,
  nothing or AS BUILT when released) and `{rev.status}`, `{rev.approved_by}`,
  `{rev.approved_date}` show who approved. Report forms get total rows, shaded rows
  and column alignment. The **company library** on the parts server shares title
  blocks, report schemes and plot frames between projects (`GET` / `PUT
  /api/v1/libraries/forms`). Commands: `set_stamp`, `set_default_title_block`
  (`page_type`), `set_frame` (`title_block`), `parts_company_forms`
  (`publish`)
  ([reports and checks](docs/features/reports-and-checks.md#forms)).
- **More data from EDZ files** (#162): connection points keep the wires their clamps
  take (smallest and largest cross-section, most wires), and the new check *Wires at
  connection points* warns about more wires than that or wires too thin or too thick.
  Drilling patterns tell tapped from through holes and give the cutout of a part (an
  HMI panel's `197 x 141` instead of a Ø141 hole); EPLAN's rail data or a text naming
  the rail make a part one for a mounting rail of that size. The product picture is
  kept with the part and shown in the part details with its mounting and wiring data,
  and the part XML of an unpacked EDZ file is read with its connection points, drilling
  pattern, macros and picture ([parts](docs/features/parts.md)).
- **Placed cutouts** (#162): a part has any number of cutouts and door cutouts, each with
  its centre, turn and corner radius (table and preview in the *Mounting* tab of the part
  editor, text `197 x 141 @ 0/-6.5 R3 15°`, read from EDZ drilling patterns). The
  openings sit there and turn with the device, the NC data carry turn and radius, and
  the manufacturing check reports cutouts beyond the device front or in the free edge
  of the door and the walls ([panel layout](docs/features/panel-layout.md)).
- **Scaled symbols** (#162): *Scale* in the properties of a placed library symbol (or
  `update_symbol` with `scale`) draws an imported symbol larger or smaller, its texts
  at their size and its wires following ([symbols](docs/features/symbols.md)).
- **Administration of the parts server on its web page:** *Administration* shows an
  overview of the server and manages the users (create, change, delete, last sign-in,
  sign out everywhere), the access rights (sign-in for reading, roles, grants), the
  catalogs (also installing the bundled ones), the import of parts, and exports and
  backups: the parts as CSV or JSON, catalogs, users, access settings (also restored)
  and the whole database as one SQLite file. On a new server an administrator signs in
  with the access token. New API: `GET /export.json`, `GET /backup`, `GET /bundled`,
  `POST /bundled/{id}`, `DELETE /users/{name}/sessions`; `GET /users` also returns the
  open sessions and the last sign-in ([parts server](docs/parts-server.md)).
- **Registration on the parts server:** users can create an account themselves
  (*Register* next to the sign-in) and become readers, when it is switched on in
  *Administration › Access rights* or with `--registration`, `OPENECRAFT_REGISTRATION`
  or `registration` in the configuration file; it is closed by default. New accounts
  wait for the approval of an administrator (*Administration › Users*: approve or
  reject) unless approval is switched off. Registrations are throttled per client,
  names that grants refer to cannot be taken. Command line / MCP:
  `parts_registration` (`enabled`, `approval`), `parts_user_approve`. New API:
  `POST /register`, `GET|PUT /registration`, `POST /users/{name}/approval`; `/info`
  tells whether the registration is open.
- **EPLAN Data Portal downloads:** DXF and commercial-data downloads use the current
  POST API, and the connection test checks the protected file-provider service without
  downloading commercial data. On Windows, an explicit Remember token option lets
  a verified PAT be shared securely between the editor and CLI/MCP through
  Credential Manager ([parts server](docs/parts-server.md#shared-data-portal-pat-on-windows)). The first
  GUI request loads the saved PAT in the background automatically, without requiring
  a connection test. Concurrent requests share the lookup.
- **Straight ferrules and terminals:** a wire or cable core with a ferrule or a crimped
  terminal runs straight out of its connection point for the length of it (with its
  collar or insulated sleeve) and bends only behind it, in the 3D routing and in the 3D
  view, instead of bending the ferrule where it goes into the device
  ([panel layout](docs/features/panel-layout.md)).
- **Keys and gestures:** *File › Settings › Keys and gestures* configures every key,
  modifier and gesture in one place: the keyboard shortcuts (now also the keys that
  move through the 3D view, and the panel layout follows the keys of Rotate, Delete and
  Fit), the modifier keys (adding to the selection, opening links, a single item of an
  assembly, *Keep connections* reversed for a move, rotating back, moving faster in 3D,
  the wheel turned sideways or zooming),
  the mouse buttons that pan, orbit, cancel, rotate while moving and the double-clicks,
  and what the wheel does, two fingers (pan and zoom together, zoom only or pan only)
  and three fingers on a touch screen. It replaces the *Navigation* and
  *Keyboard shortcuts* settings ([user interface](docs/user-interface.md)).
- **Moved wires stay connected** (#133): a wire moved on its own no longer leaves the
  connection points it ends at; it gets a new leg from the point, or slides along the
  rail it ends on. *Edit › Keep connections* (on by default) switches this and the
  stretching of attached wires off, so the selection moves alone; Alt held at the
  start of a drag reverses it for that drag. Dragging the square handle at an end of a
  selected wire moves only that end, to disconnect it or connect it elsewhere. Commands:
  `move_items` (`keep_connections`), `move_wire_end`
  ([schematic](docs/features/schematic.md#editing)).
- **Server administrator from the environment:** `OPENECRAFT_ADMIN_USER` (parts server)
  and `OPENECRAFT_PROJECT_ADMIN_USER` (project server) name the administrator account
  created at startup, as `--admin-user` does, so a Docker container gets its first user
  from environment variables alone ([installation](docs/installation.md#docker-images-of-the-servers)).
- **Full-canvas schematic crosshair:** *File › Settings › Appearance* can extend the
  placement crosshair to the edges of the schematic canvas, following the snapped
  working point.
- **AppImage on more systems:** the AppImage carries the keyboard and cursor libraries
  of X11 (xkbcommon, Xcursor, Xi), so the editor and the parts manager start on systems
  without them instead of quitting with *Library libxkbcommon-x11.so could not be
  loaded*.
- **Invisible grid lines:** connection points and wire ends off the drawing grid, as in
  imported drawings or on device boxes of any size, add invisible grid lines through
  them. The pointer snaps to them where they are nearer than the grid, so wires can be
  drawn from such points and things connected to such wires. A symbol being placed or
  moved snaps from its own connection points, so they land on such lines and
  auto-connect joins them ([schematic](docs/features/schematic.md)).
- **Auto-connect hints:** while a symbol is placed or moved with the mouse, faint
  dotted lines show the wires auto-connect would draw
  ([schematic](docs/features/schematic.md#routing)).
- **Cut, copy and paste in the panel layout** (#153): right click an item in the front
  view for *Cut*, *Copy*, *Paste*, *Properties* and *Remove* (devices go back to the
  devices to place), or use `Ctrl+X` / `Ctrl+C` / `Ctrl+V`. Rails, ducts and the other
  items are copied with what is mounted on them, without devices; cut devices go back
  to the devices to place. The copy follows the pointer until a click places it
  ([panel layout](docs/features/panel-layout.md#enclosures-and-devices)). New command
  `copy_panel_items`.
- **Profile sizes on mounting layouts** (#152): cable ducts, mounting rails and busbar
  systems are labelled with their cross-section and cut length
  (*60 × 100 mm, L = 940 mm*) on mounting layout pages and in the panel layout, on the
  longest stretch no device covers (only the length where the whole label does not
  fit), beside the end of a full one. The panel legend lists them after the devices with part number, cross-section
  (width × height) and cut length; the bill of materials lists the pieces to cut below
  each of their parts (*2 pcs, Cut length 550 mm, +CAB1*).
- **Panel layout profile sizing** (#135): select a mounting rail or cable duct and drag
  either end to change its length while the opposite end stays put.
- **Connection symbols** (#96): Auto-connect wires the branch of a T-junction that sits
  on one continuous wire, as it does on a wire split at the junction. While a connection
  symbol tool is active, Tab (*Next routing of the connection symbol to place*) cycles
  the routing or orientation of the next symbol, Rotate turns it, and the Properties
  pane shows its routings to pick from; a placed symbol is no longer selected, so these
  changes never alter it; the tools show the Properties pane again when it was closed.
  A T-junction placed where three wires meet keeps the chosen routing. Connection
  symbols follow their wires when wires or devices move, also in fast drags, sliding
  along the rail with their drop, and wires branching off a moved wire stretch with it.
- **Trackpads and touch screens** (#134): every 2D and 3D view (schematic, front,
  floor and site plan, 3D view, field plan, symbol editor) zooms with a pinch and pans
  with two fingers, both in one movement; on a touch screen the first finger no longer
  selects, moves or orbits while two are down. The horizontal mouse wheel and
  `Shift`+wheel pan sideways. *Settings › Keys and gestures › Wheel and touch* chooses what scrolling does:
  *Automatic* (trackpads pan, mouse wheels zoom, told apart on macOS), *Zooms (mouse
  wheel)* or *Pans (trackpad)*, and can invert the direction of panning by scrolling.
  The symbol editor's canvas pans too (also with the middle mouse button).
- **Settings after an update check:** checking for updates no longer collapses Settings
  into an unusable title bar. Dialogs already stuck this way recover their contents.
- **Wire jumps** (#132): wires that cross without a connection can jump over each other
  with an arc, a square bridge or a gap, besides the plain crossing of before; the
  vertical or the horizontal wire jumps. T-connections show a dot, a large dot or no
  dot (a plain T); connections of four or more wires always keep their dot. Set in
  *Connections › Wire crossings…* (Settings › Wire crossings) with a preview, saved
  with the project and in settings schemes, drawn alike on screen and in PDF, SVG and
  DXF. Command `wire_settings`.
- **Rerouting moved connections** (#132, off by default): with *Route the connections
  of moved items anew* a wire left diagonal by a move is routed again together with
  the corners after it, up to the next connection point, junction or branch: the
  way of the least weight, its length in grid steps plus 1.2 per bend and 1.5 per
  wire crossed. Labels and connection definition points come along; without a way the
  wire is squared as before.
- **Startup and the source of the project** (#129): *File › Settings › On startup*
  chooses what opens when the editor starts: the start page with the local files and
  the projects of the project server (*Show project manager*), the last project from
  where it came – a server project is opened on the project server again, asking for a
  sign-in if needed (*Reopen last project*, the default), the project list of the
  project server without the last project (*Open project server*) or always the same
  local file or server project. A project file opened from the file manager still
  opens instead. The status bar always says where the project is saved: *Local file:
  …*, *Project server: … / Project: …* (with *connection lost* while the server does
  not answer) or *Local recovery copy of server project: …* – a project restored from
  the last session or closed on the server is never shown as the shared project, and
  the tooltip of *Save* names the destination. If the project server of the start is
  not available, a dialog offers *Retry connection*, *Sign in…*, *Choose another
  project* and *Open local recovery copy*; unsaved changes of the copy are saved or
  discarded on purpose before the shared project replaces them.
- **EDZ parts without a usable macro** (#131): a part whose first function is a
  generic one (the connection points of a drive or an HMI) is placed as a black box
  with room for its connection points instead of an earth electrode. Elliptic arcs of
  EPLAN macros keep the ratio of their axes and start and end where the macro says (the
  S7-1200 CPU 6ES7212-1HG50-0XB0 had a half circle of 400 mm across the page), and
  texts keep their justification (table labels stood on their lines, right-aligned
  texts ran into their neighbours). Open polylines of EPLAN macros stay open (each edge
  of the CPU was closed back to its start), and the schematic no longer draws spikes
  where a line turns back on itself. The part selection of *Add part…* no longer grows
  to the height of the screen.
- **Wire ends in 3D:** the 3D view of the panel layout shows the end of each wire and
  cable core at its connection point: the ferrule (metal sleeve and collar in its
  DIN 46228-4 colour) where *Wire ends with ferrules* is set, otherwise the bare copper
  conductor as long as it is stripped.
- **Terminations per wire end:** each end of a wire or cable core gets its own
  termination: bare conductor, ferrule, twin ferrule, ring, fork or pin terminal, flat
  plug or flat receptacle (insulated in red, blue or yellow by the cross-section,
  uninsulated tubular cable lugs from 10 mm²). It is chosen in the properties of a
  wire (*Wire ends*) or a cable (*Cable ends*, for all cores at one device), or with
  the command `set_termination` for a connection point, a device or one wire;
  `terminations` lists them. Ends without one keep the ferrule setting of the layout.
  The 3D view draws every termination (rings round the connection point, flat plugs,
  forks, pins and insulated sleeves in their colour, each cable core with its own
  cross-section); the production wire list shows the termination and parts of both
  ends, and the wiring assistant, the machine exports, the harness data and the bill of
  materials (with the new catalog parts) take them too.
- **Twin ferrules for two wires:** a twin ferrule belongs to the two wires ending at
  one connection point. Chosen for one of them it is chosen for the other one too
  (offered only where exactly two wires end), it is shown once in 3D, counted once in
  the bill of materials, named with the other wire in the production wire list and the
  wiring assistant (which puts the two wires one after the other, to be crimped
  together) and carried by the first of them in the machine exports (new fields *Twin
  ferrule with (from)* / *(to)*). Two cross-sections get the ferrule for the larger
  one. The check *Twin ferrules* warns about one with a single wire, at a point with
  more than two wires or for two cross-sections. New layout setting *Twin ferrules where
  two wires share a connection point* (command `set_ferrules`).
- **Workspaces show their view again:** a workspace chosen in the title bar shows its
  main view (the panel layout, the workbench, …) even where the page was left in front
  of it, and the commands of the layout view (3D view, floor plan, mounting plate,
  tools, …) bring it to the front instead of changing it unseen behind the page.
- **Rotate while moving a selection:** right-click during a drag to rotate its electrical
  components 90° clockwise; `Shift`+right-click turns them counter-clockwise. The
  selection stays attached to the pointer, in both schematic editing and panel layout.
- **3D routing keeps a route apart from itself:** a cable, wire or pipe whose ends lie
  too close for its bend radius no longer runs back across or alongside its own way
  (the supply cable `=GRID-W1` of the example `building_services` crossed itself below
  the house connection box); it takes a loop that keeps its thickness from itself, its
  bends and the nozzle it comes out of, and is reported as not routable where there is
  none. Cables and pipes through one wall penetration pass it side by side instead of
  through one point. The example `building_services` has its cable entry lower in the
  wall, the water service sleeve in front of its building entry and the couplings of
  the compressed air outlets beside their units, so that every line has room for its
  bends.
- **One cable per cable gland:** a cable gland takes one cable (the free one whose
  clamping range fits, nearest to where the cable heads); a cable that finds every
  gland of its cabinet taken is not routed and reported as an error that names the
  cabinet, instead of being drawn through a gland with another cable. Cable entry
  flanges still take several cables side by side. Cable glands are drawn with a model
  of their own in the colour of their material: outside the hexagon body, neck and
  dome on the outer surface of their wall (they floated a centimetre above it), inside
  the locknut and the end of the thread, which other routes keep clear of; and the
  generic catalog gains them in brass nickel-plated (`GEN.GLAND-M16-MS` …
  `-M63-MS`), as EMC glands with a contact spring for the shield braid
  (`GEN.GLAND-M16-EMC` … `-M40-EMC`) and two LAPP SKINTOP glands (ST-M and MS-M
  20x1.5) as manufacturer parts. The example `building_services` has a gland for every
  cable, sized to it, and the conveyor (`conveyor`, `engineering_workflow`) one for its
  motor cable, which came in through the middle of the bottom.
- **Connection point designations** (#116): each designation of a selected symbol can
  be dragged on its own, put left, right, above or below its connection point or reset
  to automatic placement (Properties › *Property placement*); the placement is stored
  with the symbol and turns and mirrors with it, without changing the connection point.
  Placed automatically, a designation follows the lead of its connection point and
  moves along it, to the other side or out beside the wire to keep clear of the
  symbol's graphics, wires, nearby symbols and its other texts (the surge protective
  device's PE no longer runs into its arrow). Command `place_pin_label`.
- **Interruption points:** the name and the cross reference no longer crowd the arrow:
  horizontal points show the name above and the cross reference below the conductor,
  inside the page, vertical ones beside the arrow. Both can be put above, below, left
  or right of the arrow for
  all selected points at once, or dragged on their own without moving the symbol, and
  reset to the automatic placement; the places are saved and exported, the cross
  reference keeps its link. Command `place_interruption_texts`
  ([schematic](docs/features/schematic.md)).
- CAD drawing imports return original geometry bounds and their page origin, so
  external importers can recover drawing coordinates without changing page placement.
- **Device boxes with device connection points:** a dashed box of any size drawn on
  the schematic is a device of its own (power supply, measuring instrument, control
  module) without a library symbol; device connection points placed on its outline
  belong to its device, lead away from its edge and are numbered on. Each point is a
  separate connection (`-A1:L`, `-A1:+24V`) in the connection reports; designations,
  directions, the box of a point and the place and alignment of its designation are
  editable, resizing a box takes the points on a moved edge and their wires along, and
  moving, copying, deleting and macros take a box with its points. Commands
  `add_device_box`, `update_device_box`, `add_device_connections`,
  `update_device_connection`, `list_device_boxes`
  ([schematic](docs/features/schematic.md)).
- **Device box roles:** a device box with the tag of a device placed elsewhere can add
  connection points to it (*Extension*) or show only selected connection points of it
  on another page (*Pin view*). Wires at a view belong to the point it shows, reports
  list that connection once, and neither role counts as a second main function. Role
  on `add_device_box` and `update_device_box`, command `show_device_pins`
  ([schematic](docs/features/schematic.md)).
- **Cable cores at the cable definition line:** the stroke, core designation and cable
  tag of each core sit where a cable definition line of its cable crosses the wire, so
  they line up on wires of different lengths (30 % of the wire without a line). The core
  designation and the cable tag of a selected wire can be dragged into place; they keep
  their offset when the line moves, *Reset* in the wire properties places them
  automatically again. `update_wire` takes `core_offset` and `cable_offset`
  ([connections](docs/features/connections.md)).
- **Plot boundary:** the boundary of the plot is drawn in the site plan corner by corner
  and its corners are dragged afterwards; all buildings have to stay inside it, the check
  reports rooms, roofs and cabinets outside it and the site plan draws them red.
  Commands `plot`, `set_plot` ([panel layout](docs/features/panel-layout.md)).
- **Georeferenced reference point:** a point of the plant with its easting, northing,
  height and coordinate reference system and the direction of grid north; the site plan
  shows the coordinates under the pointer and a north arrow, `list_buildings` the
  coordinates of the buildings, IFC exports the plot's name, latitude and longitude.
  *Site › Measure* measures distance and direction between two points. Commands
  `set_reference_point`, `locate`, `measure`.
- **A level in 3D:** a level clicked in the navigator while the 3D view is shown shows
  all rooms of that level side by side at their places, with their cabinets, floor
  slabs and stairs.
- **Project properties:** the name and value fields of the custom properties use the
  width of the dialog instead of shrinking to a few characters; the dialog can be
  resized, and a long list of properties scrolls. A renamed property is applied when
  its name field loses focus (Esc keeps the old name), so the text cursor no longer
  jumps to another property while typing.
- **Wires in 3D:** a wire starts in the opening of its connection point and leaves it
  along the direction the point opens in (up or down out of the upper or lower edge of
  a device) before it comes down to the cable duct, instead of running straight back
  along the device to the mounting plate. The generated connection points of DIN rail
  devices lie in their end faces below the screws (40 % of the depth above the rail
  instead of 75 %, in front of the screws), and the generated models of DIN rail devices
  and contactors show these wire entries. NH fuse switch disconnectors on busbars are
  wired into the clamps in their terminal compartments (57.5 % of the depth, entered
  from the end faces below the screws) instead of in front of their terminal covers,
  and the strips for 185 mm busbars are drawn with their fuses one above the other and
  the connection compartment at the bottom. Devices drawn as boxes (parts without a 3D
  model) show the openings of their connection points.
- **Structure boxes:** *Insert › Structure box* draws a rectangle whose devices take other
  function (`=`) or location (`+`) identifiers than the page (also installation site and
  product); only the aspects set on the box override the page, nested boxes resolve to
  the innermost. Devices follow when their main function moves into or out of a box or
  the box is moved, resized or changed (in one undo step); aspects set on a device stay,
  and a tag that exists already is refused instead of merging two devices. Tags on the
  page omit what the box shows; the symbol properties show where each aspect comes from;
  the structure check reports overlapping boxes and devices inside a box with another
  structure. Commands `add_structure_box`,
  `update_structure_box`, `list_structure_boxes`
  ([schematic](docs/features/schematic.md#structure-identifiers-iec-81346)).
- **Tag blocks clear of neighbouring symbols:** a tag block placed automatically that
  would run into a neighbouring symbol goes on the other side of its symbol, above or
  below, whichever is clear of symbols and wires; the tag of functions of one device
  side by side in a row is shown once, at the first of them (the surge protective
  devices `-F1` of the transformer metering examples no longer overlap). Tag blocks
  placed by hand stay where they are.
- Preserve imported plot-frame artwork and live page fields as reusable frames, separate from selectable page content, including canvas, frame preview and exports.
- PLC addresses that are not byte.bit addresses, such as imported card positions like `A1.3.1`, are compared as whole texts, so different addresses are no longer reported as duplicates.
- Keep the closing window responsive while preparing recovery data, with progress for the previous autosave, project, parts database and macro library.
- Reuse Insert center symbol groups and search results while scrolling, refreshing them when definitions, parts, search text or language change.
- Keep the Insert center responsive while scrolling large libraries by drawing only visible list rows and previews and reusing unplaced-function results until the project or catalog changes.
- Add live function cross-reference fields with native page links, multiline attribute flow and a shared reference query. Authored tag fields can retain reference placement without freezing sheet names.
- Expose native symbol definition reconciliation to importers, preserving local revisions and reusing equal definitions.
- Continue new page numbering after imported alphabetic subpages such as 20a and 20.a, within each section.
- Preserve explicit cabinet rotations through front artwork, meshes, pins, wire exits and drilling; expose orientation editing through the editor and plugin commands.
- Distinguish plugin defaults from explicit false for optional boolean form fields.
- Renaming a placed cable marker follows its explicit cable reference and keeps
  ordinary devices with a shared tag independent. Unambiguous cable material-owner
  references follow renames and are cleared when the cable is removed.
- Placed wire labels read live core, cable, wire number or colour values, retain
  their layout through routing splits, joins, rotation and portable copy/paste,
  and can be edited in wire properties or the shared `update_wire` command.
- Cable properties in symbol attribute blocks and placed annotations follow the
  linked inventory entry, including custom marker captions. Placed part properties
  show the selected article consistently with attribute blocks and exports.
- Cable tag entry commits on Enter or leaving the field; empty, duplicate and
  invalid tags leave the inventory and drawing references intact. The editor and
  table command share validation, including released drawings.
- Explicit cable markers follow the current cable article through property,
  table and catalog edits, including when their displayed caption is customized.
- Cable renames keep explicitly linked drawing markers, connection definitions,
  cable definition lines and inactive options synchronized; shared ordinary
  device tags stay separate. Portable copies retain the cable association.
- Keep frame references to the previous, next and last sheet current within their section, including schemes whose numbering starts above one.
- Keep page and project property blocks live in drawing graphics, expose local sheet numbers and section page counts, and retain editable page defaults in reusable page templates. Offer page and project fields in the symbol editor's property picker.
- Advertise parallel cable-core support to external importers so a newer verification CLI cannot mask an older running editor.
- Resolve portable macro parameters in symbol graphics, pin labels and library defaults as well as placed instance data.
- Keep imported cable symbol article references current when choosing or typing a new cable part, while preserving ordinary device selections.
- Preserve explicit function article lookup when an ordinary device and a cable share an authored tag, without duplicating cable material.
- Retain distinct parallel cable cores between the same terminals in physical connections and regenerated cable reports.
- Preserve owned cable definitions, catalog parts and core assignments when copying circuits or inserting macros, with fresh consistent tags.
- Include imported project cable parts in the cable picker, preserve local catalog overrides, and expose the same available parts through the shared registry.
- Apply declared catalog cable diameters when selecting a part, return to the routing estimate when the new part has no valid diameter, and expose cable part application through the shared plugin command.
- Keep missing lengths of cable sold by metre as unknown material quantities and prices. Retain known partial totals and identify the cables that need a length through the shared project check.
- Preserve individual wire junction policies when inserting imported macros into existing drawings. Keep existing implicit contacts, trace imported physical routes, expose editable policies through the shared API and wire properties, and preserve different conductor properties during cleanup.
- Preserve device properties, material owners and literal extra quantities when inserting portable macros. Keep local counts when extending an existing device and reserve incoming tags before assigning collision replacements.
- Keep cabinet-only devices in the device and material lists independently of their extras. Count undrawn individual cabinet terminals once and keep their quantity stable when the corresponding schematic terminal is added.
- Preserve cabinet material ownership independently of mounting geometry. Exclude duplicate physical articles or whole devices from the BOM, retain editable material-only devices, and derive optional rail spacers from actual support height.
- Preserve literal additional-article quantities, including zero, without multiplying them by terminal positions. Keep primary material growth for newly drawn terminals, avoid counting physical cabinet articles twice and expose quantity modes and physical article bindings through the shared API.
- Retain explicit cabinet mounting origins and unnumbered single-part footprints without adding implicit plates, repeated terminal strips or accessory stacks. Keep open assembly routing free of invented walls and count explicit plate articles.
- Place individual terminals with their own parts and physical routing points while retaining whole-strip placement for existing projects.
- Represent open mounting assemblies and explicit mounting plates without invented enclosure geometry. Retain instance mounting datums, support vertical DIN rails, carry mounted descendants on moves and resize operations, and preserve mounting references in portable and pattern copies through the shared panel API.
- Convert every digital channel of complete PLC modules when changing the station address scheme, synchronizing linked views while retaining custom address text and signal names.
- Preserve PLC channel addresses when changing only hardware metadata. Offer explicit readdressing through the shared API and avoid inventing PROFINET ports for imported CPUs with no network data.
- Count every logical channel of complete PLC modules in part functions and reserve-function checks. Recognize analog part functions in hardware descriptions and exclude occupied module channels from the unplaced navigator even with custom addresses.
- Preserve card-relative PLC channel numbers across split electrical symbols and sheet reordering, including continued projects imported before explicit channel indices were stored.
- Link multiple PLC channel representations into one logical I/O entry, prefer electrical pins for navigation, and synchronize channel edits across views, including property edits and configuration import. Keep copies on other device tags independent.
- Edit the selected channel's address, signal name and comment in the PLC overview without overwriting its module or other channels. Keep row identity stable while addresses change and respect released pages.
- Preserve complete PLC module symbols with independent channels, physical pin mappings, editable addresses, signal names and comments. Configure and exchange their channels through the PLC table and shared API.
- Load external plugin folders from Manage plugins and remember them for later launches. Clear previous Find results after successful plugin commands.
- Clear cached Find results when opening or creating another project.
- Let wires and connection definitions be selected inside decorative symbol bounds.
- Trace conductor attributes through valid wire contacts and expose physical wire routes to plugins.
- Preserve editable conductor types in wire properties, connection tables, API and reports.
- Add editable, flowing symbol attribute blocks that resolve current function and part properties in drawings and exports, with library defaults for new placements.
- Select an assigned part independently for each device function, retain the selection when earlier parts are removed, and report removed selected parts. Expose live function manufacturers, selection text and batch attribute inspection to plugins.
- Keep explicitly placed function text linked to editable instance data, retain user-symbol function text defaults on placement, and avoid a duplicate automatic annotation.
- Preserve locally displayed product designation levels on imported symbols, and update them when the device is renamed. The symbol editor and plugins can choose the displayed level count.
- Keep directional imported ports and explicit wire junctions from shorting circuits at side crossings or attaching wires to intermediate device ports. Preserve authored wire endpoints and internal jumper rails, and use port directions when adding new automatic connections.
- Preserve physical wire targets through imported junction paths and drawn branches, and keep internal component bridges out of manufacturing connections. Junction paths remain editable in the symbol editor and through plugins; `list_connections` exposes the resulting pin-to-pin wiring.
- Let imported conductors retain separately placed annotations while keeping their editable wire and cable properties.
- Preserve editable fluid port functions on user symbols independently of their connection point numbers.
- Keep scoped interruption points electrically separate while preserving their displayed names and scoped cross references.
- Connect intermediate terminal attachments along continuous jumper rails, and expose their net membership to plugins.
- Keep decorative imported artwork and plot frames from blocking automatic connections and wire routing.
- Preserve device assignments and catalog parts in portable macros, and render their bundled symbol definitions in previews before insertion.
- Preserve transparent and palette PNG images in PDF output, and support source plot frames and component-name fields on imported pages.
- Keep custom symbol definitions with portable native macros, preserve local edits on insertion, and distinguish internal jumper attachments from physical terminals.
- Expose macro insertion and native net membership through plugins, and accept large CLI parameter objects from JSON files.
- Let imported parts select project symbol definitions across editor, CLI and MCP placement, and retain vendor source records with projects.
- Preserve embedded bitmaps in imported symbol libraries, including rotated and mirrored instances on the canvas and in SVG and PDF output.
- Preserve the connectivity domain of imported fluid and process symbols so their ports stay distinct from electrical connections.
- Keep imported property text angles and pin designation fields editable and linked to their placed symbol.
- Support imported secondary device functions and local junction paths without adding spurious main functions or device endpoints.
- **Accessories from macros:** a macro can list in `device_part_additions` the literal
  accessory articles of its devices to add when it extends an existing device; the other
  articles and the local quantities of that device stay as they are.
- **Reusing failed route searches:** with the routing rule `reuse_failed_searches` (off by
  default), a search that found no route is not repeated when later routes only fill the
  channels.

## [0.1.1] - 2026-11-08

- **PV arrays on roofs:** rows of solar modules on every roof shape, parallel to a slope
  on rails and roof hooks or on a flat roof tilted or east-west on ballasted mounting
  bases. The mounting material (rails, connectors, roof hooks, end and middle clamps,
  mounting bases, ballast, wind deflectors) follows from the modules and goes into the
  bill of materials with them; it comes from a mounting system of the parts database
  or from generic parts. New shipped catalogs `longi` and `jinko` with PV modules; the
  check reports arrays across a ridge or off the roof, over roof windows or each other.
  Commands `add_pv_array`, `set_pv_array` ([panel layout](docs/features/panel-layout.md)).
- **PV strings:** the modules of a PV array in series and in parallel as strings on the
  MPP trackers of inverters and charge controllers, with their highest, mean and lowest
  voltage, currents and power at the design cell temperatures; the report *PV strings*
  lists them, the check reports strings above the input voltage of their inverter or the
  system voltage of their modules, outside the MPP range, beyond the trackers or their
  currents. Commands `add_pv_string`, `set_pv_string`, `pv_strings`
  ([panel layout](docs/features/panel-layout.md)).
- **Doors and windows open either way or slide:** hinges at the left or right, opening
  into or out of the room, or a sliding leaf; drawn so in the floor plan and the wall
  view, the check keeps the way of sliding doors free. Command `set_wall_opening`,
  `opens` for `add_wall_opening`.
- **Site in the navigator:** the site at the root above the buildings shows the site
  plan of all buildings or the whole plant in 3D; a click on a room keeps the 3D view or
  shows its floor plan; new buildings and levels from the context menus.
- **Flush-mounted cables, wires and tubes in rooms:** each line is laid surface-mounted,
  flush-mounted in the walls or in the floor (a project default in the routing rules,
  set per line in its properties or with `set_laying`). Flush-mounted lines run in slots
  of a configurable depth along the installation zones, preset to those of DIN 18015-3
  and editable (`installation_zones`), or down into the floor and along its zone.
  *Show › Installation zones* shows the zones see-through, *Show › Open walls and
  floors* sees through walls and floor slabs to the lines in them
  ([panel layout](docs/features/panel-layout.md)).
- **Stairs and roofs of buildings:** stairs from level to level, straight, turned once
  or twice at quarter landings, with a half landing or spiral, their steps from the
  difference in height; flat, shed, gable, hip and pyramid roofs with roof windows. A
  roof lower than the ceilings below it slopes them, also on several levels: rooms get
  different heights at different places, their walls end under the slope, and the
  check reports cabinets and wall items above it. *Show › Whole building* shows a
  building in 3D with its floor slabs, stairs and roofs. Commands `add_stair`,
  `set_stair`, `add_roof`, `set_roof`, `add_roof_window`, `set_roof_window`
  ([panel layout](docs/features/panel-layout.md)).
- **Outlets, switches and heating circuit manifolds in rooms:** *Insert › Outlets,
  switches, heating* places socket outlets, data and antenna outlets, switches, push
  buttons and room thermostats at their mounting heights, heating circuit manifolds
  (2 - 12 circuits) and single-room control boxes; generic parts and the new shipped
  catalogs `gira` and `cosmo`, more KNX push buttons in `mdt`. Example 16
  (`office_building`) shows them with a stair and a roof.
- **Rooms onto levels in the navigator:** in *Enclosures and rooms* rooms are dragged
  onto a level of a building to stand on it; a selected level takes the rooms made with
  *New room*, and the context menu of a level offers *New room on this level*
  ([panel layout](docs/features/panel-layout.md)).
- **Updates in the editor:** when it starts, the editor looks for a new release on
  GitHub in the background, downloads it, checks it against `SHA256SUMS` and installs
  it: the Windows setup runs silently when the editor is closed (*Restart and update*
  in the status bar starts it again afterwards), an AppImage and the macOS apps are
  replaced at once; packages of a distribution are only told of the new version.
  Without a connection nothing waits. *File › Help › Check for updates* looks at any
  time; *Settings › Updates* and `OPENECRAFT_NO_UPDATE_CHECK` switch the check at start
  off ([installation](docs/installation.md#updates)).
- **Docker images of the servers:** the parts server and the project server are
  published as `ghcr.io/nilres/openecraft-parts-server` and
  `ghcr.io/nilres/openecraft-project-server` with every release (`<version>`, `latest`)
  and every push to master (`edge`); `installer/docker/compose.yaml` starts both
  ([installation](docs/installation.md)).
- **Directed T-junctions (target tracing):** *Insert › Connections › T-junction*
  places a junction where three wires meet that names the device the two wires of the
  connection start from and the order of their targets, with four directions and four
  variants each as in the connection symbols of EPLAN; the connection list, diagrams,
  panel wiring and harnesses follow it, connections without one keep the schematic
  order. The junction can be drawn as a dot without losing its routing, turns and
  mirrors with the drawing, is kept in the project file and the undo history, and is
  checked against its wires (*Connection symbols* check). Commands `add_t_junction`,
  `update_connection_symbol` and `list_connection_symbols` for the command line and the
  MCP server ([#96](https://github.com/nilres/OpenECraft/issues/96)).
- **Corners for automatic wiring:** *Insert › Connections › Corner* places a connection
  symbol with two arms at a right angle; with *Auto-connect* on, connection points that
  face the free arms of a corner or a T-junction are wired to it when the symbol or the
  device is placed or moved, so a corner at the meeting point of two connections wires
  both of them in. Command `add_corner` (with `autoconnect`), and `autoconnect` takes
  connection symbols too ([#96](https://github.com/nilres/OpenECraft/issues/96)).
- **Directed crossings and bridges:** *Insert › Connections › Crossing* connects the two
  wires crossing at its point (unconnected without one) and leads each end of its
  vertical or horizontal line straight on first and across second, in two variants;
  *Bridge* leads a connection from one side to the three others, the opposite side
  first. Both follow the connection symbols of EPLAN, can be drawn as a dot and keep
  their routing, and the check reports a connection its symbols wire in a loop. Commands
  `add_crossing` and `add_bridge` ([#96](https://github.com/nilres/OpenECraft/issues/96)).
- **Editor:** wires attached to moved items stay square: they slide along their rails,
  or get a jog where they cannot. Connection definition points and cable definition
  lines stay on their wires.
- **3D routing in cabinets without cable ducts:** their wires are no longer laid
  along the mounting plate (through the devices and each other) but routed in 3D from
  connection point to connection point, like the wires of a room: clear of everything
  by half their thickness, bent with their radius only, each on a way of its own. A
  wire that finds no such way is reported as an error instead of being drawn.
- **3D routing:** a route leaves a connection point that lies inside the box of its
  device straight through that box, never through another device to the room behind
  it; its last bend may lie where the straight way into
  its end begins; the straight way out of every connection point and cable entry stays
  free until its own route is laid; a cable between two cabinets that stand in no
  common room is routed to a cable entry in each of them; every cable takes an entry of
  its own; in the 3D view a cable passing from one cable duct into the next keeps under
  the cover of the first.
- **Bend radius in the 3D view:** ways laid side by side change lanes on a slanting
  piece of a stretch instead of a step at the corner (which was rounded with a radius
  of a millimetre or two); a route is drawn straight out of its connection points, its
  first corners moved onto that line, instead of with a kink onto the routing grid; a
  jog shorter than the bends of its corners is an S-curve of the bend radius also where
  the stretches before and after it lean; bends are drawn as fine arcs, so that ways
  round one corner are not pushed apart where only their drawn arcs met; a cable ends
  on its bend where its cores part right behind a corner.
- **3D routing, crossings:** routes that come together lie side by side, a route no
  longer runs across another one (only on its own way out of a connection point, or
  where it comes up to the device the other one ends at, and there it goes round the
  other one too where that costs little); the way out of a connection point is shared
  only by a route out of a point right beside it; of the wires of a cabinet as thick
  as each other the shortest is routed first, so that between two devices the inner
  conductors lie nearest to them and the outer ones go round them. Two wires that
  still cross right at a device are lifted over each other more sharply than their
  radius allows.
- **Cable entry flanges:** the cables through one flange go through its membrane side
  by side, each at a place of its own (the cable's thickness and a centimetre apart,
  the free place nearest to where the cable heads) instead of all through its middle;
  the cores of a cable part within the box of their ends, so that a core no longer
  swings out past its terminal into the bars it sits on.
- **Busbar holders in the 3D view:** drawn at the drilling positions of the plate (a
  holder 25 mm from each end and every 250 mm) instead of every 400 mm, and moved
  beside the devices that sit in the bars (current transformers the bars pass through)
  instead of through them. The bars, their holders and the boxes of busbar terminals
  and strip elements without a model were wound inside out: the view showed their
  far faces, which flickered against the holders behind the bars and the plate.
- **Messages of the 3D routing:** a message about a cable, hose or wire (not
  routable, bends too tight, frozen route lost, hose too short) points at a connection
  point of it: a double click in the messages pane jumps to the schematic. The 3D
  view marks a cable, tube or wire that could not be routed (and so is not drawn)
  with a red note at each of its ends, with the reason.
- **Busbar terminals in the 3D routing:** each terminal of a strip across the bars is
  a solid of its own: a wire to one of them goes round the others instead of through
  them (a cable whose cores end at several of them comes up through those). Terminals
  closer than 30 mm along the bars are entered from the front: their points facing a
  neighbour leave to the front, as a wire has no way out between them.
- **Cores at busbar terminals:** a cable ends clear of the device its cores go to,
  and the cores to terminals one above the other on the bars pass the lower terminals
  in front of them instead of through them. In example 13 the supply cable comes to
  its busbar terminals from below, through a gland in line with them, instead of
  looping round the field to come down onto them.
- **3D routing, ends:** a route comes into an end against the direction it leaves it
  in also where the way out is a single cell (it could run past the connection point
  and back into it); where the way straight out of an end is barred and the route
  starts from the cell beside it, the way out must be long enough for an S-bend of the
  bend radius onto that line; cable glands of the examples lie in line with the
  connection points they serve.
- **Busbar systems:** the systems of bayed enclosures that meet at their common side
  are one system (devices on it are connected by its bars in either enclosure); a
  section shorter than the system is wide lies along its bars; the connection points
  of repeated accessories (a current transformer behind each pole of a strip) are told
  apart by their number (`2S1`).
- **Parts:** current transformer sets with their connection points (primaries through
  from the bottom to the top, secondaries on a terminal block), the leads of the
  transformers behind NH strips.
- **Examples 13 and 14** rebuilt so that every conductor can be laid: power flows
  through the fields from one device into the next, busbar cross-sections run over
  bars (transformer sets in the busbars, the distribution busbar through both cabinets,
  coupling switches fed from busbar terminals), taps to small devices have their own
  cross-sections; the string fuses of the generator junction box of example 11 stand
  above their terminals.
- **Buildings:** buildings with levels and shafts in the plant; rooms stand on the
  levels and move with their building, shafts and links between buildings (cable
  trench, conduit, cable bridge between building entries) carry routes from room to
  room; devices go on the outside of the walls and on the roof; a Buildings pane with
  a site plan, the plugin `buildings` with its commands, a check and example 15.
- **Servers:** a very long project or manufacturer name no longer overflows the stack
  of the access check (wildcards of grants and report blocks are matched without
  recursion), and failed sign-ins with an empty user name are no longer counted twice
  against the client. Two sign-ins of one user at the same time on the parts server
  both keep their session, and a sign-in no longer brings back an account deleted or a
  password changed meanwhile. Replies to review comments on the project server keep
  the name of their author only while unchanged, so nobody writes under another name
  by putting a reply before theirs.
- **MCP server:** the project files of `batch_project_properties` (`files`) and the
  macro libraries of `generate_pages`, `update_macro_boxes` and
  `generate_preplanning_pages` (`macros`) must lie in `OPENECRAFT_MCP_ROOT` like all
  other files; folder ids of the vault tools are no longer taken for paths.
- **Parts server:** importing parts that exist already (CSV, BMEcat, EPLAN XML) keeps
  their data sheets, pictures and other files instead of removing them.
- **Project archives:** documents and images of the same name are numbered inside
  the `files` folder (`files/2 …`) instead of in a folder `2 files` of their own.
- Use the DIN-rail clip position from imported mounting data when placing cabinet devices. Matching Beckhoff terminal housings and the EK1100 use the documented 63.8 mm rail datum.
- Snap cabinet devices flush to a nearby neighbor on the mounting plate while placing or moving a single module. The placement preview shows the snapped position.
- Show imported EPLAN artwork on cabinet fronts. An assigned front view takes priority, followed by a mounting representation and then a fitted overview illustration.
- Place successive imported PLC channels from a single card entry in the Insert center; when a card fills up, placement continues on a new device.
- Link PLC channels placed from the symbol library to their uniquely matching catalog article, so the physical card appears once in the cabinet's devices-to-place list. Opening an existing project or reimporting the article also recovers unassigned cards.
- Import Beckhoff analog signal and reference terminals as one PLC channel with a symbolic name such as U1, keeping both wire endpoints and the source data type.
- Import single-channel EPLAN digital I/O representations as native PLC points with editable addresses, physical terminal designations, and one parts-list entry per card.
- Reuse unchanged symbol drawings during part dragging and schematic rendering, including large imported EPLAN libraries.
- Import embedded 2D graphics from EPLAN window macros into the project symbol library. EDZ parts carry their converted variants and per-variant diagnostics through the parts server.
- Import additional SPECIAL contact forms and verified reciprocal potential transfers. Report unresolved source objects and their terminal designations per representation. Explicit reimport preserves placed wire endpoints and instance pin labels when compatible contacts are added.

## [0.1.0] - 2026-11-04

The first release: an electrical CAE editor for Windows, Linux, macOS and the browser,
with a command line, an MCP server, a parts server and a project server.

- **Schematics:** device-oriented pages with live cross references and contact images,
  structure identifiers, page sections, macros with variants and a configurator;
  potentials, cables with cores and automatic wire, device and page numbering.
- **Symbols:** about 330 IEC 60617 symbols, NFPA / JIC, GB, GOST and JIS sets, fluid
  power (ISO 1219), P&ID, installation plans and single-line; a symbol editor.
- **Terminals, plugs, PLC:** multi-level terminals with accessories, plugs, PLC tag
  tables for TIA Portal, Studio 5000, TwinCAT, CODESYS and more, marker export.
- **Connectors:** the plug window shows the pin-out of a plug on the mating faces of
  both sides, coloured by the wires and cable cores at the pins (also as SVG export);
  connector parts for M5, M8, M12 (signal, fieldbus, Ethernet and power codings),
  M16, M23, M40, 7/8", GX aviation connectors, valve connectors, D-sub, DIN 41612,
  IDC, wire-to-board housings, pluggable terminal blocks, RJ11 / RJ12 / RJ45, BNC,
  heavy duty inserts, sealed connectors for mobile machines, CEE, appliance couplers,
  mains, installation, PV and battery connectors; pin layouts with inner rings,
  column numbering and free pin positions; ribbon and flat cables with a check of the
  cores on IDC connectors; example project 12 shows them.
- **Reports and checks:** live report pages, graphical terminal, cable and plug
  diagrams, drawn forms, a project check with message management and a check for
  open wire ends.
- **Editor:** an EPLAN-style ribbon that folds groups into menus when space is short,
  dockable panes per workspace with standard workspaces to return to their default
  arrangement, an Insert center, a properties pane, key tips,
  command search; unsaved changes are kept and asked for on every way out; released
  and locked pages are read only but selectable; crossing selection, zoom commands,
  contextual help (F1) and rebindable keys for every page action; pages and sections
  are dragged in the Pages navigator with a drop marker and the resulting name shown.
- **Panel layout:** devices at real size in 2D and 3D, virtual wiring with duct fill,
  drilling and NC data, enclosure climate, line-ups, rooms and 3D routing; wiring and
  mounting assistants for the workshop. In a room's floor plan cabinets turn in place,
  cabinets in a bad place are drawn in the warning colour with the reason on hover,
  inner walls end on the room walls, and the layout checks are shown below the view;
  rooms and enclosures with content are deleted only after a question. Opening a project
  analyses it in the background with a window showing the step and the route it is
  at; the 3D routing searches several times faster and is kept while an edit changes
  none of its routes; after an edit that does, it is searched in the background (the
  status bar shows it, the 3D view keeps the earlier routes until then), so editing
  a project with rooms no longer stalls the editor for seconds. Exports, reading 3D
  model and parts files (STEP, IGES, Parasolid, EDZ, …) and the autosave run on another
  thread too; the status bar shows what is running. Pipes and cables in a room keep to
  its walls and ceiling instead of crossing it, and their bends keep the bend radius
  apart. The 3D view is drawn by the graphics card (OpenGL 3 / WebGL 2, with a depth
  buffer and anti-aliasing; Settings › Appearance switches it off), and drawn by the
  processor it keeps what it shows between frames: large rooms turn smoothly. Moving in the
  3D view: the wheel zooms at the pointer and walks on into a room, Shift+drag pans as the
  right button does, a double-click turns the camera to what was clicked and closes in,
  W A S D / the arrow keys and Q E move through it (Shift: faster), and a bar in the view
  has the standard views (front, left, right, rear, top, isometric) and *Fit* (`Home`). Devices without a 3D
  model of their own get a detailed, coloured one by what they are (pumps, vessels,
  valves, heat pumps, inverters, rack batteries, …); devices of the bundled catalogs
  (Victron, Pylontech, Hager, DEHN, Beckhoff, Phoenix Contact, Siemens) are drawn after
  their product photos and wired to their real terminals: the Pylontech batteries
  to the power terminals and ports on their front, the Victron devices from below,
  the Cerbo GX at its row of connectors, Beckhoff terminals at their spring contacts,
  surge arresters with the earth at the bottom, 19-inch devices at the rear; DIN rail
  models have a screw at every connection point; terminal blocks are drawn slice by
  slice with their stepped profile, wire entries, pushers or screws and marker fields
  (generic terminals, end covers and end brackets sized after Phoenix Contact PT, PTPOWER,
  D-ST, D-PT and CLIPFIX), between end plates and end brackets at both ends of every strip, and cable ducts with slotted walls and their
  cover; cables in the 3D routing end at the
  connection points their cores land on and part into their cores there; routes leave the devices they end at
  instead of running through them; the routes of a class are searched on several threads
  at once (with the same result), a selected cable or tube shows its properties like a
  wire with its cores and the connection points they join (picked in the 3D view and on the plate); a cabinet opened from its room is fitted into the view. The 3D view hides the
  walls in front of the camera or the
  ceiling on request; the opacity of the walls is a setting. Wires are drawn in their
  colours and, like cables and tubes, in their real thickness as round tubes bent round
  their corners with their bend radius, from the plate up to their
  connection points; cable cores are drawn with their cable. Routes keep half their
  thickness from what is around them and turn where their bends have room, cables keep
  out of cable ducts too small for them; View › Open cable ducts leaves out the covers
  of the ducts. Wires, cables and tubes that run together lie side by side, each on a lane of its own
  (in a cable duct packed in rows from its base, never over its cover), and where wires and cables pass
  through the wall of a duct its fingers are left out; where they would still run inside or through each
  other they are pushed apart, one over the other where they cross, inside the walls of their cabinet and
  out of its devices. Wires on one terminal or on terminals closer than they are thick leave them
  straight, side by side, instead of hooking round each other where they come out of a duct. The 3D
  view lays them out on another thread, several times faster, with a progress box while it does (it
  shows them as routed until then). Cables and tubes keep apart from each other in free air already when they are
  routed. A cable duct too small for its wires to lie side by side is an error of the project check.
  The fill level of a cable duct counts the cables and tubes routed through it as well as its wires,
  against the cross section inside the duct, also for the ducts on the walls, ceiling and floor of a
  room; cables and tubes keep out of the stretches of a duct they would fill above the limit.
  A cable ends a little before the device and its cores part from there in smooth curves, each coming
  into its connection point from the side its wires leave it; cables and wires run on through the cable
  glands, wall penetrations and cable passages between cabinets and rooms in one piece, bent round
  there; pipes and hoses end at the nozzles of the devices' models (suction and pressure nozzle of a
  pump, the nozzles of a vessel, both ends of a valve), coming straight out of them; a valve, meter or
  check valve in a pipe is taken as mounted with its inlet towards the pipe that feeds it. Cables
  through one gland pass it side by side; the cores of a cable are as thick as its diameter tells and
  part from their places round its axis. Wires in a cabinet without cable ducts leave their devices
  in the direction of their connection points and run round the rows of devices instead of behind or
  through them; wires leave their own devices over them, not through them. Wires, cables and pipes
  laid side by side are pushed at most a few times their thickness from their routes.
  The 3D routing measures the room around a route from the devices, walls, mounting
  plate, door and room walls themselves (thin busbars and rails between the cells of its
  grid included), so cables and pipes keep half their thickness from all of them, and
  from each other, everywhere: a route that cannot is not routed, and the project check
  reports it as an error that says to move its ends or make room for it. A route leaves
  its device, cable gland, nozzle or wall penetration straight on for its bend radius,
  runs two radii between two bends (the arcs of both fit between), turns only where its
  arc keeps clear of everything too, changes lanes with an S-bend (checked and drawn as
  one), and near its ends converges with the routes to the same end; the thickest cables
  of a class are routed first. In a cabinet a cable enters and leaves a cable duct through
  the slots of its walls, never through its base or its cover, lies in a duct over the rim
  of its walls and under its cover, and keeps half its thickness off the ducts it runs
  along outside them; in a 19-inch rack cables run along the space beside the mounting
  rails and leave it for their devices; in a room, running through the open space costs
  the more the farther from its surfaces, so cables and pipes keep close to the ceiling
  and the walls. The 3D view holds wires and cables in that band of a duct where they
  cross its walls (and leaves out the fingers they pass), cuts a duct's walls where
  another duct joins it, and brings a wire down before the next duct instead of into it
  through its cover, down beside the hinge of the door before the duct along the plate's
  edge, and straight through a cable passage for its bend radius on both sides. A cable
  takes the nearest cable gland whose clamping range fits it and that no other cable
  took, the thickest cables first, and a route whose way into its end runs beside it
  changes lanes into it with an S-bend. A connection takes the cross-section of a wire
  drawn with one at its connection point (a tap off a busbar) rather than the busbar's.
  Every wire, cable and tube has a least bend radius, a multiple of its thickness from
  the routing rules (wires and cables four times it, as laid fixed; hoses five times it
  or their own; pipes one and a half times it, a long-radius elbow), shown in the route
  and wire properties: the 3D view bends every corner with it, and corners too close for
  separate arcs as one smooth curve no tighter than it where the stretches around
  allow; wires through one cable passage pass it side by side, and two wires on one
  terminal leave it side by side. The wires of a room are routed in 3D between the
  devices on its walls (a room has no mounting plate to route them along); wires routed
  in 3D keep apart from the cables and from each other like cables do, outside the ducts
  and routing paths; cables and tubes are routed before the wires of a class; and a
  route comes up to another near its end only where that route is near one of its ends
  too (cables converging on one gland or terminal), not across its run. The 3D view
  keeps the wires and cables out of the walls, bases and covers of the cable ducts
  (crossing the walls where they are held above the rim), lays the cores of a cable
  where they part as they are and the rest clear of them, joins the legs of a route at
  a cable gland with the corner before it in line instead of a slanted run, and lets
  the cables of a rack run behind its 19-inch panels. A test of the editor checks that
  nothing drawn in the 3D views of the example projects clips anything: other wires,
  cables and pipes (beyond the overlap the layout leaves where they are packed: a
  millimetre and a half between wires, two and a half millimetres where a cable or pipe
  is involved), the ducts with their covers, the devices, the walls, plates and doors of
  the cabinets and the walls, floors and ceilings of the rooms. In the building example
  the incoming terminals of the main distribution feed the busbar they are mounted on,
  its feeder ducts are deeper, and the shunt sits between the first two Lynx
  distributors on the technical room's wall. A device standing on the floor of a room
  without connection points of its own is connected on top, where its terminal box is.
  Devices mounted on a busbar system are connected by its bars instead of wires. The title bar can show
  the frame time and the frames per second (Settings › Appearance). A placed device is shown in the
  panel layout or the 3D view from its context menu in the schematic. Pumps, tanks
  and other parts marked for floor mounting stand on the floor of a room; a pump or
  compressor without its own motor names its motor (property "Driven by") and is drawn
  coupled to it: through a shaft coupling (or a gear unit) in line, through V-belts (or a
  gear case) side by side, the motor turned towards it and raised on a riser. Pipe runs
  go on its walls, ceiling and floor, and hoses, pipes and cables are routed in 3D
  through the room and from its cabinets through their cable glands. Wall
  penetrations join neighbouring rooms: routes run from room to room through them
  (also through the rooms between), and the floor plan shows the rooms around the one
  shown, opened with a double-click. **19-inch racks** (42 U in 2000 mm) have mounting
  rails instead of a plate; switches, patch panels, servers, UPS and blank panels snap
  onto whole rack units, with a rack elevation report and the commands `add_rack`,
  `mount_in_rack` and `list_racks`. **Building entries** in outer walls bring the
  supply cable and the water main into the building: cables and pipes to devices
  outside the building are routed to them. Of several wall penetrations into the same
  room a route takes the nearest; cables and pipes ending at the same device (a heat
  pump) may meet there, also when the device is in a cabinet standing in the room:
  the cable comes in through the building entry and on through the cabinet's gland.
  Cabinets hanging on a wall are entered through the glands in their bottom too: a
  shaft below each gland, open to the front, stays free for the routes. A new enclosure system for **house connection
  boxes** (glass-fibre reinforced polyester with a hinged cover); in the building
  example the house connection box is such an enclosure above the cable entry, with
  the NH fuse base of the utility (fed from below) and the PEN terminal block inside,
  and a main earthing busbar beside it joins the PE busbar of the main distribution
  (main bonding conductor) and the foundation earth electrode, whose stainless steel
  lug comes out of the wall below it; the earth electrode is a new symbol.
- **Engineering:** conductor sizing (`size_wires` gives the wires behind protective
  devices the cross-section they need; fuse switch disconnectors protect at the rating
  of their fuse links), short circuit and selectivity, load calculation,
  EMC, ISO 13849-1 safety functions; wire harnesses with KBL (their wires stay assigned when pages or symbols move), fluid
  power, pre-planning. Fluid power and P&ID symbols for air receivers, dryers,
  lubricators, quick couplings, heat pumps and buffer tanks, the media hot water and
  heating water; symbols for energy meters, PV generators, hybrid inverters, inverter /
  chargers, valve actuators and motor-operated valves. A device drawn pole by pole (fuse
  holders, surge arresters, fuse blocks) may have as many main functions as its parts
  provide. Symbols for the motor operator of a circuit breaker and the voltage and
  frequency relay of a grid and system protection (VDE-AR-N 4105). The voltage drop of
  a cable takes the rated current of the part providing the function it feeds (the
  motor operator, not the breaker it sits on). A fuse switch disconnector with solid
  links isolates only: no protection, no selectivity. Cable entry flanges are ways in
  for the 3D routing like cable glands. The check `busbars` finds busbar systems whose
  devices join more conductors than they have bars (a short circuit); the 3D view and
  the 3D exports draw each bar of a busbar system on its own, at the part's centre
  distance, on holders reaching just across the bars (their own solids in the 3D
  exports). A busbar terminal strip across the bars puts each terminal on its own bar.
- **Revisions and review:** released pages, approval workflow, baselines with compare
  and merge, comments and redlining.
- **Parts:** a parts database with mounting data and 3D models (STEP, IGES, Parasolid,
  JT, IFC), BMEcat, EPLAN XML and EDZ import; a parts server with a data portal that
  shows the 2D front view and the 3D model of a part; the example parts, mounting
  material included, come with both; the manufacturer catalogs of the parts server
  (ABB, Beckhoff, DEHN, Hager with NH fuse switch disconnectors and energy meters,
  MDT, Phoenix Contact, Pylontech, Siemens, Victron, Weidmüller) also feed the example
  projects. Parts are dragged from parts management or the
  data portal onto a schematic page, imported into the parts database on the way when
  needed, and placed as a device with the part. Accessories that only work with other
  parts (auxiliary and signal contacts, contact blocks) know the parts they fit from
  either side, so one accessory serves many parts (the Hager CZ001 signal contact fits
  the residual current devices CDA440D and CCA216D): the data portal and the parts
  server show both directions, the device's Parts tab, the command line and the MCP
  server offer the accessories that fit its parts, the project check reports an
  accessory without such a part, and the panel layout and the 3D view mount them
  beside or in front of their part with their own terminals. CSV, BMEcat and EPLAN XML
  carry them; the building services example signals a tripped residual current
  device through its CZ001. An accessory can also be a base the part stands on (the
  univers N component module under an NH fuse switch disconnector: the device gets
  its footprint and depth) or be built into the part (the undervoltage release and
  the auxiliary switch of a circuit breaker: their terminals are on the breaker, and
  their coils count as functions of the accessory, not as a second breaker). An
  enclosure part delivered with its plinth (`Plinth: 200`) gets it without a plinth
  part of its own. The Hager catalog adds the parts of a transformer-rated metering
  with PV: the univers cabinet FR25S2 with lifting eyes, component modules for the
  connection point zone, NH1 switches and transformers, LT153, HA354, SPA811Z, L73M,
  NBN116, MCN306, the h3+ breaker HNT161GR with motor operator, undervoltage release
  and auxiliary switch, the NA protection relay EU400, HTG911H, EZM100 and the meter
  cabinet FP62ZG2; example project 13 builds the distribution cabinet of an apartment
  building with them. Several of one base part lie side by side along the part (the
  current transformers clipped in behind the poles of an NH fuse switch disconnector
  strip). The Hager catalog adds the LVSG strips NH00 - NH3 for 185 mm busbar systems
  with the LVZW150 transformers and LVZVA-V aluminium terminals, the busbar terminal
  KS30C for Al cables, h3+ P630 HNW401DR with motor operator HXW042H, the residual
  current circuit breaker CDB640E (type B), the cabinet FR24H2 and the cable entry
  flange FZ402; new catalogs `janitza` (UMG 604-PRO) and `loxone` (energy meter for
  1 / 5 A transformers, Tree); example project 14 builds the main distribution of an
  industrial plant with them.
- **Data exchange:** PDF, DXF / DWG, SVG; the panel as glTF, STEP, IGES, IFC, JT and
  Parasolid; ERP / PDM / PLM connectors and Autodesk Vault.
- **Teams and automation:** a project server with page locks, roles and Active
  Directory / LDAP sign-in; a command line, an MCP server for AI agents and plugins.
- **Security:** the servers check the token before they read a request's body, send
  security headers with every answer, end sessions 30 days after the sign-in (sessions
  of earlier versions end at once), count failed sign-ins per name and client address
  so that nobody locks others out, and do not tell which user names exist. The data
  portal page runs only its own script: files that can run scripts (SVG, XML) are
  downloaded instead of shown and only web addresses become datasheet links. A
  manufacturer user can no longer put parts into the catalog of another manufacturer.
  Importing XML nested thousands of levels deep no longer crashes the parts server or
  the editor, and archives unpacking to more than 1 GB are refused. On a project
  server without token and accounts only its own machine creates users; reviewers
  approve and comment in their own name only; managers of a project cannot lift the
  denials of the administrators; anonymous callers cannot work under the name of an
  account. Links of texts are opened and exported only for web and e-mail addresses.
  The Vault and EPLAN clients send their token to their own server only, the MCP server
  keeps its files in one folder (`OPENECRAFT_MCP_ROOT`) and plugin programs are
  stopped after 5 minutes without answer.
- **Languages:** English, German, French, Spanish and 16 more.
- **Packages:** Windows setup, deb, rpm, AppImage, Flatpak, snap, tar.gz, macOS disk
  image and the web version. Every package, the web version included, carries the
  license texts of OpenECraft and of the libraries and fonts it contains
  (`THIRD-PARTY-LICENSES.html`); release files come with `SHA256SUMS`. The EPLAN Data
  Portal is read with the personal access token of the EPLAN account only.
