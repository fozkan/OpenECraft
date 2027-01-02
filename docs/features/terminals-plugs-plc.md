# Terminal strips, plugs, PLC and marking

Terminal strips with multi-level terminals and accessories, plugs, PLC cards with the exchange to PLC programming tools, and the markers for the workshop.

A new terminal joins the strip of the terminal placed or selected last with the next number; without one it starts a new strip with number 1 at the next free tag (`-X2` when `-X1` exists), named by the device tag format of the project.

With a **search direction** (Left, Right, Up or Down) a new terminal instead joins the strip of the nearest terminal in that direction from where it is placed, and a contact or other function without a tag of its own takes the tag of the nearest device with its letter; where none lies that way it starts a new strip or device, and while it hangs on the cursor it shows the tag it will take or `-X?`. The project sets it with the setting *Search direction of strip and tag adoption* (`set_setting search_direction Left`, also at the company, workstation or user level), a page overrides it with the property of the same name (`set_properties` with `page.search_direction`; empty: as the project). Without one, terminals and contacts join the strip or device placed last as before. An adopted tag is derived again when the function is moved: dropped in the row of another strip a terminal joins that one, with the next free number where its own is taken. A typed tag is its own and stays; *Adopt tag* in the properties (`adopt_device_tag`) goes back to the adopted one. Terminals of multi-level blocks keep their strip, PLC points their card. In a device box a function adopts only from the functions in the same box, else the tag of the box. The property *Search direction of tag adoption* (`function.tag_search_direction`) lets one function look across the direction of its page (*Across*: up instead of left, down instead of right) or take its tag from device boxes alone (*Boxes only*). Shift held at the end of a move (*Keyboard shortcuts…*; `keep_tags` of `move_items`) leaves the tags as they are. The check *Adopted tags* (`tag_adoption`) names functions that find no neighbour, and those whose neighbour has another tag now.

## Terminal strip editor

Terminal order (move up / down, sort; `move_terminal` puts a terminal before another, and a new terminal takes its place among its neighbours by designation), renumbering 1 … n,
**jumpers** (bridged terminals share their potential), spare terminals (in the terminal
diagram and the BOM);
every terminal has its part: PE terminals take the strip's part with the tech data
`Terminal type: PE`, all others its feed-through part (bill of materials, panel
length of the strip, connection points per terminal); **automatic accessories**
from the tech data of the terminal parts (`End bracket: …`, `End plate: …`,
`Jumper: …` with jumper parts `Poles: n`; an end bracket part in the strip's parts
list, product group `End bracket`, takes the place of the one of the tech data, wherever it stands in the list): an end bracket at both ends, an end
plate after the last terminal of each part, plug-in jumpers of the shortest
fitting length (cut if longer, teeth broken off at terminals in between) – in the
bill of materials, the terminal diagram, the panel layout (2D / 3D) and the check;
the terminal strip window shows the strip on the rail with its jumpers and has a
switch for the automatic accessories.
**Multi-level terminals**: a terminal on level 2 or higher sits on the block of the
terminal before it (one part per block, tech data `Levels: 2`); the terminal
diagram lists every level, the rail layout and the bill of materials count blocks,
and the check reports more levels than the part has. In the panel layout a terminal on an upper level is wired to the connection points of its block, also with a designation of its own. The level can also be set on the terminal symbol itself (`set_terminal` with `id`, the
symbol id from `get_strip`; a terminal number such as `3@2` in the terminals table, the
properties, the terminal strip window, `set_properties` or the label of `place_symbol` /
`update_symbol`; the field *Terminal level* of the properties; or the `level` field of
the symbol in the project file), so that terminals with the same designation on several
levels, as on drawings where every level of a block is called `3`, stay terminals of
their own: each is its own terminal in the netlist under its key (`3@2` for level 2), the
strip lists it on the block of its designation (one designation, one block; a block
drawn only on its upper levels lists only those), and the references (connection list,
terminal connection diagram, terminal diagram, KiCad netlist, search, terminals table)
call the upper ones `-X1:3@2`. Only `@1` to `@9` right after a designation is a level, `@1` taking a level of the
symbol's own back to 1; a label such as `1@0` stays as it is, and a bare number is the label, as it always
was. The terminals table, `set_properties` and the properties show the key, and what is
written there is the key: a bare number for a terminal with a level of its own takes it
back to level 1. The designation of a terminal (its label, *Designation*, the label of
`update_symbol`, the terminal column of the terminal strip window) keeps a level of its
own, checked as a key is. In the terminal strip window and the properties a terminal
number with `@` is taken with Enter or when the field is left (Escape gives it up), and
the level field hands its level over when dragging stops or the field is left. A
designation takes its levels either from the strip or from its symbols; a change that
would mix them, or a change of level that would give two symbols one key, is refused
with the reason, and only terminals on schematic pages have levels. The check reports a
designation with levels from both places, a block with two terminals on one level and a
level in the project file that is not 1 to 9 (it counts as no level, as 0 does; one that is
no whole number up to 255 is left out when the project is saved). A jumper is a
chain of links between terminals: it bridges exactly the terminals it links, also on one
level across blocks, and stays on them when they get another designation, level or place;
deleting a terminal in the middle of a jumper joins its neighbours. In the terminal strip window and the field *Terminal level* a terminal whose
designation another terminal of the schematic has too gets the new level on its own
symbol, so that terminals placed as `3`, `3`, `3` become the levels of one block one
by one (a further placement of a terminal is the same terminal); a designation with
levels on its symbols gets it on the symbol of the row, any other by the strip, as
before. A designation that has its level from the strip keeps it there: level 1 takes
it back first. Renumbering and copying a block keep its levels under one number, and the
revision list names a changed level. A strip placed whole in the panel layout takes the
length of its blocks after a change of level (`set_terminal`, `set_properties`, `place_symbol`,
`update_symbol`, the terminal strip window, the properties, the terminals table) and after `set_strip` with `order` or `spares`,
`renumber_strip`, a new designation, the number of spare terminals and the moving, sorting and renumbering of the terminal strip window
(accessories leave it as it is). In
the panel layout the upper levels land on the connection points of their block (parts
have no points per level), and a wire between two levels of one designation is treated
like one between two terminals of the strip. **Jumper kinds**: plug-in
jumpers (tech data `Jumper`), saddle jumpers (`Saddle jumper`) and wire jumpers (any
level, no part); plug-in and saddle jumpers must stay on one level. **No wires where a jumper is**: terminals on a jumper (other than a wire jumper), on
a busbar or on the mounting rail are connected already, so a line drawn between two of them is
listed in the connection list as that jumper and not wired, cut or marked, and a chain of devices
takes no second wire to them; a cable core stays a core. A wire between two terminals of one strip (a wire jumper, or a line without a jumper) is wired: it is in the wiring checklist with its length, as a link of the strip that is not laid through the ducts. Commands:
`list_strips`, `add_strip`, `add_spare_terminal`, `get_strip`, `set_terminal`, `set_terminal_part`, `set_jumper_kind`, `jumpers_from_drawing`, `set_strip`,
`move_terminal`, `set_terminals_open`, `swap_terminal_sides`, `move_terminals`, `sort_strip`, `join_terminals`, `split_terminals`, `optimize_terminals`, `set_main_terminals`, `set_area_part`, `list_area_parts`, `number_terminals`, `list_member_numberings`, `set_member_numbering`, `renumber_strip`, `renumber_jumpers`.

**Jumpers from the drawing** (strip window, *Lines drawn between terminals*): a line drawn between two terminals of one strip that stand side by side on one level and have the same part becomes a saddle jumper, a plug-in jumper or a busbar with *Make jumpers of the lines* (`jumpers_from_drawing`). The window names every line that stays a wire and why: other terminals or an end plate between the two, different levels, different parts, or a terminal that does not take this kind of jumper. The lines stay in the drawing and are then listed as that jumper.

**Part of one terminal**: a terminal can have a part of its own instead of that of the strip. On the *Parts* tab of a terminal *Applies to* says whether a chosen part is for this terminal, the selected terminals or the whole strip, and *Back to the part of the strip* takes the terminal's own part away; several selected terminals show the same card. The other terminals keep their part, except that terminals without any part take the first one the strip gets, which a message says. A part that is no terminal, such as an end bracket, an end plate or a jumper, is refused. Command: `set_terminal_part`, with `terminals`, `ids` or `whole_strip`, and `part` (without it: the part of the strip again).

**Terminal diagram: wiring, busbars, colours.** Beside every device of its potential the
terminal diagram names the devices wired directly to each side with cable and core
(*External wired*, *Internal wired*), the conductor (*Conductor kind*: `L1`, `L2`, `L3`,
`N`, `PE`) and the kind of its jumper (*Jumper kind*, as a code: `plug_in`, `saddle`, `wire`, `busbar`, `rail`). The graphic reads these columns; the table form leaves them out unless the report form names them; a terminal wired from a circuit breaker
gets the outer conductor of its pole, and every N of a residual current device keeps
its own potential name (`N.FI1`). The devices named are links to their page, in the blue
of cross references. By default only the devices wired directly are named: in the page
properties *Only the devices wired directly* switched off names all devices of the
potential, *Jumper numbers* switched off hides the numbers of the jumpers, and with
the graphical form *Conductors in the colours of IEC 60445* draws L1 brown, L2 black,
L3 grey, N blue and PE green and yellow; without, everything is black as printed and
loses nothing, as the conductor is written at every terminal. The jumpers lie on the
terminal boxes, every kind by its shape (busbar and mounting rail a thick bar, plug-in
jumper a bar, saddle jumper a double bar, wire jumper dashed), with a legend.
**Busbars**: the jumper kind *Busbar bridge* (`set_jumper_kind kind=busbar`) is the bar
N or PE terminals of a distribution board sit on – one level, PE terminals allowed, no
jumper part; an interrupted N busbar is one busbar per section. A busbar touches every
terminal it lies on: one passing a terminal that is not on it is reported by the check of
the strips; the bill of materials counts its length in metres (tech data `Busbar` of the
terminal part: the busbar part, the widths of the terminals its length). Jumper
numbers are not stored: the chains are numbered 1 … n in strip order by themselves, so
*Renumber jumpers 1 … n* in the strip window (`renumber_jumpers`) changes nothing. **PE over the mounting
rail** (strip window, `set_strip pe_rail=true`): the PE terminals of the strip contact
the mounting rail and are connected with each other and with those of the other such
strips of the same board (the cabinet they are placed in, else their tags without the
last product aspect: `=HV+HWR-XPE`, `=HV+HWR-X1`: board `=HV+HWR`); the diagram
names them *mounting rail*. The check *Wires at terminal clamps* gives a hint when more
than one wire ends at one clamp of a terminal whose part tells nothing about its clamps
(a terminal with more connection points, a jumper or a twin ferrule is wanted). The
symbol *Terminal with four connection points* has two clamps on each side: one wire at
each, the terminal diagram names both wires of a side.

**Findings of a strip**: the terminal strip window lists what the project check found about the terminals of the strip, jumpers and levels that do not fit among them; a click leads to the terminal. While the findings are of an earlier state the window says so, and *Check this strip* brings those of this strip up to date. On the command line and MCP: `check` with `device` and the tag of the strip.

**Open and closed terminals** (strip window, *Open terminals* / *Close terminals* for the marked rows; `set_terminals_open`): a disconnect,
switching or fuse terminal can be open. Its two sides are then separate nets: when a wire is highlighted,
in the strip, plug and PLC windows, the tables, the plug pin-outs and the reports and report definitions about
the same things. **What names something stays**: wire numbers, colours and cross-sections, the potential written at a wire on the sheet and the tags
of a PLC export do not change. The potentials window, the simulation, the inspection and the exchange files see the terminal closed. The drawing marks it with a cross, the terminal diagram with *(open)* after the function text.
**The calculations reckon with it closed**, as in operation: protection, cable sizing, loads, short circuit, selectivity and the circuits of
the installation. Their reports name the opened terminals in a row of their own, and the project check lists each of them.

**Type of a terminal** (property *Terminal type*: feed-through, disconnect, fuse, switching, diode, PE, N …): the strip window has it in
the column *Type*, the terminal diagram in *Terminal type* when the report form names it, report definitions over terminals as `type` and
`get_strip` as `type`. Where none is entered it comes from the symbol (PE, N, disconnect and fuse terminals), else from the tech data
`Terminal type` of the part, else it is a feed-through terminal. The strip check also names a terminal whose connection points are connected inside
it but have different potential types (attribute `potential_type` of the points).

**PLC address behind a terminal or pin**: the terminal diagram and the plug diagram have the column *PLC address* with the addresses of the PLC points a terminal or pin leads to, also through further terminals, jumpers and plugs. The table form shows it when the report form names it; report definitions over terminals and plug pins have it as `plc_address`. Supply potentials name no address.

**Terminals drawn in pieces** (right-click menu of a terminal, *Place in another representation*, then a click on a schematic page; `place_function`): the new symbol is a piece of the same terminal. It is wired where it stands and is joined to the potential of the terminal, so a potential is at hand on every page without interruption points. The strip, the reports and the bill of materials have one terminal, with the devices connected at all its pieces; the designation is that of the terminal, and a new piece shows the next connection points of the part that are free (function template, *Connection designations*); they can be changed in the properties. The strip check names a connection point drawn twice and one the part does not have. The cross references lead from the terminal to its pieces and back. The tool stays for the next piece while the part has connection points that are not drawn yet; `distribute_terminal` draws all of them in a row, or a given number of pieces. An open terminal parts its pieces like its own sides, and every piece is drawn open. When the terminal is deleted, a piece takes its place. `get_strip` lists the `pieces` of each terminal.

**Optimising pieces** (strip window, *Optimize pieces…*; `optimize_terminals`) collects the drawings of a strip that are connected with one another into complete terminals: until as many connection points are connected as the part has. These points get the designations of the part. It works on the marked rows, also on terminals drawn once, or on all of the strip that are drawn in pieces. Normal, N, PE and shield terminals can get a part each; without one they keep theirs. With *Keep the terminal designations* only terminals of one designation are put together and none is taken apart; without it all are collected anew and numbered: ten connected drawings and a part with four points give terminals 1, 2 and 3. No potential is parted: where one terminal becomes several, they get a jumper. Without other settings the designations, the connection point designations and the order of the strip stay; *Put connected terminals side by side* changes the order, for PE terminals only when asked. Levels of a multi-level terminal, open terminals, terminals placed by themselves in the panel layout and those on released pages stay as they are and are named with the reason. Terminals wired to different channels of safety functions, or to one and to none, are never put together, nor is an open one with a closed one. The dialog lists what will change before it is done, `dry_run` does so for the command. The nets before and after are compared: a run after which a potential would be parted or two would be connected is refused and changes nothing.

**Numbering by rule** (strip window and plug window, *Number by rule…*; `number_terminals`, `number_plug_pins`): start value, step, prefix and suffix, the sequence (in the order shown, page by page, level by level, by external cables and their cores) and what becomes of designations with letters: they stay, keep their letters with a new number, or give way to the number. One number per block turns the levels `7`, `8a`, `9b` into `1`, `1a`, `1b`. N and PE terminals can stay, with or without a number left out for them. Only marked rows, or only designations with a `?` in place of a number, can be numbered; the numbers of all others are left out. The window lists every change before it is made. Jumpers and blocks stay on their terminals, everything keeps its place unless sorting is chosen, and the pins of a coupled counterpart plug follow, so that they still mate.

**Designations of the parts** (*Designations of the parts*; `by_part` of the commands) gives the terminals the designations the function templates of their part name (part, *Functions*, column *Terminal*): in an area the templates of its part, else those of the first terminal part of the strip that names any, one after the other in strip order. Pins of a plug take the connection designations of the pin functions of its housings. A terminal without a named template stays as it is; when two areas would give the same designation, the numbering is refused and the rows of one area can be marked. The import of EPLAN parts brings the designations along.

A rule used again is kept as a **numbering scheme**, a library item with a name: *Save scheme* in the card, *Scheme* takes one (`set_member_numbering`, `list_member_numberings`; `number_terminals` and `number_plug_pins` with `scheme`, the other parameters given change its rule). It serves strips and plugs alike, a standard of the project can bring it, and saving or removing one renumbers nothing.

**Moving and sorting** (strip window and plug window): the arrows of a marked row move all marked rows one place, with the gaps between them; *Marked rows to the start* and *Marked rows to the end* put them together (`move_terminals`, `move_plug_pins`). *Sort* orders the strip or plug once by designation, page by page, by the external cables and their cores, by jumpers, so that the terminals of a jumper stand side by side, or by number (`sort_strip`, `sort_plug_pins`). The levels of a block stay together, a move is one undo step, and nothing is renumbered.
**Reports of a strip** (strip window, *Reports*; `set_strip left_out_of=…`): a strip can be left out of the terminal diagram, the terminal connection diagram, the terminal strip overview or the terminal line-up, each by itself. It stays a strip everywhere else: on the rail, in the bill of materials, in the netlist and in the checks. Report blocks lose the pages of a strip left out with their next generation. Report definitions of your own over terminals, terminal strips and strip elements show every strip; the name `listed` (`terminal.listed`, `terminal_strip.listed`, `strip_element.listed`) tells whether the built-in report shows it, also as a filter.

**Joining and splitting levels** (strip window, *Levels* for the marked rows): marked terminals become the levels of one block, or of blocks of two, three or four levels; ten terminals in fours give two four-level terminals and two single ones. The first terminal is at the bottom, or on the top level with *First terminal on the top level*. A block joins with all its levels, *Split into single terminals* puts them side by side again; designations and jumpers stay. Levels that share a designation are numbered before they are split. Commands: `join_terminals`, `split_terminals`.

**Main terminals and areas** (strip window, *Make main terminals* for the marked rows; `set_main_terminals`): a main terminal begins an area of the strip that reaches to the next main terminal, a device on the rail that can have a part of its own (*Strip on the rail*, the list of areas; `set_area_part`). The part counts once in the bill of materials, and the terminals of the area fill its function templates in strip order: one per terminal function, or one per level of a part with a single one. A terminal beyond the last template has no part, is named by the check and never takes one of the next area; `get_strip` lists the areas with what is open. *Choose a part…* in the list of areas opens the part selection with the terminal parts that fit: a template for each terminal of the area with enough connection points, and PE for a PE terminal (`list_area_parts`). With *Take over the connection point designations* (`designations` of `set_area_part`) the terminals get those of the templates they fill; one with another number of points keeps its own. What stands before the first main terminal, and an area without a part, has the parts of the strip. A block stands in one area, so only its first terminal can be a main terminal. Without *Use main terminals* (`set_strip` with `main_terminals`) the strip is one device with its own parts.

**Same wire number on both sides** (strip window, `set_strip same_number=true`): the
terminals of the strip are feed-through terminals for the wire numbers. When the
connections are numbered, the wires on both sides of a terminal get one number, that of the
first of them; a number set by hand on one side is taken by the others. With *One number
per wire (between two connection points)* a side looped on to another wire keeps its own
numbers. The check *Cables and wire numbers* warns when the sides carry different numbers,
e.g. after the option was switched on and before the connections are numbered again.

**External side at the bottom** (strip window, `set_strip external_side=bottom`): the upper side
of a terminal is its external one in the terminal diagram and the terminal connections. For a
strip drawn between the devices of the cabinet above and the field below it is the lower one.

**Swapping the sides of terminals** (strip window, *Swap sides* for the marked rows;
`swap_terminal_sides`): the external and the internal side of these terminals are the other way
round than their strip says, e.g. for a terminal whose field cable arrives from the other side.
The terminal diagram, the terminal connection diagram and the order by external cables follow, and
the window marks such a terminal. A second time takes it back; the drawing stays as it is.

**Connection point designations** of a terminal (e.g. `a` / `b`, `a` … `d` on the
terminal with four connection points) are entered in *Properties › Connection points*
and drawn at the ends of its leads, placed like those of other symbols; the reports and
lists name a connection point with a designation after the terminal number (`-X1:3:a`),
one without as before (`-X1:3`) (#796).

## Plugs

**Plugs** (*Devices › Plugs…*, symbol group *Plugs*): pin and socket (mated pair, two
connection points), male pin and female socket (one each); tag = plug (`-X10`),
designation = pin. Male and female pins of the same designation are mated: the
potential passes through, the two sides are separate connections (wire numbers,
cables). A plug can be coupled to a counterpart plug with another tag (`couple_plugs`, `uncouple_plugs`; `get_plug` names the
counterpart): their pins of the same designation mate in the same way, and the check reports a counterpart that is no
plug, is gone or is not coupled back. Pins are numbered per plug when placed; the plug window and the *plug
diagram* report list the pins in plug order (`move_plug_pin`, `move_plug_pins`, `number_plug_pins`, `sort_plug_pins`; a new pin takes its place by designation) with the socket side, the pin side and
the potential; parts with `Plug pin` functions give the pin count (unused pins are
listed as spare). The check reports pins placed twice and more pins than the plug
parts have; the KBL export names the housing part of plug connectors with all
cavities of the part.

**Counterpart with another tag.** Choose it under *Counterpart* in the plug window (*none* uncouples it) or with
`couple_plugs`. The plug of a device has the tag of the device before its own (`-A1-X1`) and mates a connector such as
`-X5` in the same way. Each pin shows the tag of the counterpart and the place of the pin it mates with (`-X5 /2.4`), a
link in the editor and in the PDF. A pin that the definition of the counterpart has and no page shows is named by the
tag alone; a pin without a partner shows nothing. In a row of pins the first one names the counterpart, like the
tag, and the others show the place alone (`/2.4`).
The display and the look of the reference follow the settings of the other cross references. Male and female pins of one
tag show none.

**Definition of a plug.** A plug can be defined before any of its pins is placed: enter its tag under *New plug*
in the plug window (`define_plug`), or press *Define* for a plug that has placed pins, which the definition takes
over. The definition says whether it is a plug, a coupling or a receptacle, whether its pins are male, female or both,
and holds a function text and the pins (`add_plug_pins`, `remove_plug_pins`, `rename_plug_pin`). A housing added to it
brings the pins of its function definitions; its `Gender` gives their side. The pins without a symbol are listed as not
placed in the plug window, in the strip and plug navigator and under *Unplaced*: click one or drag it into the page. A
pin placed with the tag of the plug takes the first of them that fits, otherwise it is one more pin of the plug.
Deleting the last placed pin leaves the plug; deleting the device removes it. A copy of a pin is a new plug with the
whole definition; a pin that was cut fills its place again.

Contacts are parts on single pins (`set_plug_contacts`, or the column *Contacts* of the plug window). The parts list counts
the housing once and each contact once per pin, whether the pins are placed or not. Plugs defined with pins of the same
side, both male or both female, cannot be coupled, and the check reports more defined pins than the housing has. Plugs
without a definition work as before. *Delete* in the plug window (`delete_device`) deletes the plug with its symbols and parts.

**A line for each side.** The plug window lists each side of a pin in a line of its own, male and female, with the
housing, the contacts, the target, the potential, the cable core and the function text of that side; the pins of a
coupled plug stand beside those of the plug. *Contacts* in a line sets the contacts of its side (`set_plug_contacts`
with `side`); those of the other side stay. A contact set for both sides is listed on the side its `Gender` names,
without one on the male side, and is counted once. *Columns* chooses the columns, and *Add property* a property of the
pin or the plug as one more. The choice is stored with a view of the project (`plug_sides`), as one undo step: a
built-in view is copied into the project first. A property of the pin is empty for a side without a symbol.

## Connector pin-outs and flat cables

**Pin-out** (plug window, export *Connector pin-outs (SVG)* `pinouts`, command
`get_pinout`): the mating faces of the pin side (male) and the socket side (female, the
mirror image) with every pin of the plug's part at its place, filled with the colour of
the wire or cable core at the pin (spares empty), the coding key and a pin table with
potential, targets and cable cores; hovering a pin shows its details, a click shows
its symbol. The face comes from the technical data of the connector part:
`Pin layout: circle 4` (pins on a circle, pin 1 right of the key at the top, counting
counter-clockwise on the male face as in IEC 61076-2-101), `circle 7+1` (centre pins
last), `circle 9+3` / `circle 11+5+1` (an inner ring, then the centre), `row 8`,
`zigzag 10` (two rows, odd pins above even pins: IDC), `grid 2x5` (numbered row by
row), `cols 20x2` (numbered column by column), `dsub 9`, each optionally `+PE`; for any
other face the pin centres in mm: `points -3.5,2 3.5,2 0,-2` (rectangular face) or
`round 0,9 -8,-3 8,-3` (circular face with key). `Pitch`, `Coding` and `Gender` (`male`,
`female`, `hermaphroditic`) complete it. Numbered pins of a smaller part sit at their
number (M8 3-pin: 1, 3, 4); plugs without a layout are shown in a row.

The catalog has, each male and female:

| Family | Parts |
| --- | --- |
| Sensor / actuator | M5, M8 (3 – 8 pins), M12 A, B (PROFIBUS), D, X (10 Gbit/s Ethernet) and the power codings S, K, T, L, 7/8" (3 – 6 pins) |
| Circular | M16 after IEC 61076-2-106 (3 – 24 pins), M23 signal (12, 17, 19 pins), M23 and M40 servo motor power connectors, GX12 / GX16 / GX20 aviation connectors |
| Valves | DIN EN 175301-803 forms A, B and C, 2 + PE and 3 + PE |
| Rectangular | heavy duty inserts of the A, D, E and Q series with PE, D-sub 9 – 37, DIN 41612 type C (32, 64, 96), PLC front connectors (20, 40) |
| Board | IDC sockets and box headers 10 – 64, single row 2.5 mm, dual row 3.0 and 4.2 mm, pluggable terminal blocks 3.5 / 5.08 / 7.62 mm |
| Data | RJ11, RJ12, RJ45, BNC |
| Mobile machines | sealed DT type (2 – 12 pins) and 1.5 mm system (1 – 6 pins) |
| Power | CEE IEC 60309 16 / 32 / 63 A with 3, 4 and 5 poles, appliance couplers IEC 60320 C5 – C20, Schuko, BS 1363, NEMA 5-15, L14-30, L21-30, installation plug connectors (3 – 5 poles), PV connectors, battery connectors (hermaphroditic, 50 – 175 A), safety banana connectors, thermocouple connectors |

**Flat cables** (`Cable form: Flat` in the cable part: ribbon cables 10 – 64 cores with
pitch 1.27 mm, flat cables for festoon systems): `connect_flat_cable` makes the wires at
one side of a plug cores of the cable, pin n taking core n. Ribbon cables (flat cables
with a `Pitch`) show grey cores with core 1 red on the faces. The check *Connector
pin-outs and flat cables* reports pins the plug's part does not have, cores of a flat
cable on an IDC connector (`Termination: IDC`) that land on another pin and flat cables
with another core count than the IDC connector has pins.

## Strip and plug navigator

**Strip and plug navigator** (navigator tab *Strips / plugs*): the terminal strips with
their terminals in rail order (levels of multi-level blocks) and spares, the plugs with
their pins and targets and the unused pins of the plug parts; a click shows a placed
one, spares and unused pins are dragged into the page. The button beside *Terminal
strips* (or **New terminal strip…** in Devices › Terminals and in the strip list of the
terminal strip window) makes a strip without terminals; **Add a spare terminal** in the
menu of a strip adds one at its end, ready to be dragged into the page.

*Show as list* beside *Plugs* lists the sides of the pins of all plugs instead of the tree: the box above it filters
them, a click on a header sorts, *Columns* chooses the columns, and *Choose view* takes another view of the root
`plug_side`, with a filter, sorting and groups of its own. The list and the plug window show the same columns.

**Terminals by a pattern** (**Generate terminals…** in the menu of a strip in the navigator and in the terminal strip window; `generate_terminals`): the designations of the first terminal, separated by commas and with the bottom level first, and how many terminals. The first number of every designation counts up: 1, 1a, 1b, 1PE for four terminals gives 16 designations on four terminals with four levels. A range at the end says the same in one line (`1,1a,1b,1PE,2-4PE`, or `1-6` for six terminals). With *Every designation is a terminal of its own* they stand side by side. A designation with PE is a protective earth terminal. The dialog lists what is made, and a designation the strip already has is refused. The terminals are on their strip at once, on the rail, in the bill of materials and as spare ones in the terminal diagram, but on no page yet. The navigator lists each as *not placed*: dragged into a page or placed with `place_unplaced_function` it stays the same terminal on its block, and **Delete terminal** in its menu removes it. Jumpers and levels are set once a terminal is placed.

## PLC navigator

**PLC navigator** (navigator tab *PLC*): the cards with their channels in address
order, placed ones with function text and connected devices (a click shows the
symbol), free channels of cards with a device description to drag into the page.

## PLC overview

Select the imported card once under **Insert center → Devices**, then click the sheet for each successive channel. For an EL1008, clicks one through eight share a card tag. Click nine starts channel 1 on another card. Escape ends placement. Expand **Representations** when a particular wiring variant is required: the variants are grouped by representation type, those that fit the open page first, and named by their description in the macro; a larger preview shows while the pointer is over one, and the warning icon lists what the import could not map.

A loose EMA with recognized channel definitions has one entry under **Symbols** and uses the same placement sequence. Import its article XML for a catalog part, BOM assignment and cabinet dimensions.

Beckhoff analog macros with one identifiable signal and its companion terminals produce one PLC point. On the EL3174, voltage input `U1` uses terminal 1 for the signal and terminal 9 for its reference. Both terminals can be wired separately. Current-mode representations are alternatives for the same four channels. Use the Insert center to select a particular representation. The PLC overview reports the signal terminal, and readdressing the card leaves analog channel labels intact. TwinCAT variable declarations preserve the supplied data type. Channels without a declared data type remain available on the sheet and in the overview.

For Beckhoff EL1008 and EL2008, import the article XML with the matching EMA beside it. Place a part on the schematic to use its next available channel, or choose a particular multi-line channel in the Insert center. Channels from the same macro family share a card tag. Once all eight are placed, the next default drop starts another card. The PLC navigator lists the remaining channels after the first placement. The PLC overview edits addresses and function texts. Readdressing uses the imported channel order even when points are placed out of order. For example, channel 2 uses physical terminal 5 and bit 1. Set a different start byte for another card in the same address space. The EK1100 coupler retains its supply and bus connections.

The symbolic address of a PLC point is edited here or in the *Data* tab of its properties; a module symbol lists its channels there. The PLC assignment list shows the symbolic addresses in its last column as soon as one point has one.

All inputs / outputs per card with connected devices, editable
addresses and function texts, card start byte / rack / slot, readdressing (of the
digital points; analog ones keep their word addresses), **symbol
table export / import** (CSV: name, data type, address, comment) for PLC programming
tools, the tag table of **Siemens TIA Portal** (Excel sheet *PLC Tags*), the tag
import of **Rockwell Studio 5000** (aliases of the module channels), the symbol table
of **Siemens STEP 7 classic** (SDF), a global variable list for **Beckhoff TwinCAT 3**
(TcGVL, `AT %I*` / `AT %Q*`), variables for **Schneider Control Expert** (XSY, `EBOOL`
with topological addresses), variables for **Phoenix Contact PLCnext Engineer**
(PLCopen XML, `%IX` / `%QX`), device comments for **Mitsubishi GX Works** (CSV, `X` / `Y`
in octal) and IEC 61131-3 global variables (CODESYS); addresses
used on several cards are reported. Each export writes the tag names in the characters and
length its tool accepts (`ä` as `ae`, a space as `_`; at most 24 characters for STEP 7, 32 for
Control Expert, 40 for Studio 5000, 128 for TIA Portal), keeps them unique and lists every
symbolic name it changed after the export. The TwinCAT 3 list was tested with TwinCAT 3.1.4024:
*Add › Existing Item* takes it unchanged, and since it is `qualified_only` the program names
its variables with the list's name, `GVL_IO.Start`. The simulation can run with TwinCAT
itself ([An external PLC](simulation.md#an-external-plc)).

## Marking

**Marking** (*Connections › Marking…*: wire marker text, material per kind with piece
counts and export; *File › Export › Export marking (CSV)…*, report *Marking*): device markers (legend
plates for door devices; the enclosure's location left out of the tag), terminal markers
in rail order with the strip marker, wire markers (wire number on both ends, or
destination marking: each end shows the other end), cable markers; grouped by
marker material in the order of application, as CSV for marking software (UTF-8,
`;`, header `Material;Category;Text;Count;Enclosure;Group`); the material is in the
bill of materials. Texts and materials are project settings (`marking`).
**Labeling schemes** choose the markers, the columns and their order, the separator,
header and one row per printed label, for CSV / text and Excel export; built-in
import tables for Phoenix Contact CLIP PROJECT, Weidmüller M-Print PRO, Brady,
Murrplastik and Partex (starting points – copy and adjust to the program version),
own schemes are stored in the project; one of a standard of the project comes first and is copied to change it (commands `marking_schemes`,
`set_marking_scheme`, `move_marking_column`, exporters `marking` / `marking_xlsx` with
`scheme`). A scheme can also show the part of what is marked – the main part of the device, the part of the
terminal or the cable: `PartNumber`, `TypeNumber`, `OrderNumber`, `Manufacturer`, `Description`.
