# Symbols and libraries

The built-in symbol libraries (IEC, NFPA / JIC, GB, GOST, JIS, CH, fluid power, P&ID, single-line) and the symbol editor for own symbols.

## IEC 60617 symbol library

**IEC 60617 symbol library** (~330 symbols): relay coils (AC, latching, polarized,
timers, time switches, counters, over- / undervoltage relays), NO/NC/changeover contacts
(early / late, passing, on- / off-delay), push / pull / key / foot / selector switches
with spring return or latching and position diagrams, emergency stops with turn / pull /
key reset, cam / roller / pressure / flow / level / bimetal switches, inductive,
capacitive, magnetic and photoelectric sensors, fuses (LV HBC), fuse switches and
disconnectors, disconnectors and switch-disconnectors, circuit breakers, RCDs, motor
protection switches, overload relays, AC / DC / EC motors and fans, signal lamps,
luminaires (L, N, PE), beacons, sirens, indicating, recording and integrating meters, current transformers,
1- and 3-phase transformers (vector groups) and autotransformers, rectifiers and
converters, terminals, splices and line connectors, PLC inputs/outputs, potentials, interruption points, and
electronics: resistors, capacitors (also polarized), diodes, Zener and photodiodes, LEDs,
NPN / PNP transistors, N-channel MOSFET, thyristor, triac, NTC thermistor,
photoresistor, optocoupler and bridge rectifier.

## Installation plan symbols

**Installation plan symbols** (IEC 60617-11): 1-pole, two-way, intermediate, series and
blind switches, dimmer, push button, lighting outlet, wall light, recessed light,
spotlight, fluorescent and emergency luminaires, socket outlets with PE (single, double,
triple, with switch, splash-proof, CEE three-phase), junction box, device connection
outlet, data and antenna outlets, heating element, room thermostat, motor, fan, door
intercom, bell, smoke alarm, motion detector, window or door contact and distribution
board, each with one connection point for the cable at the top. Installation plan pages
draw a device with the plan symbol of its part (*Plan symbol* in the part's mounting
data, command `set_plan_symbol`, list `plan_symbols`), or the one of its kind.

## Symbol editor and libraries

Besides the IEC symbols there are NFPA / JIC
symbols (40: coils, timer coils, contacts, timed closing and opening contacts, overload
contacts, main contacts, push buttons, emergency stop, selector, foot, limit, float,
pressure, temperature, flow and proximity switches as NO and NC, breakers, disconnects,
fuses, pilot lights, horns, solenoids, control transformers, motors, resistors with the
zigzag and capacitors with the curved plate), fluid power symbols (ISO 1219: pumps, compressor, hydraulic motor, single and
double acting cylinders, 3/2, 4/2 and 5/2 valves, non-return, relief, ball and flow
control valves, pressure regulator, service unit, filter, accumulator, cooler,
gauge, tank, silencer), single-line / overview symbols (cross references to the device, not part of
the netlist) and black boxes / PLC boxes. National sets for China (GB), Russia and
the CIS (GOST) and Japan (JIS) carry the device letters of GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) and JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), so placed devices are numbered `-KM1`,
`-MCCB1`; they are drawn like the IEC symbols, which GB/T 4728 and JIS C 0617 adopt
(the ESKD proportions of the GOST drawings are not reproduced). The Swiss set (CH)
draws the terminal, the PE and N terminals and the terminal with four connection points
with a square outline instead of the circle; they keep the letter `X` and work like the
IEC terminals in strips, numbering and reports. Own symbols are drawn in the symbol editor
(lines, polylines, polygons, arcs, semicircles, rectangles, circles, texts, tag / label fields, connection points on the 4 mm
grid, function such as main function, contact, terminal, PLC point), or copied from a
built-in symbol; they are stored in the project and exchanged as library files.

A symbol can have **inputs**: parameters such as the number of outlets or USB, each with a
kind (yes / no, number, text), a default and the values it takes. In the symbol editor
connection points and graphics get a condition over them (`usb`, `outlets >= 2`): they are
there while it holds, and a preview shows any combination. The properties of a placed
symbol show its inputs as fields (command `set_symbol_inputs`). A change keeps the tag and
the wires; one that would take away a connection point with a wire is refused and names the
wire. The installation symbol *Socket outlet, 1 to 4 outlets* draws single to quadruple with
and without USB and IP44 this way. The check *Inputs of symbols* lists inputs without a value.

The project's list of standards decides how the shipped symbols are drawn (command
`set_standards`, also for symbols alone with `--kind symbol`): with `ch` in front every
terminal is drawn square, with `nfpa` the coils, contacts, push buttons, switches,
breakers, fuses, lamps, valves, resistors and capacitors take their NFPA drawings. The placed symbols stay as
they are, and their connection points do not move. A symbol the list does not draw is
drawn as IEC draws it, and the check *Items from standards further down the list* names
it; `pin_library_item --kind symbol` keeps one symbol in another standard. GB, GOST and
JIS draw like IEC; their device letters are the letter-code schemes GB/T 7159, GOST 2.710
and JIS C 0401. The Insert center no longer offers the old keys of the national sets and
of the NFPA symbols with an IEC twin (`gb_coil_km`, `ch_term`, `nfpa_no`): pages that
place them draw as before, and `adopt_standard_keys` rewrites them to the IEC keys and
puts their standard first, as long as the project uses one set only and nothing would be
drawn otherwise.

**US conventions** are off in a new project, which is metric. *File › New › New project
from template* has the option *US: inches, NFPA symbols and ladder rungs* (command
`adopt_us_conventions`): lengths, coordinates and new dimensions are given in inches
(project property *Units of measurement*), the panel layout shows inches, the NFPA symbols come before the other
standards and the pages without a frame of their own take the frame *Tabloid ladder
(NFPA)* (11 x 17 in). Its rows are rungs numbered after the page, down the left ladder
and then the right one: page 20 has the rungs 2001 to 2030 and 2031 to 2060, and cross
references and device numbers by position name the rung. In the plot frame editor,
*Ladder rungs* turns any frame into one, with the first rung (0 or 1) and whether the
numbers start with the page. The column strip and the row strip have a size each
(*Column / row strips*; `strip` and `row_strip` of `set_frame`), so the rung numbers get
room without a high column strip.

**A ladder at any place of a page** is placed with *Insert › Text › Ladder rungs* and needs
no ladder frame. It is a text that stands at each of its rungs, from the point clicked
down, and is selected, moved, copied and deleted as one. Its properties give the first
rung (any number, so a second ladder can count on from the first), the number of rungs,
the distance between them and whether the numbers start with the page; `{rung}` in the text
is the number. Cross references and device numbers by position name a symbol by the rung
to its left: of the ladders left of it, the nearest one that has a rung at its height counts,
each rung reaching half the distance to the next one. Beside, above and below all ladders
the plot frame gives the place as before. With ladders of 10 rungs, 20 mm apart, at the left
edge (from 1) and in the middle (from 11) of page 20, a coil right of the middle ladder at
its third rung is `/2013`. A ladder is no device: it has no tag and is in no device list.
Command line / MCP: `add_text` and `update_text` with `rungs` (how many; 0 makes it an
ordinary text), `rung_distance`, `first_rung` and `rungs_after_page`.

**Edit symbol** in the right-click menu of a placed symbol, or *Master data › Symbols* for
the selected one, opens the symbol editor on its definition: a change there shows on every placement of the symbol in the project.
A built-in symbol is changed on a copy: **Copy symbol into project and edit** in the right-click menu copies it into the
symbols of the project, draws the selected symbols with the copy and opens it in the symbol editor
(`copy_symbol_to_project`); they keep the function definition of the built-in symbol, so that checks, reports and
the simulation treat them as before. For all placements at once, the symbol editor lists the built-in symbols the
pages use: **Copy into project and edit all N placements** draws every one of them with one copy, one undo step
(`copy_symbol_for_all`); placements on released pages, on pages another user holds and on pages that a working section keeps stay as they are; the editor says before how many a section keeps.
**Import… › Drawing or image (DXF, DWG, SVG, PNG, JPEG)…** imports a drawing (DXF, DWG, SVG) or a picture (PNG, JPEG): a dialog
asks for its size (scale, width or height; the proportions stay) and whether it becomes a new symbol, named after
the file, or is appended to the open one. A picture becomes an image, 40 mm wide unless changed, a drawing its
lines, shapes and texts in the size of the file (an SVG drawing by its `width`, `height` and `viewBox`, without a unit
in pixels of 1/96 inch); the top left corner is the insertion point, and the connection
points are then set on it. The command `create_symbol_from_image` does the same (not for DWG) with a
size of its own and named connection points (`pins` as `VIN:0,8;GND:40,8`, in mm from
the top left corner, y downwards, on the 4 mm grid, each with a name and a point of its
own); it answers with what the symbol still lacks. The shapes of a
drawing keep their colours, line widths and line types. A picture
file may hold up to 4 MiB.
**DXF:** *Export… › The selected symbol as DXF drawing* writes the whole symbol for other CAD
programs: lines, outlines, circles, fills and texts with their colours and line widths, a dynamic
text and each row of an attribute block as a text such as `<LABEL>`, the connection points as
blocks `OEC_PIN` with fields and the bridges as lines of the layer `OEC_BRIDGE`; what no object of
a drawing holds, such as conditions, is kept in hidden fields. For a symbol with PNG or JPEG pictures a dialog
asks whether they are written as files beside the drawing or the drawing is one file with
placeholders. The dialog also offers the **grid points** around the symbol, to align connection points in the CAD
program: they are on the locked layer `OEC_GRID` and never read back. *Import…* reads such a drawing back,
also after it was changed in a CAD program, and the drawing of any other program as the
graphics of a new symbol; when the open symbol has objects, the editor asks whether to
append the drawing to it. A drawing may have up to 20 MB and 50,000 objects.
**SVG:** *Export… › The selected symbol as SVG drawing* writes the symbol for drawing programs and web
pages, its pictures in the file. *Import… › Drawing or image (DXF, DWG, SVG, PNG, JPEG)…* reads such a drawing back as the whole symbol, with
its connection points and settings, also after another program changed it. The texts beside a connection point are
its designation and its fields, and changing them changes the connection point: `DESIGNATION_SIDE` (`auto`, `left`,
`right`, `above`, `below`), `CONTACT_DIRECTION` (`all` or some of `up right down left`), `INTERNAL` (`yes`, `no`),
`FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`, `suction`, `leakage`, `measuring`,
`passage`) and `WHEN` (its condition). A copied group is a new connection point.
Inkscape shows the layers *Graphics*, *Bridges* and *Connection points*; a line on *Bridges* from one connection point
to another is a bridge. With *Grid points* the export adds the grid as a locked layer, which is not imported.
Of other drawings, gradients come as
outlines; transparency, filters and masks are not read.
A selected element shows **grips** like the shapes of a page: the corners and edge
middles of rectangles, the corners of images (the aspect ratio is kept), the ends and
corner points of lines and polylines, the ends and middle of an arc, four points on a circle for its radius. Its round
**turning handle** turns it in steps of 15° (1° with Alt held): graphics and images
about their middle, texts, fields and attribute blocks about their position. Width and
height of rectangles and images and the length of lines can be typed in its properties.
A rectangle, polygon or circle has an **outline** and a **fill** with a colour of their own; the outline
has a line width, can be dashed and, on a filled shape, be left out. While a drawing tool is chosen,
the properties are those of what it draws next; with several elements selected they show what all of
them have, and a change goes to all of them.
The right-click menu of the selection changes its place in the drawing order (**Order**) and lines it up
(**Align**, **Distribute**); while nothing is selected, the panel shows the properties of the symbol itself.
A **part picture** (tool *Part picture*, two corners of its area) holds the place of the
product picture of a part of the device, as a field holds that of a text: the picture of
its main part, of the part at a position of its parts list or of the part of the
function. The picture fills as much of the area as its aspect ratio allows, centred and
upright, so that one symbol shows any part on an overview, network or bus page; a part
without a picture shows the fallback image chosen for it, or nothing. It is drawn on the
page and in the PDF and SVG exports (a DXF export has its frame) and follows a new
picture of the part at once.
A placed symbol of the library (an own or an imported EPLAN symbol) can be drawn larger
or smaller: **Scale** in its properties (or `update_symbol` with `scale`, 0.1 to 10)
scales its graphics and connection points, while its texts keep their size, so that
imported symbols fit the drawing; the wires at its connection points follow.
A placed symbol can be **replaced** by another symbol of the library: **Replace symbol…**
in the right-click menu of the selected symbols, or the button beside the name in their
properties, opens a picker with a preview of every symbol that fits, those of the same
category first and, unless switched off, those with as many connection points and of the
same function category (contacts for a contact); symbols with more connection points
and retired ones are not offered; a search with `*` and `?` narrows it, a double click or Enter replaces, all selected
symbols in one undo step (`update_symbol` with `symbol`, `list_symbol_replacements`
lists the symbols that fit). Its device tag,
designation (PLC address, terminal number), function text, connection point
designations, placed properties and parts stay, and the wires at its connection points
follow those of the new symbol in their order. A symbol of the library takes the scale
of the old one, unless its key gives another (`user:x@0.5`). Connection points the new
symbol does not have leave their wires open; a function definition that does not fit
the new symbol is cleared. Potentials, interruption points, junctions and graphics are
only exchanged with symbols of their own kind, since their designation names the net;
device boxes and symbols whose own library symbol is missing are not exchanged.
A symbol that is not to be used any more is **retired**: **Retired: not offered for new placements** in its
properties in the symbol editor (command `retire_symbol_definition`, with `retired` false to offer it again). The Insert
center, its favorites and Replace symbol leave it out, also when its exact name is searched; the symbol editor still
lists it. The pages that place it stay as they are and are copied and pasted, a command that names its key places it, and
so do the parts and macros that use it. `list_symbols` names it only when asked for its exact key or name, with `retired`. A symbol retired in the
master library is retired in a project with the next sync; its own copy of it (*Duplicate*) is not retired.
**Delete** in the symbol editor removes a symbol that is not placed (command `delete_symbol_definition`). When parts of the
project name it, by a function, as their own symbol or on installation plans, the editor lists them first and asks; the
command lists them in its answer (`parts`). The parts keep the key, and the built-in symbol of the kind stands in. A new name
(`rename_symbol_definition`) changes nothing on the parts, which name the symbol by its key.
**Replace all N symbols of this type** in that picker replaces every placement of
that symbol type in the project instead (a scale factor is passed over), each
keeping its scale, in one undo step (`replace_symbol_for_all`); placements on released pages, on pages
locked by other users and on pages that a working section keeps stay as they are; the picker says before how many a section keeps.
Without selecting anything on the pages, the pane **Bulk replace symbols** (ribbon
**Master data**, group **Symbols**, or **View › Panes**) lists every symbol placed in the
project with the number of its placements (`list_symbol_types`). Choosing one lists its
placements by page with their device tags and function texts, all checked: **None**,
**All**, **Current page only** and the box of a page change that, **Show** turns to a
placement. The symbols that fit all of them are offered as in the picker, and
**Replace N symbols** draws the checked placements with the chosen one in one undo step;
placements on released and generated pages and on pages locked by other users are
counted and stay as they are.
**Place in another representation** (right-click menu of a selected symbol of a device, or
the ribbon beside **Replace symbol…**) draws its function once more: the next click on a
page places the single-line symbol of a multi-line one (or the other way round), on an
overview page the function's own symbol. The new symbol shows the data of the function
(`place_function`); a refusal (a type drawn already, a page that does not allow it) is
shown.
The value of a row of an attribute block can be computed: a **block property** of the
project has a format. **Format…** (in the row of the attribute block, in the **Property
database** or on the ribbon) edits it as text or, on the tab **Elements**, as a list of
its parts and variables: each row has its field, a property picker for a property, and
buttons to move or delete it; **Add property** adds a property as a new part, and
**Add** offers texts, functions, conditions, a **Separator text** (in a join) and
variables. Errors and the estimated steps show as it changes; one save is one undo
step.

A format can also define a **list**, such as the I/O points of a card or the connection points of a device: it begins
with `each point in connection_points`, and every further line is a part of an entry (`name: point.name`). Every entry
then has texts of its own (`user.points[2].name`). The property grid shows the list in one line that opens to its
entries, and **Place all** under **Property placement** puts all texts beside the symbol in rows. The tab **Gallery** of
the **Property database** has premade formats, such as a PLC I/O table, a PLC I/O list or the wiring of a device, with a
preview; one is part of the project only after **Add to project**.

The tab **Property definitions** counts where each user property is used and filters the list to the used, unused or
deprecated ones. **Find where used** lists the objects with a value and the formats, library items, settings and
revisions that name the property; **Show** goes to an object on its page. **Remove unused** removes exactly the
properties nothing uses, in one undo step; one in use cannot be deleted. A property marked as **Deprecated** keeps its
values and shows them, but is no longer offered for new use.

The function text holds only what was typed. **Automatic function text** shows that text and, where none was typed, what a
format gives; without a format it is the path function text of the column. **Format of the automatic function text** is
set for the project, in a function definition or for one function. With `connection_points.signal_target` it follows the
signal through terminals, plugs and interruption points, also to other pages, to the first device that breaks it: a PLC
input then shows the text of its sensor. `enter_automatic_function_texts` enters the texts where none is typed, so that
they stay when the circuit changes.

The symbol editor shows the entries of a list too: pick one for a row of an attribute block, and **Repeat** copies the
selected texts, frames and lines for the following entries, as for the I/O points below. **Position as a cross
reference** is the location of a function as short as a cross reference on the page that shows it (`/4.2`).

The symbol of a PLC card or an overview of it can show the I/O points of the device: **I/O point address [n]**, **I/O
point description [n]** and **I/O point location [n]** are the address, the function text and the cross reference of
the n-th point, sorted by address. They follow the points, where the values are changed; a number the card has no
point for shows nothing. A symbol with all channels of a card on it shows the address and the comment of its n-th
channel instead, without a location. The location is a link to the point: Ctrl + click in the editor, a click in the
PDF. **Add I/O point texts** (right-click menu of the symbol editor) places the three texts of the next point. With
them selected, **Repeat** under **I/O points** copies the selection, frames and lines too, for the number of points
and at the distance given.

## Contributing a symbol

The shipped symbols are library files in the source code, one JSON file per symbol in the folder of its standard:
`crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` or `general`). At run time they are read only; a
project changes a copy of them. A new shipped symbol is one such file, its item number and the translations of its
name; it needs no Rust change:

1. Draw the symbol in the symbol editor of a project and check it there (connection points on the grid, function,
   identifying letter).
2. **Export as shipped symbol…** under its properties: choose the standard, the key (default: the key without
   `user:`), the category of the Insert center and, for a device, the function template (default: that of the
   built-in symbol it copies), then **Export…**. The file is the one a project folder writes for the symbol under that
   key, without its library and sort key.
3. Put the file into the folder of its standard. The order file `symbol.order.json` beside it may stay as it is: a
   symbol it does not list comes after the listed ones.
4. `cargo run -p openecraft-model --example number_items` gives the symbol its frozen item number, a line appended to
   `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Add the name of the symbol with its German, French and Spanish translation to a catalog file
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) and run `cargo run -p openecraft-i18n --example tidy`.
6. Open a pull request with these changes; `cargo test` checks the file (canonical, named by its key, in the folder
   of its standard), its number and its name.

The command line does the same:

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

A key a shipped symbol has in other standards gives another drawing of it in the chosen standard, as the square Swiss
terminals of `ch` are: it keeps the connection points of the key (the same designations in the same places), its
function template and its class, so that a project that changes its standard keeps its wires, and it keeps the item
number of the key. Refused are a key the chosen standard draws already, in `general` a key another standard draws
(General holds the symbols no other standard draws), an old key of a national set or of NFPA, a symbol with problems
the editor shows, the category *User symbols* and a device symbol without a function template.

The files are the only source of the shipped symbols: a shipped symbol is changed in its file, and its name is
checked against the catalog and the fonts from there. The old keys of the national sets and of NFPA (`gb_coil_km`,
`ch_term`, `nfpa_no`) are listed in `symbol.aliases.json` beside the folder of the standard whose drawing they name.
