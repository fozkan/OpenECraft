# Parts management

The parts database shared by all projects (EPLAN style): commercial, technical and
mounting data, function templates, connection points, 2D / 3D graphics and the import of
manufacturer data. Parts are shared between installations through the
[parts server](../parts-server.md).

## Parts database

A global **parts database** shared by all projects (product top group / group /
subgroup tree, filter), with general, commercial (price, price unit, packaging, quantity
unit), technical, mounting (dimensions, weight) data, accessories and a **function
template** per part (e.g. coil A1/A2, main contacts, 13/14 NO). The database is kept
in a **parts folder**: a file for each part, its picture and 3D model beside it (the
folder `parts/default/` of the app's data on the desktop, a folder of the private file
system in the browser). A part number is kept exactly as given, including a `/` that
manufacturer numbers often have (`TB.LNPG/M63`, `WAGO.750-306/000-005`,
`PXC.0825670`, `PXC.0825670:/`, `FES.5111184`, `HAR.09140060313`, `RIT.3584000`,
`SLZ.10.01.29.00396`, `PXC.SAC-4P-M12MS-M8FS SH BK/.../.`). The file of the part writes
`/`, `\` and a leading or trailing `.` as `%2F`, `%5C` and `%2E`
(`parts/TB/LNPG%2FM63.json`); readers take the number from the file, never from its
name. A number must not be empty or dots alone, hold a control character, or start or end with
blanks. When the manufacturer has a known code
(`PXC` for Phoenix Contact, `WAGO`, `SE` for Schneider Electric), the number starts with
that code. The order number and the type number are both required: the number is that
prefix, a dot and the order number. Every manufacturer has a unique order number, the
ordering code, so the part number is always that prefix, a dot and the order number.
Some manufacturers, such as Phoenix Contact, WAGO and Balluff, also provide a separate
type number, the descriptive product designation, which often encodes product
characteristics and can become very long, though not always. When a manufacturer has
only one identifier, the type number duplicates the order number. Labels,
bill-of-materials totals, series and trip-curve parsing, and IFC and EPLAN exports may
use the order number, the type number, or both, so it is safer to duplicate the value
into both fields rather than leave `type_number` empty. Leaving `type_number` empty
can also look like missing or unknown data, whereas duplicating `order_number` makes
it clear that the manufacturer has no separate type number. The quality gate of the
shared catalogs refuses a part that does not follow this.
Parts of one's own may stay incomplete; the gate then warns and the part can still be
entered and saved. The parts manager shows those warnings while the part is edited. *Settings › Parts database* lists the parts folders: one is
active, another (a git checkout, a share) can be added and switched to. *Reset parts
database…* starts a new empty folder and keeps the one before. The first start of a
version with parts folders moves the database an earlier version kept there. Parts the folder
cannot hold as they were are named, and their original data is kept in `not-moved.json` in it. A parts
folder opens from its search index (`.cache/parts-index.json`, rebuilt from the part
files when it is missing): a part file is read when the part is shown, edited or
used, so a large database opens quickly.

- **Accessories** that only work with other parts (auxiliary and signal contacts,
  contact blocks, tab *Accessories*): a part lists its accessories, an accessory can
  name the parts it fits (*Fits these parts*) – either side makes the pair, so one
  accessory serves many parts and a manufacturer's data can add one without changing
  its main parts (the Hager CZ001 signal contact names the RCCB CCA216D, the CDA440D
  names the CZ001). An accessory is flagged as such and says where it is mounted: on
  the front (stacked in depth), on the left or right side (beside the part on the rail),
  under the part as the base it stands on (the univers N component module under the
  Hager LT153 NH1 fuse switch disconnector: the device takes the module's footprint,
  the part sits centred in front of it), built into the part (the undervoltage release
  and the auxiliary switch in the slots of the h3+ circuit breaker HNT161GR: no room of
  their own, their terminals are on the breaker, and their coils drawn beside the
  breaker are functions of the accessory, not a second main function) or not at all.
  Several of one base part lie side by side along the longer side of the part (the
  Hager LVZW150 current transformers clipped in behind the three poles of an LVSG NH
  fuse switch disconnector strip), different base parts on each other. In a project the device's *Parts* tab offers the accessories that fit
  its parts (*Add accessory*) and shows the part each one sits on; its functions add to
  the device's contacts; the check `accessories` reports an accessory on a device
  without a part it fits; the panel layout and the 3D view draw it at its place with
  its own terminals, and the device gets wider or deeper. An accessory the part does
  not work without is marked *Required*: selecting the part for a device adds it, unless
  the setting `project.skip_required_accessories` is on, and the check
  `required_accessories` reports a device that lacks it. Placing the part as a new device
  adds it too, in the same undo step, and tells how many optional ones can be chosen; the part
  selection lists both beside the part. An **accessory list** (*New accessory list*) is a named record
  in the parts tree that holds accessories with their quantities and that many parts refer to, so it is
  edited once. A required list with *Insert the list complete* brings all its accessories, any other
  required list asks for one of them, and choosing the list adds all of them. Required accessories
  are added for the quantity the part has when it is placed or chosen; a later change of the quantity
  leaves them. An accessory and an
  accessory list cannot have accessories of their own. Command line / MCP:
  `list_accessories`, `add_accessory`, `add_accessories`, `list_accessory_lists`,
  `set_accessory_list`, `set_part_accessory`, `remove_part_accessory`; parts server: `GET /parts/{number}/accessories`;
  CSV columns `Accessory`, `Accessory mounting`, `Fits`, `Required accessories`, `Accessory list` (part
  numbers separated by `,`, by ` | ` when one has a comma); BMEcat
  references of the kinds `accessories` and `base_product`; EPLAN XML and EDZ
  `P_ARTICLE_ISACCESSORY` and `<accessoryposition>` (`necessary`: required; an accessory
  list gives its parts, required when it is inserted complete).
- **Links** to the manufacturer's pages and files (tab *Links*): the datasheet and a
  list of links, each with its kind (product page, datasheet, manual, certificate,
  drawing, 3D model, EPLAN data (EDZ), device description (GSD, ESI), download page)
  and an optional name. A link may also keep an archived copy of its address
  (`archive_url`, an http or https snapshot such as a Wayback Machine page) for when
  the manufacturer's address later breaks. The files stay on the manufacturer's site,
  so they are always current; the part details, the data portal and the parts
  server's web page open them in the browser, and the archived copy beside them when
  one is given. A catalog of the parts server has links of its own (the
  manufacturer's download pages). The bundled catalogs give their parts the
  manufacturer's product page. CSV column `Links` (`Kind address [name]`, ` | ` between
  them) and CSV column `Archive links` (`address archive`, ` | ` between them, only
  links that have an archived copy); BMEcat documents with a web address and the EPLAN external documents
  (`P_ARTICLE_EXTERNAL_DOCUMENT_1` …) are read and written as links.
- **Source discrepancies**: manufacturers and distributors sometimes publish
  contradictory specs for the same part. The part keeps the canonical value in its
  usual field (`description`, `tech_data`, `mounting_data.hole_thread`, …) and may
  also list `discrepancies`: each names the field, why that value is kept (`reason`)
  and what each source says (`sources`: `value`, `source`, `url`, optional
  `archive_url`, `retrieved` as `YYYY-MM-DD`). The part details, the data portal and
  the parts server's web page show them under the links. JSON part files carry them;
  CSV column `Discrepancies` holds them as a JSON array. Older catalog files and CSV
  files without `discrepancies` stay readable.
- **Assemblies**: a part can consist of component parts with quantities (tab
  *Accessories*, CSV column `Components`: `NUM:2|NUM2`); the bill of materials lists
  them under the assembly (nested assemblies resolved at any depth, priced as included).
  It takes the parts of the devices from the bill of parts, one row per part reference
  with its device by id and the components of an assembly below it; the check
  `assembly_cycle` reports a part that contains itself through its assemblies. EPLAN XML
  and EDZ files give the components from `<assemblyposition>` and `<moduleposition>`
  (`count`); the EPLAN XML export writes them as `<assemblyposition>`.
- **Variants**: a part can be a variant of another (*Variant of* on the tab *Data portal*,
  `variant_of` in the part data, with the *Variant ID* `variant`). The file of the base part
  holds all its variants, each with its ID, its part number and only the fields that differ;
  a field a variant has empty or at zero where its base has a value is one of them. In the
  tree, the search and on the parts server every variant is a whole part under its own
  number. When the base changes, the fields that were the same in the variant follow it.
  A variant whose base is in another parts folder, or is deleted, is a whole part file of
  its own. A part that names a base without a variant ID (older files, a CSV file without the
  column `Variant`) takes the fields it leaves empty from its base; in the parts database it
  becomes a whole variant when it is opened, and the next change of it puts it into the file
  of the base. The check `variant_cycle` reports such a part that is a variant of itself.
  CSV columns `Variant of` and `Variant`. In EPLAN XML and
  EDZ files variant 1 of a part (`<variant>`; the first, when none is 1) keeps the part
  number and is the base part, the others become its variants: one without a part number of
  its own is numbered `<part number>-V<P_ARTICLE_VARIANT>` (`-V2`, `-V3`, …), and one with
  its own `P_ARTICLE_PARTNR` keeps that. Parts imported by an older version are grouped when
  they are imported again.
  The EPLAN XML export writes a part and its variants as one `<part>` with its `<variant>`s,
  with their accessory positions, so that imported parts read back as they were; a variant
  whose base is not in the export is a `<part>` of its own.
- **Variants chosen by rule**: *Variant rule* of a variant (tab *Data portal*) says when it is the
  one to take, as an expression of the format language read at the device
  (`device.location = "A1"`). Selecting or assigning the base part to a device takes the variant
  whose rule holds, or the base part when none does; when the rules of several hold, the selection
  is refused and names them. `select_variants` (command line / MCP) follows the rules again after
  the project changed; a variant without a rule was chosen by hand and stays. The base part and its variants
  with a rule come into the project together. CSV column `Variant rule`.
- **Texts per language**: description and note can have a text for every language (tab *General*,
  *Other languages*). Reports, the bill of materials and exports show that of the source language
  of the project, an output in another language that of its language; without one the description
  and the note of the part stand for it. Pages with display languages show the text of each of them,
  one the part does not have from the translation dictionary. EPLAN XML and EDZ files bring and keep all their
  languages. CSV columns `Descriptions` and `Notes` (a JSON object by language code).
- **Prices in several currencies**: besides its price a part can have one for every further
  currency, each with its own price unit (tab *Prices / other*, *Further prices*). The project setting
  `project.part_currency` (*Currency of the part prices* in the settings) chooses the one that
  reports, the bill of materials and exports show; without it each part shows its own. Prices are
  never converted: a part without a price in the chosen currency shows `?`, and so do the sums it
  is part of. CSV column `Prices` (a JSON object by currency). On the command line / MCP
  `set_part_data` sets the texts, the prices and the variant rule of a part of the project,
  `paste_part_data` puts chosen areas of a part on many others and `compare_parts` sets parts side by side. In the parts management,
  *Paste data…* and *Compare parts* do the same with the parts checked in the tree. *Copy* asks which variants of
  the part are copied along (`copy_project_part`).
- **Typed mounting data** per part (tab *Mounting*): clearances (top, bottom, left,
  right, front, EMC, service space), mounting holes with thread, door, front and face cutouts
  (several per part, each round or rectangular with its centre from the middle of the
  front view, a turn and a corner radius: table and preview in the tab, text form
  `197 x 141 @ 0/-6.5 R3 15°; Ø16 @ 80/60`), power loss, how far an accessory sticks out, fastening, faces, collision class and
  terminal type. They drive the panel checks, drilling, cutouts and the climate
  calculation; CSV has a column per value (`Power loss`, `Mounting holes`, …). Older
  parts with these values as `Key: value` lines in the technical data still work;
  imports and the built-in catalog move such lines into the typed fields, the part
  editor offers it for existing parts. Clearances there and the `Stock length` of ducts, rails and
  busbars may be given in mm, cm, m, km, in or ft (`Stock length: 2 m`); a number without a unit is in mm.
  The power loss is read in W, kW or mW, the `Plate load` and `Door load` of an enclosure in kg, g, t, lb, N or kN
  and the `Max temperature` and `Operating temperature` of a device in °C, °F or K (without a unit W, kg and °C). A
  value in another unit counts as missing; the panel checks name a load they cannot read.
- **Mounting points and placement areas** of the manufacturer (tab *Mounting*, *Mounting points*;
  CSV column `Mounting points`): `handle foot 10/95/0; receiver front 0/0/60 45 x 90`. A `handle` is a point the
  part is held by, a `receiver` one that takes the handle of another part, each with a name and its place from the
  left top edge of the back of the part (x to the right, y down, z to the front, mm); one with a size is a placement
  area with its corners, edge middles and middle. The panel layout offers them beside the built-in points (command
  `set_part_mounting`).
- **Macro of the manufacturer** (tab *Graphics*, *Macro*): a macro file with one window macro. Placing the part on a
  page draws the macro, as a new device with the part and its required accessories. When the macro has a panel
  layout, its items are the 3D macro of the part: placed in an enclosure, the part brings the other items of it in one
  group (command `set_part_macro`).
- **Symbol of a function** (tab *Functions*, columns *Default* and *Symbol*): each function of a part can name the
  symbol it is placed with: a built-in one, one of the project or a symbol variant of the part, with as many connection
  points as the function; *(by its kind)* is the built-in symbol of its kind. *Default* marks the function the part is
  placed with; without a mark the default symbol variant is placed, else the first function. **Set as default** at a
  symbol variant takes the mark away, and a macro of the manufacturer goes before all of them. The open functions of a
  device are placed with their symbols too; a symbol variant only once the part was placed in the project. A symbol
  neither the project nor the part has, or one with another number of connection points, is not placed: the built-in one stands in for
  it, and the check `part_symbols` reports the part and the function. Before a symbol that parts name is
  deleted, the symbol editor lists these parts. Symbols and mark stay when the part is imported
  again or updated from the parts server. CSV column `Function symbols` (a JSON array of the keys, `*` before that of
  the default function). Commands: `list_part_functions`, `set_part_function`.
- **Symbols that travel with a part** (tab *Functions*, *Symbols in the part*): a part takes a copy of the project symbols
  it names along when it is transferred to the parts database, uploaded to the parts server or exported as JSON
  (*Extras* › *Symbols in the JSON export*, on at first), and from there into parts folders and their ZIP files. **Copy
  symbols into the part** does it at once. The tab shows the symbol and the day each copy was made from; editing the
  project symbol does not change the copy, the part gets a new one when it leaves the project again. A project
  without the symbol gets the copy with the part. If it has another drawing under the same key, its symbol stays and
  the copy comes beside it under a new key; **Place the part with** then takes the symbol of the project, or puts the
  copy in its place, as long as no placed symbol would get other connection points. CSV, EPLAN XML and copied pages do
  not carry the drawings. A copy that cannot be read or is larger than any symbol made here is left out. Commands:
  `copy_part_symbols`, `use_part_symbols`.
- **Symbol variants** (tab *Graphics*): the symbols an EPLAN import (EDZ, article XML) put on the part, each with its
  drawing, key, function type, PLC channel, warnings and unresolved placements. **Set as default** makes one the main
  function, which is placed when no variant is chosen (a macro of the manufacturer goes before it). When no default
  is set and the imported symbol lacks the poles of a circuit breaker, motor protection switch or main switch, the
  editor asks whether to place the built-in symbol or the imported one. **Remove** takes
  one away; symbols already placed keep their drawing. **Edit symbol** opens the symbol in the symbol editor once the
  project has it, that is after the variant was placed; the change shows on every placement in the project, the part
  itself keeps the imported drawing. The default and the removals stay when the part is imported again or updated from
  the parts server. To get a removed variant back, delete the part from the parts database and import it again, then
  compare the project parts with the database (menu *Extras*) and take over what differs in this part. Commands: `list_part_variants`, `set_part_variant_default`, `remove_part_variant`.
- **Connection points** per part (designation, position in the front view, the
  direction the wire leaves); parts without their own get them from the function
  templates by the IEC convention (odd designations at the top, even at the bottom, door
  devices from the rear, PLC modules at the bottom, surge arresters with the earth and
  the remote signalling contact at the bottom). The devices of the bundled catalogs
  that are not wired this way (Victron, Pylontech, Beckhoff, Phoenix Contact power
  supplies) and the 19-inch devices (power inlet at the rear) have their own; generated
  models draw their terminals at the connection points. Edited in the part editor (tab
  *Connection points*: table, click into the front view to place one); the panel layout
  wires to them; CSV column `Connection points`: `A1:22.5/0/55/up|A2:…`.
  A terminal entered at an angle is *Turned* from its direction in the front view and
  *Tilted* to the front, in degrees; the wire leaves it that way in the 3D view, on the
  door too. *Opening* is how deep the conductor goes in: the length of the ferrules
  follows it. In the CSV column they stand behind the wire limits:
  `L:44/23/33/up/0.75/2.5/2/9/-30/0`.
  The *Stripping length* is how far a conductor is stripped for the clamp: a bare end is stripped
  so, and where the opening is not known a ferrule is as long as it at most. The least and
  greatest *Tightening torque* of its screw, in Nm, is shown in the wiring assistant. In the CSV
  column they stand last: `1:5/0/40/up/0/0/0/0/0/0/9/0.5/0.6`.

## Graphics and 3D models

*Graphics* tab of a part. **Product picture**: a PNG or JPEG file, kept as a small JPEG of at
most 192 px, as the picture of an EDZ file is.

**2D front view** (SVG or DXF): a DXF drawing in its unit (`$INSUNITS`), with its lines, arcs,
circles, polylines, splines, block references, solid fills and texts; what lies on a hidden layer
is left out. Where the file holds several views (the drawing, its layouts, its blocks), *View of the
drawing* chooses one after the import. *Rotate 90°* turns the front view. A drawing of another size than the
mounting data is stretched to it; *Scale to the width of the part* is for a drawing in another
unit. For a part with a 3D model and no front view of its own, *Create from the 3D model* draws the
front view: the edges, outlines and colour borders of the model that are visible from the front,
without the lines between the facets of a round surface. A 3D model turned later needs a new one:
remove the front view and create it again.

**3D model**:

- **STL**, **OBJ**;
- **STEP**: solids and surface models of AP203 / AP214 / AP242 files, including
  elliptical and polyline edges, with their surface colours, placed by their
  assembly structure (also where a part's solids hang on a further representation, as
  in the CAD models of CADENAS such as Rittal's), tessellated and converted to mm;
- **IGES 5.3**: solids and trimmed surfaces;
- **Parasolid** (`.x_t` / `.x_b`): bodies of V13 and newer transmit files, planes,
  cylinders, cones, spheres, tori and B-surfaces tessellated exactly, blends and other
  procedural faces filled from their boundary;
- **IFC**: tessellated, faceted and extruded bodies of all products, placed and
  converted to mm;
- **JT**: the tri-strip meshes of JT 8 files;
- **SolidCraft** (`.sc`): the bodies of the model SolidCraft keeps with a design, placed
  by its components; planes and the NURBS form of curved faces tessellated exactly, mesh
  bodies as they are. A design saved without its model cache is read only when it holds
  mesh bodies alone.

The model of an enclosure's mounting plate, a separate file such as the `CAD_MPL_…` file
of Rittal's CAD models, is read with *Import its model…* under *Mounting plate*: its
width and height become the part data `Mounting size: 699 x 1896`, and an enclosure of
the part gets a plate of that size, centred unless the part names its `Mounting origin`.

Parts with dimensions but without a model get a generated one by what they are: DIN
rail devices with their terminals, toggle or display, terminals in their colours (PE
green, N blue), PLC modules, fuse switch disconnectors, wall-mounted electronics with
display, cable glands (hexagon body, neck and dome, in nickel-plated brass or polyamide
by their material and colour), 19-inch devices and rack batteries, PV modules, pumps, motors,
vessels, heat pumps, compressors, refrigeration dryers, valves with lever or actuator,
pipe fittings, manifolds and air treatment units. Devices of the bundled catalogs
are drawn after their product photos: Victron inverters with their black corner caps
and orange band, the Cerbo GX and SmartShunt, the Lynx distributor, Pylontech rack
batteries with handles and terminals, Hager fuse switch disconnectors, meters and
modular devices, DEHN arresters with their plug-in modules, Beckhoff EtherCAT
terminals, Phoenix Contact power supplies, Siemens motor protection switches and
contactors. Generated models are painted (a colour
per triangle, `colors` of the mesh), and so are STEP models with surface colours;
other imported ones take the colour the 3D view gives the device. Floor-standing parts stand upright on the floor of a room.

## Parts in the project

- **Project parts**: parts are copied into the project when assigned;
  *Extras › Compare project parts with the database…* lists what differs field by field and
  takes over the fields you tick (commands `list_project_part_differences`,
  `sync_project_parts`); transfer project → database, remove unused project parts.
- **Part selection** dialog with *device selection* (only parts providing the device's
  main function); several parts per device with quantity (contactor + aux block). *Compare parts*
  sets the parts checked in its tree side by side; the one chosen there goes to the device.
- **Replacing a part:** *Part selection…* in the context menu of a device replaces its
  main part, *Replace part…* beside a part in the Parts tab of the properties that part;
  a list in the dialog switches between replacing a part and adding one. The new part
  keeps the place, the quantity and the functions bound to the old one; the connection
  point designations stay (*Apply designations* takes those of the new part). On the
  command line / MCP: `replace_part`.
- Function templates drive **reserve contacts** in the contact image, "Apply
  designations" (connection point numbers from the part) and the project check (more
  functions placed than the parts provide, parts missing in the project).
  A symbol of the project counts as the built-in one it is a copy of, a contact drawn by hand as a contact of its kind.
- **Device selection on the command line / MCP:** `select_part` makes a part the main
  part of a device and pairs its function templates with the placed functions: a
  function keeps the template of its connection point designations, the others take
  the next template of their kind and its designations. It lists the templates left
  open (spare functions to place) and the functions no template provides. A part's
  accessories and the parts of an assembly come into the project with it. Functions whose
  own designations it replaces are listed with the designations they had. A function keeps
  the template it was paired with; `open_templates`, `unpaired_functions` and
  `place_open_template` list the open templates and the functions without one and place a
  function from an open template.
- **Devices with channels (KNX actuators and the like):** a function template can name the
  channel it stands for (its description, `Channel A`); a function placed from it, by
  `place_open_template` or by *Apply designations*, takes that name as its function text, and
  the list of unplaced functions shows it. So one actuator is one device: its overview with the
  bus connection on one page, each channel on the page of its circuit with a cross reference to
  the overview and back, one line in the bill of materials. The generic parts `GEN.KNX-…`
  (power supplies, line coupler, IP router and interface, USB interface, switch actuators with
  4 to 24 channels, dimmers, blind, heating and RGBW actuators, binary inputs) and the KNX
  devices of the bundled catalogs (ABB, Gira, Hager, Jung, MDT, Schneider Electric, Siemens,
  Theben) carry such templates.
- **KNX bus:** a device is a KNX device when one of its parts has `Bus: KNX` in its technical
  data (or its fieldbus is KNX). Its individual address is the device property *Bus address*
  (`1.1.5`; a power supply gets its line, `1.1`). The check `knx` reports addresses that are
  none or given twice, lines without a KNX power supply, lines whose devices draw more bus
  current than their supplies give (`Bus current: 10 mA` in the technical data, 10 mA where it
  is missing) and lines of more than 64 devices; the report *KNX devices* lists them by line.
  On the command line / MCP: `list_knx_devices`, and `number_knx_addresses` numbers a line in
  schematic order.
- **Part numbers that differ only in case** (`SIE.3RT2015` and `Sie.3rt2015`): the check
  `part_number_case` warns about them.
- **Checks of the parts:** the project check looks at every part of the project, used or not: a part number given
  twice (`part_number_twice`), a missing or faulty property such as a negative size or a voltage without its
  unit (`part_properties`), one *ERP number* or *PDM number* on several parts (`part_system_numbers`; the number an
  ERP import gave the part counts too), a function whose symbol cannot be placed (`part_symbols`) and discontinued parts with their successor (`part_lifecycle`). The check
  scheme says which of them run and at what level, and a message accepted as checked stays accepted in the next run.
  The part tree of the project parts marks the parts with open messages, and a click on the message in the
  Messages pane opens the part.

The pane *Bill of materials* lists every part with its quantity as the report counts it, not
grouped or by manufacturer, product group, structure or location of the devices. A click on a
column title sorts it. A click on a part number shows its devices below the list: their
quantity is changed there, the part replaced, and a click on the tag goes to the device on its
page or in the panel layout. The enclosures, mounting planes, accessories, rails, ducts and
busbars of the panel layout and the cables that need the part have rows there too: a click goes to
the place and the part is replaced there. Their quantity follows from the project and is not
edited; pointing at it tells from what. Parts that follow from the system and the size of an
enclosure, such as side panels, are changed at the enclosure. Harnesses, wiring and marking material
are only named; a metered cable without a length counts as `?`. Part numbers that differ only in
case or spaces name each other. Commands: `list_bill_of_materials`, and for the places
`set_panel_item`, `set_enclosure`, `set_mounting_plane` and `apply_cable_part`.

*Group by* in that pane makes the list a tree: choose manufacturer, product group, structure or
location, add further levels with *Then by…* (location, then manufacturer), or take any property
of the part or the device with *➕ Property*, your own ones too. Each group shows the number of its
rows and folds with a click. A part that several groups need stands in each with the quantity used
there; together they are the total. *No value* holds what has none, such as cables and wiring
material when the devices give the value. The grouping is kept for you, not in the project. In the
command `group_by` names the levels: `location,manufacturer` or `part.supplier`.

*Position numbers* in that pane gives every part a number that stays when parts are added or
removed: with start, step, order and a count that begins again per manufacturer or product
group. While numbers are there, *Keep the numbers given* is ticked and only the parts without one
get the next; the number of a part that is no longer used is not given again. A single number is
typed at its part below the table, and a number that another part has is told there. The report
shows the numbers as position. A part without one has no position there, and the check
`bill_numbers` names it, as well as a number given to several parts. Commands:
`number_bill_of_materials`, `set_bill_position`, `remove_bill_positions`.

*Export CSV…* and *Export Excel…* in that pane write the quantities as a table to edit: a row for
each part of each device with an ID that finds it again. *Import CSV / Excel…* reads the edited
table and first shows what it would change; rows that cannot be taken are listed with the reason.
What is applied is one undo step. The columns `quantity` and `position` are read back, and the
position number counts for the part in all its rows. Columns may be moved or added; a row that is
missing and an empty position change nothing. Rows with `no` under `editable` are counted by the
program, such as cables, enclosures and wiring. Exports: `bill_quantities_csv`,
`bill_quantities_xlsx`; command: `import_bill_quantities`.

*Parts without a device* in that pane shows, instead of the bill, the parts the project holds that
no device, cable, harness or planned device and nothing in the panel layout uses. Drag one by its
number onto a schematic page and it becomes a device there. The menu of a part (right click) shows
it in the parts management or removes it from the project. Commands:
`list_parts_without_device`, `place_part`, `delete_project_part`.

**Monitored parts** (tab *Devices*, a pane): the parts the project is meant to use, entered before or while the
schematic is drawn, each with the number allowed, the part of the plant and a description. A part can have several
entries; their numbers are added up. The pane shows how many are used and how many remain, counted as the bill of
materials does, and lists the parts used without being on the list. The check `monitored_parts` warns of a part used more
often than allowed and notes what is still to be used. The list changes neither devices nor the bill of materials.
*Place device* at an entry hangs the part at the pointer: the next click on a page places a device with it. A part the
project uses without being on the list can be dragged onto a page as well. *Import CSV / Excel* reads entries from a CSV file or an
Excel workbook with the columns `Part`, `Allowed`, `Section` and `Description`, added to the list or in its place;
the export writes them with the quantities used and remaining. A row that cannot be read refuses the file.
*By product group* lists the parts, those used without being on the list too, by top group and product group in the order
of their item numbers; without it they stand in the order they were entered.
Commands: `list_monitored_parts`, `set_monitored_part`, `remove_monitored_part`; of the command line
`import_monitored_parts`; exports `monitored_parts_csv` and `monitored_parts_xlsx`.

## Import and export

- **CSV** (`;` separated, header names) and **JSON**, import and export.
- **BMEcat** catalogs (1.2 / 2005, as published by manufacturers and wholesalers, e.g.
  from the EPLAN Data Portal or ETIM / eCl@ss data pools): identification, description,
  price, data sheet, the ETIM / eCl@ss class and every feature as technical data;
  dimensions, weight, rated current / voltage and power loss go into their fields (by
  feature name, or the ETIM codes of width, height and depth).
- **EPLAN parts XML**: the parts management export of EPLAN (`<part>` with
  `P_ARTICLE_*` attributes and variants, multi-language texts, product groups by their
  exchange numbers) is imported like the other formats, and parts export as EPLAN parts
  XML for the way back (parts management, `parts_export --format eplan_xml`). Function
  templates become function templates (PLC inputs and outputs as PLC functions),
  connection point definitions connection points (connection points on plugs as
  `X10.1`) with the wires their clamps take (smallest and largest cross-section in mm²,
  converted from AWG where only that is given, and the most wires), drilling patterns
  mounting holes: through holes (`Ø3.3`) or tapped ones (`M4`), while a rectangular
  position or a hole larger than a screw is a cutout of the part, with its place and
  turn (an HMI panel's `197 x 141`, 6.5 mm above the middle of its front); the drilling
  records are kept with the part as they are (their subtype and third dimension are not
  interpreted yet). Of the further drilling patterns a part lists (each with its own
  offset), the first of cutouts only is the part's **front cutout**, the opening in the
  door in front of it on the mounting plate (the front of a circuit breaker); the others
  (rear connection, turned by 90°, further cutouts) are kept with the part's mounting
  data as its other drilling patterns, which a placed device can be fitted with.
  EPLAN's rail data (snap height, centre offset) or a text naming the rail
  (*DIN rail*, *Hutschiene*, *TS 35*, *TS 15*, *35 x 15*, *G 32*) make the part one for
  a mounting rail of that size (*Mounting rail 35 mm*).
- **EDZ** (EPLAN Data Portal archives, 7-Zip or ZIP as ABB publishes them): the parts XML inside is read as above,
  together with clearances, power loss and the datasheet link. Embedded 2D window
  macros become project symbols. A macro is recognised by its content, whatever its
  extension (`.ema`, or `.ems` as EPLAN 2025 saves those of the Data Portal); a macro
  file of the part that is not a window macro this version reads is reported as such. The product picture is kept with the part as a small
  JPEG (at most 192 px) and shown in the part details with its mounting data
  (mounting, holes, cutout, clearances) and the wires its connection points take.
  A 3D macro of the part (EPLAN Pro Panel, `…_3D.ema`, `P_ARTICLE_MACRO`) gives it
  its 3D model when it has none, also for the parts XML of an unpacked EDZ file or a
  vendor folder; a macro whose bodies are in a form this version does not read, or
  one that is not found, is reported in the part's EPLAN diagnostics.
  Parts Manager and `parts_import` also store the original files as attachments. The
  project and server part records carry the converted definitions and diagnostics.
  The part XML of an unpacked EDZ file (`items/partxml/…part.xml`) is read the same
  way: with the connection point and drilling pattern files next to it and the macros
  and pictures below `items/`.
- **Enclosure packages** (ZIP archives of enclosure configurators such as the Rittal
  configurator): the bill of materials (`bill-of-material.csv`) gives the parts, the
  first one is the configured enclosure (manufacturer prefix and name from the EPLAN
  macro, e.g. `RIT.1360000`, size from *WHD: 600x600x350 mm*, GTIN, configuration id
  and compact enclosure system in its technical data) with the further lines as its
  components. The preview of the EPLAN Pro Panel macro becomes its picture. The
  bodies of the macro (housing, door, mounting plate, gland plate, hinges and lock)
  become its 3D model, stood upright with the front towards +z; a macro without
  bodies leaves it to the STEP model, without its restricted cut-out and placing areas
  (Parts Manager and the editor; `parts_import` only attaches the STEP file). The
  front of the mounting plate (or else the largest surface facing the front in the rear
  half of the housing) gives the part data `Mounting origin: 25/12.5/20` and
  `Mounting size: 550 x 575`, the side of the hinge blocks beside the door
  `Door hinge: right`, so
  that an enclosure of the part gets that plate (see [panel layout](panel-layout.md)).
  The restricted areas of the macro become the part's *Restricted areas* (mounting
  data, `placing plate 0/0 550 x 20; cutout left 10/20 30 x 40`: kind, face, place and
  size in the face's coordinates), each on the face whose plane it lies in; those on
  the frame around the door are left out. The panel layout draws and checks them (see
  [panel layout](panel-layout.md#restricted-areas)). The macro, the EPLAN project
  (`.zw1`), the STEP file and the PDF documents are stored as attachments.
- **ZIP archives** as manufacturers offer them for download: without a bill of materials
  an archive is read by the files in it. All its EDZ files, EPLAN parts XML (with the
  macros, pictures and data sheets beside it), BMEcat, CSV and JSON files are imported at
  once, their parts merged into the known ones as below; of a part in several of the files
  the first is taken, in this order. An archive with only EPLAN macros is no part: the
  message names them. It may have 10,000 files and unpack to 1 GB, the EDZ files in it
  included; ZIP archives inside it are opened in CAD packages alone.
- **Asset Administration Shells** (`.aasx`, IEC 63278; metamodel 2.0 and 3.0, XML and
  JSON): the nameplate gives manufacturer, order number, type and designation, every
  other value becomes a line of the technical data (`Input/Voltage: 18 … 30`), named
  parts the accessories. Documents, drawings and models in the package are stored as
  attachments, web addresses as links; a DXF drawing gives the front view, the only
  STEP model the 3D model.
- **DXF packages of the EPLAN Data Portal** (ZIP with `commercialdata.csv` and the
  macros as drawings): the commercial data give the parts; a multi-line drawing becomes
  a symbol with its connection points for each of its black boxes, and the function
  template of the part; single-line and overview drawings become symbols without
  connection points in the netlist, the panel layout the front view and the size.
- **Packages of WSCAD Universe** (`.wspak`, also several in a ZIP archive): the part
  with its data and connection points, and its symbol, which can be placed in any
  project. What a package has without a counterpart in the part is reported.
- **CAD packages** (ZIP of manufacturers and CAD portals with `<number>_front.dxf`,
  `<number>_left.dxf`, …, a STEP model or an EDZ file, also in ZIP archives of their
  own): the views give size and front view, those of an enclosure with
  `CAD_MPL_…_front.dxf` also `Mounting size`. A size that differs from the one the
  drawing states is left open. What a package leaves unclear is reported, not guessed.
- **A part already known:** an EDZ file, an EPLAN parts XML or an enclosure package
  whose part is already in the parts database, on the parts server or in a catalog
  shipped with OpenECraft is merged into that part instead of replacing it (the editor,
  Parts Manager and `parts_import`). The known part is the one of the same number, else
  the one of the same order number from the same manufacturer (or the only part with
  that order number; a variant is known by its number only); it keeps its number, and the files and references of the import
  follow it. The import's values win; what it lacks stays, such as the part data
  `Fields`, `Rows` and `Module spaces` of the Striebel & John cabinets and panels. The
  group and subgroup stay, the technical data are merged line by line (the import's
  `Key: value` for the same key), accessories are united. CSV, JSON and BMEcat files
  still replace the parts of their numbers. Parts Manager and `parts_import` upload a
  large file in several requests; a file of it larger than the parts server takes
  (32 MB, such as some 3D macros of ABB) is not stored and named, the part keeps the
  model read from it.

### Classes and import schemes

A part has a **class** of a classification system (code, name and system; *General* in the part editor, the properties `part.class` and
`part.class_name`, CSV columns `Class system`, `Class` and `Class name`). A BMEcat catalog gives each product its class. The program
brings no classes, as the data of such systems is licensed: the dialog *Class of the parts* (*Choose class…* in the part editor and in
the *Parts import* dialog) shows the tree of the last BMEcat catalog that had a classification system, or of a file you open there:

- a BMEcat catalog with a classification system,
- a CSV list with a heading: the columns `code` and `name`, and `parent` (the code of the class above) or `level` (1 at the top); `system` names the system.

A file with more than 200,000 classes or 32 levels, with a code given twice or with a class above itself is refused. The tree is there
until the program closes; the part keeps its class.

A **parts import scheme** says how the catalogs of a supplier are read. It is a library item of the project, edited in the pane
*Schemes* under *Import schemes of parts*, and can come from a standard:

- *Suppliers*: a catalog whose supplier fits one of the names (`*` and `?`) takes the scheme by itself, so the next one is read as the one before. A scheme without suppliers is for every other catalog.
- *Classification system* and *Class*: the system the class is taken from, and the class of the products without one.
- *Prefix* and *Part number*: the first part of the part numbers and their pattern with `{prefix}`, `{type}`, `{order}` and `{class}`.
- *Features of a product*: a feature by its code or description, the property it goes to (`part.width`, `part.voltage`) or the line of the technical data, and the text with `{value}`, `{unit}` and `{feature}`. A value that does not fit the property goes to the technical data; features without a row are read as without a scheme.
- *Product groups of the classes*: the product group and subgroup of a class and the classes below it, also used when a class is chosen in the dialog.

Commands: `list_parts_import_schemes`, `set_parts_import_scheme`, `import_catalog_parts` (with `class`, `classes`, `parts` and
`dry_run`), `list_part_classes`, `set_part_class`; of the command line `parts_import` with `scheme`. Catalogs inside ZIP archives and
those imported in Parts Manager or on the page of the parts server are read without a scheme.

### Placing an EPLAN symbol

Open **Import parts** and select the EDZ or the vendor's article XML; a dialog tells the result: for each part what it got (function templates, connection points, drilling pattern, picture, 2D front view, 3D model, the representations of its EPLAN macro) and what could not be read (of a connection its macro has but its symbols lack: the device, the designations, the library symbol and the reason), and **Show in parts management** opens the part there. When the import fails, the dialog says why; **Report a bug…** then opens the bug report with what the import knows about the file filled in (also when the import left something out). On desktop, article XML can load a companion EMA from the same directory. Under **Insert center → Devices**, search for the part, select it, then select the variant before placing it. Each row has a preview and lists unresolved properties or library references. A loose EMA can also be opened using **Import symbol library**. Explicitly tagged multi-device windows can be placed as native macros.

The decoder reads PXF window macros, embedded drawing blocks, affine transforms, basic vector graphics, text, embedded pictures (up to 1 MB each) and selected property fields. Its built-in SPECIAL mappings cover PLC and device contacts 13, 17 and 20, plug and bus contact forms 34, 35 and 37, two-sided form 22 with a common designation, and overview form 40. These forms use the contact drawings in the 2007 EPLAN IEC symbol overview, pp. 1–2. The device connection points 391 and 392 of newer macros (Festo, EPLAN 2025), which that overview lacks, are single pins drawn as form 17, and the two-sided 393 has two pins as form 22. A PLC or device connection point of the IEC symbol library with one connection (the L+, M and SH points of Siemens' ET 200SP macros) is a pin at its insertion point, and a function without any connection point (the main function of a PLC box, SPECIAL 14) has nothing to connect, nor has a black box whose connection points are left open (`n`, the sensors of Festo's valves), which only draws its frame. A two-sided plug contact of that library (the sockets and pins of Festo's servo drives, designated `2:1` outside and `2:1i` inside) gets a pin for its outer side at the insertion point; its inner side, which the macro does not wire, gets none. A PLC box drawn together with its channel points becomes a complete PLC module: each point with a data type and a direction is a channel of the card, numbered per direction and signal in the order of its channel designation, so that the module appears in the PLC navigator. Physical XYZ connection points continue to belong to the panel model.

Connection symbols of a window macro become native objects: T-nodes (SPECIAL 64, 66, 67 and 72), angles (70) and double junctions (69) become T-junctions, corners and crossings, interruption points (8) the interruption point symbol with their name, turned towards the connection point in line with them, connection definition points without graphic (45) connection definition points, and structure boxes (2) structure boxes with their rectangle and aspects. The arms of a connection symbol are the directions of the connection points of its definition `user:eplan-lib:SPECIAL:NUMBER:VARIANT` (from a project export), turned with the placement; their order gives the source and the two targets of a T-junction. An angle without that definition connects as Festo's macros draw it (variants A to D: right and down, right and up, up and left, left and down); any other connection symbol without it stays an unresolved placement. A macro with such objects is a window macro, also with a single device, and inserting it draws the automatic connections between its items, so its wires appear; they belong to its macro box, so updating the box draws them again and saving it back keeps them. With *Auto-connect* on, the editor also connects the connection points still free with the rest of the page.

The importer reads local pin-slot and quoted plug/designation potential-transfer references. Reciprocal, unambiguous references between mapped static contacts on the same device create native bridges. One-way rules, missing targets, uncertain device identities and unsupported device behavior remain diagnostics. The importer keeps autoconnect breaks, cable/shield metadata, and connection definition points separately from wire segments. The source XML does not necessarily contain a routed source-to-target wire list. [EPLAN connection point logic](https://www.eplan.help/en-us/Infoportal/Content/Plattform/2022/Content/htm/xfctdefbrowsergui_d_anschlusslogik.htm)

Expand **Unresolved placements** for a part variant to view the master, source object, plug and terminal designations. For a file or a whole vendor folder, `cargo run -p openecraft-edz --example inspect -- PATH --references` streams JSON lines with native pins, outstanding references, connection controls and transfer status per representation. Coordinates on unresolved placements are insertion points. A verified native definition with key `user:eplan-lib:LIBRARY:NUMBER:VARIANT` supplies explicit pin anchors. A single-line placement with one designation per pole on each point of the definition (`1;2;3;4;5;6` for three poles on two points) gets one pin per pole on every point, in the order of its designations: `1` on the first point, `2` on the second, `3` on the first again; the designations on one point are written as `1/3/5`. Such a symbol is the single-line representation of its device: a single-line wire between two of these points stands for one conductor per pole, from the first designation of one point to the first of the other (`2`–`1`, `4`–`3`, `6`–`5`), and the check **Single-line / multi-line** reports a conductor that the schematic does not connect. Unregistered PDF artwork can be kept under `user:pdf-review:LIBRARY:NUMBER` for comparison and does not participate in mapping.

Partial variants can be inspected and placed. Missing master symbols, unsupported properties, placeholder states and other unhandled objects are reported. Embedded layer settings and explicit pen widths and predefined colors carry over. Custom palettes, exact dash patterns and fills can differ from EPLAN. Automatic reconstruction of a complete EPLAN project's wiring and 3D model conversion are outside the 2D decoder. Reimport refreshes unedited graphics with compatible endpoints. Local edits and existing pin geometries take precedence over a conflicting revision. The default and the removed variants of a part stay as chosen (*Symbol variants* in the part editor).

The definitions `user:eplan-lib:LIBRARY:NUMBER:VARIANT` need not be drawn by hand: `import_eplan_symbols --path <export.epj>` reads them from a project export (PXF) of EPLAN (known by its content, whatever the extension of the file), which carries the symbol libraries of the project's master data: the connection points (with their directions) and graphics of each variant. It also reads the export of a single symbol library (`.esl`, *Master data › Symbols › Export* in EPLAN), named by its root; a project export saved without its master data lists the libraries without their symbols. `--symbols` names the symbols to read (`IEC_symbol/20/0`, or `IEC_symbol/20` for all variants); without it the tool reads the masters its parts' macros could not map that the project has no definition of, so definitions drawn or corrected by hand stay; `--refresh` reads the project's definitions again too. A definition of the same key is replaced, so a changed library symbol is refreshed, and the result lists the replaced keys. The same import is the command `import_eplan_symbol_definitions` of the drawing plugin, which takes the text of the export (`xml`). Only the symbols asked for are parsed, so a large export is read in seconds. Window macros and parts imported before keep their unresolved placements: import them again to map them with the new definitions.

In the editor, *Import symbol library…* and a dropped `.esl` file show the symbols of the export in the import preview, one row for each symbol with all its variants. Tick the symbols the project needs (a library holds thousands) and apply: they are added in one undo step. When parts of the project wait for symbols of the file, only these are ticked at first. A definition the project already has stays as it is, and the preview counts those drawn differently in the file. `import_into --path <library.esl> --dry_run false` adds all symbols of the export on the command line.

On the desktop the editor takes these definitions by itself from a folder of such symbol library exports: *Settings › General › EPLAN symbol libraries › Choose folder…* (or the same row in the *Parts import* dialog). An import of an EDZ file, a parts file or a window macro then adds the definitions its macros lack from that folder to the project. OpenECraft ships no EPLAN symbol libraries; the folder holds the exports of your own EPLAN, and `parts_import --master_data <folder>` does the same on the command line.

## Manufacturer prefixes

A part number is written `<prefix>.<rest>`: the manufacturer prefix, a dot and the rest of
the number (`SIE.3RT2015-1BB41`, `WAGO.221-412`, `PXC.2904600`). The prefix is the text
before the first `.`. A number without a `.` has no prefix, and its file sits in the folder
`_`. The file of the part is `<prefix>/<rest>.json` below the parts folder
(`crates/openecraft-parts/src/part_file.rs`). The prefix folder is written in upper case
and holds at most 16 ASCII characters, so `sie.x` and `SIE.y` share the folder `SIE`.
Readers take the number from the file, never from its name.

EPLAN files give the manufacturer and the supplier of a part as a code (`SIE`). The import
writes the name of a known code (`Siemens`), as the bundled catalogs have it; an unknown one
stays as it is. The export to EPLAN writes the code again. Parts stored with a code by an
earlier version keep it: filters, sorting and the parts server treat the code and the name
as one manufacturer and show the name, and the search finds a part by both. `MANUFACTURERS`
and `ALIASES` in `crates/openecraft-parts/src/tidy.rs` hold the built-in codes, the names and
other spellings an import recognizes (`Moeller` and `Eaton` are `MOE`).

*Manufacturers* in the parts management opens the list of the short names (`SIE`) and long
names (`Siemens`), which serves the supplier too. It starts with the built-in codes; entries
can be added, changed and deleted, and *Restore the built-in entries* drops these changes. A
short name belongs to one entry, without regard to case. The import of parts files, the
export to EPLAN, the filters, the search and the part trees of the editor follow the list;
parts stay as they are stored. A built-in name that was only written differently
(`Siemens AG`) still covers the parts stored as `Siemens`. The list belongs to the parts
database: the parts folder keeps the changes in `manufacturers.json`
(`{ "ACME": "Acme Controls", "GE": null }`, `null` for a deleted entry), so later built-in
codes are added to it. A parts server keeps a list of its own, which *Manufacturers* in the
Parts Manager shows and edits; *Download into database* takes its entries over with the
parts. The import of EPLAN projects uses the list of the parts database, the command line
that of `--parts_database` or of the chosen parts server. The rights on a parts server go
by the built-in codes.

A BMEcat import
builds a new number from the first word of the manufacturer or supplier name, ASCII
letters and digits only, in upper case (`Phoenix Contact GmbH` gives `PHOENIX.2904600`).
A catalog contributed to the repository uses the claimed prefix of the manufacturer.

### Codes in use

| Code | Manufacturer |
| --- | --- |
| `A-B` | Allen-Bradley |
| `ABB` | ABB |
| `AVE` | AVENTICS |
| `BAL` | Balluff |
| `BEL` | Belden |
| `BEN` | Bender |
| `CDF` | Cardiff Cable |
| `CG` | Carlo Gavazzi |
| `CHT` | Chint |
| `DAN` | Danfoss |
| `DOLD` | E. Dold & Söhne |
| `EKF` | EKF Elektrotechnica |
| `FBK` | Faber Kabel |
| `FES` | Festo |
| `FIN` | Finder |
| `GCC` | General Cable |
| `GE` | General Electric |
| `HELU` | Helukabel |
| `ISK` | Iskra |
| `JAN` | Janitza |
| `JFC` | Jinfeng Cable |
| `KLM` | Klemsan |
| `LAPP` | Lapp Kabel |
| `LOV` | Lovato Electric |
| `LSIS` | LS Industrial Systems |
| `MIT` | Mitsubishi Electric |
| `MOE` | Eaton (Moeller) |
| `MOL` | Molex |
| `NEX` | Nexans |
| `OEZ` | OEZ |
| `OMR` | Omron |
| `P+F` | Pepperl+Fuchs |
| `PILZ` | Pilz |
| `PXC` | Phoenix Contact |
| `RIT` | Rittal |
| `RXT` | Roxtec |
| `SAN` | Sassin |
| `SBA` | SBA-TrafoTech |
| `SCHM` | Schmersal |
| `SCHR` | Schrack Technik |
| `SE` | Schneider Electric |
| `SEW` | SEW-Eurodrive |
| `SICK` | SICK |
| `SIE` | Siemens |
| `SIG` | Sigmatek |
| `SIN` | Sinomags |
| `SKF` | SKF |
| `SMC` | SMC Corporation |
| `SNK` | Schunk |
| `STA` | R. Stahl |
| `TE` | TE Connectivity |
| `VAC` | Vacon |
| `VEGA` | VEGA |
| `VSY` | Vishay ESTA |
| `WAGO` | WAGO |
| `WEI` | Weidmüller |
| `WIE` | Wieland Electric |
| `ZIE` | Ziehl industrie-elektronik |

| Spelling | Code |
| --- | --- |
| Schneider | `SE` |
| Weidmueller | `WEI` |
| Moeller | `MOE` |
| Eaton | `MOE` |
| Pepperl Fuchs | `P+F` |
| Dold | `DOLD` |
| Stahl | `STA` |
| Lapp | `LAPP` |
| Iskra MIS | `ISK` |
| Janitza electronics | `JAN` |

The bundled catalogs (`crates/openecraft-parts/catalogs/`) use these prefixes in their
part numbers: `ABB`, `BECK`, `COSMO`, `DEH`, `GIRA`, `HAG`, `JAN`, `JINKO`, `JUNG`,
`LDV`, `LONGI`, `LOX`, `MDT`, `MEN`, `MER`, `PXC`, `PYL`, `SCH`, `SIE`, `SIG`, `SJ`,
`SPE`, `THEB`, `VIC`, `WAGO`, `WEI`. The generic example parts use `GEN`. A prefix
already used there is taken, even when `MANUFACTURERS` does not list it. Schneider
Electric is `SE` in `MANUFACTURERS`; the bundled catalog numbers use `SCH`. The bundled
Signify catalog uses `SIG`; `MANUFACTURERS` lists `SIG` as Sigmatek. Those published
numbers stay as they are.

### Choosing a prefix

A manufacturer that is not yet listed gets a prefix in the same pull request that adds its
first parts:

1. Choose a short, unambiguous, uppercase ASCII code that `tidy.rs`, the bundled catalogs,
   `GEN` and `_` leave free. A code should identify one brand.
2. An established EPLAN Data Portal manufacturer code, when one exists (`SIE`, `PXC`,
   `WAGO`), can be a useful reference for interoperability. In principle OpenECraft can
   translate between EPLAN `.edz` manufacturer codes and its own codes. Leave EPLAN
   workarounds such as `A-B_N` unused.
3. Add the code and the manufacturer name to `MANUFACTURERS`. Name an acquired brand or a
   sub-brand as `<Brand> by <Parent>`, including a multi-level chain
   (`Allen-Bradley by Rockwell Automation`, `SolaHD by Appleton by Emerson`). Add other
   spellings of the same manufacturer to `ALIASES` when imported parts carry them, the name
   of the brand alone too (`SolaHD`): only the whole name in `MANUFACTURERS` is recognized.
4. Use that prefix in every new part number of the manufacturer (`HAG.HTG911H`).

The prefix folder holds at most 16 ASCII characters. Prefer letters and digits. Keep a
hyphen or a plus when the chosen code has one (`A-B`, `P+F`).

### Acquisitions, mergers and sub-brands

When one manufacturer acquires another, keep the prefixes of part numbers that are already
published. Renaming `MOE.…` to a new Eaton prefix would leave every project, EDZ, CSV and
JSON file that already names the old number behind.

Name an acquired brand or a sub-brand as `<Brand> by <Parent>`, including a multi-level
chain: `Allen-Bradley by Rockwell Automation`, `Moeller by Eaton`, `Tripp-Lite by Eaton`,
`SolaHD by Appleton by Emerson`, `Red Dot by ABB`, `Thomas & Betts by ABB`,
`Pass & Seymour by Legrand`.

A manufacturer code should identify one brand, so that a sub-brand stays distinct from
its parent conglomerate. Eaton also sells parts under its own name (for example
`ETN.2050A11G25`). The existing `tidy.rs` entries (`Allen-Bradley`, `Eaton (Moeller)`,
and both `Moeller` and `Eaton` mapping to `MOE`) are the current legacy entries; new
codes follow the convention above.

- Other spellings of the same manufacturer go in `ALIASES`. The published Moeller parts
  already carry `MOE`, so the legacy aliases `Moeller` and `Eaton` still map to `MOE`.
- A brand that is still actively sold under its own name gets its own distinct prefix.
  Merten parts of the bundled catalog are `MER.…`; Schneider Electric parts of that
  catalog are `SCH.…`. The same holds for Red Dot by ABB, Thomas & Betts by ABB,
  Pass & Seymour by Legrand, Tripp-Lite by Eaton, and SolaHD by Appleton by Emerson.
- Only parts genuinely published solely under the parent name use the parent prefix.
- Historical spellings of the acquired name still map through `ALIASES` to the code the
  parts use.

### Human-readable codes

OpenECraft keeps human-readable manufacturer codes such as `WAGO`, `SIE` and `PXC` in the
part number. A person reading a bill of materials, a CSV file or a parts folder sees the
manufacturer at a glance, and a contributor can check a prefix without looking up an
identifier. Opaque GUIDs would make a later rename of a code cheaper, and they would make
every part file harder to read. If a code ever changes, old forks and EDZ, CSV and JSON
files keep their historical prefix. Keeping the files readable and simple is the right
balance for now.
