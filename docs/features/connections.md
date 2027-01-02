# Wires, cables, potentials and numbering

How connections get their cable, colour, cross-section and number, and how devices, pages and wires are numbered.

## Potential definitions

**Potential definitions** (*Connections › Potentials…*): kind (L, N, PE, DC +/−, signal),
voltage, wire colour (IEC 60757 codes) and cross-section per potential; presets
IEC 60204-1 (machinery, new projects) and IEC 60445 (phase colours). Wires without
their own colour / cross-section take them from a wire drawn joined to them (or
continued through an interruption point), else from the potential of their connection
(also behind terminals), otherwise from the project default for connections without
a defined potential; cable cores keep the cable's values.
A connection without a potential of its own takes the one before the poles of a device (never a protective conductor)
whose function definition passes it on (*Potential continues through the poles*: circuit
breakers, fuses, residual current devices, motor protection switches, overload relays,
main switches and main contacts by default, a meter through the pairs the current passes
through), so the wire after a circuit breaker is still L1; values set by hand there are
the branch's own and are not reported as differences.
An interruption point behind it with a name of its own (`3L1`) does not end the potential,
unless that name is a potential of the project.
The function definition says which connection points are a pole (*Current passes through*):
the built-in ones pair `1:2 3:4 5:6 7:8 N:N'`, `L1:T1`, `1/L1:2/T1` and the like of their
symbol, whatever designations the placed symbol has; a definition of the project for a
symbol with other names declares its own pairs. The check reports a protective device whose
definition has no pair that fits.
The wire properties show
the automatic value and where it comes from; the wire lists, panel wiring, duct fill,
ferrules, harnesses and marking use it. The check reports GNYE outside protective
conductors and PE in other colours, manual values that differ from the definition
and potentials without definition. *View › Wire colours* (saved with the project)
draws the wires in their colour on the schematic and in PDF / SVG export; two-colour
wires such as GNYE are drawn dashed in their second colour.
The cores of cables are drawn in the colour of the core. *Colour of the cores of cables* in *Connections › Wire crossings…*
(`set_wire_colors --cores potential`) draws them in the colour of their potential instead; a colour set on the wire itself
wins, and reports keep the colour of the core.
*Colour codes of the project* (in the same window, or `set_wire_color_code`) add codes
beside those of IEC 60757, each with its name and the colour it is drawn in, such as
`LBU` light blue for the neutral and `DBU` dark blue for DC control circuits; they are
accepted wherever a wire colour is (wires, potentials, the default, two colours such
as `WH/LBU`) and the wire lists, wire labels and marking show them as written. A code
that wires or potentials use cannot be deleted. Report formats read the name of the colour as `connection.color_name` (`list_connections` gives it
too): those of IEC 60757 are translated by the program, those of the project by its dictionary.

In a new project the defaults of the project pass on through the potentials: a connection of a defined potential takes from the
project each value (colour, cross-section, wire type, part) that neither its wire, its class nor the potential sets. A protective
conductor takes no default colour. A project from before keeps showing what it did until *Pass on through the potentials* is
switched on in the Potentials pane, which says first how many connections get other values; the command `set_wire_defaults` takes
`through_potentials`, and `dry_run` only counts.

A potential and a connection definition point can name a **layer** (*Layer* in the Potentials pane and in the properties of the point,
`line_layer` of `set_potential` and of the commands of the definition points): the connections are drawn with the line type and line
weight of the layer, and with its colour where they show no wire colour, on screen, in print and in exports. The point comes before the potential. Hiding the layer, or not printing it, does not hide the connections.

**Tracking** (*Connections › Potentials*) highlights the connection of the selected wire on every page and stays on while you
turn the pages; the same command again switches it off. *Track net* follows the wires over interruption points up to
the next connection points of devices and terminals, *Track signal* goes on through terminals, plugs and protective
devices (fuses, circuit breakers) up to the main contacts that switch it and the loads, *Track potential* through the
main contacts and main switches too. Tracking stops where a wire has a potential name of its own (`1L1` behind a breaker). The command
`track_connection` (`wire`, `extent` net, signal or potential) lists the pages, wires and connection points reached.

The card *Places in the drawing* of the Potentials pane (*Connections › Potentials*) lists every potential with a symbol, also one
without a definition: the cross references of its potential symbols and interruption points (a click shows one), its pages, and
*Track potential*, which tracks it from there. The command `list_potential_places` (optional `name`) gives the same with the wires.

**Only the wire number** in the properties of a connection definition point (`number_only` of the commands of the definition points) makes it a point for
the number and nothing else: its other values go, the commands refuse new ones, and the wires keep theirs, the cable core too. A
colour typed for the connection in the Connections pane goes to another of its points, or to a new one.

**Wiring order**: in the properties of a wire or of a connection definition point on a net of three or more connection points, *Wiring order* lists
them in the order they are wired. The arrows move one, *One after the other* wires each to the next, *All from the first* wires every other to the first.
The order is kept at a connection definition point on the net and counts in the connection list, the wire lists and the
panel layout; *As drawn* takes it off. Drawn targets win: a net with a T-junction or on a page that uses its drawn wire targets is wired as it is drawn. Connection points that come to the net later follow at the end. It stays with its
devices when they are renamed, moved or copied; the check of contradicting definition points reports one that names a connection point no longer on the
net. Command: `set_wiring_order`.
*Shortest in the panel layout* puts the connection points into the one chain with the shortest wires between the devices as they are placed, led through the
cable ducts. `order_wiring` does it for every net (`dry_run`: only lists what it would save); a net with a wiring order set by hand is left alone unless
one of its wires is named, and one with drawn targets, jumpers, cables or devices not placed always. An order it worked out before it works out again.

**Rules for the wiring order**: *Wiring order of nets* in *Connections › Wire crossings…* (`wiring_rules`) says how a net without drawn targets is wired.
The first rule for the type and the name of its potential counts: *One after the other* with the shortest wires, *All from the first*, or *As drawn*, which
leaves the net alone, for example a safety circuit whose order is part of the design. *First device* names the device it starts from, such as the bar of the
protective earth `-XPE*` (with or without its structure); *By enclosure* keeps the devices of an enclosure together, so that few wires leave it. *By the rules* in *Wiring order* applies
them to one net, `order_wiring` to all. The check *Wiring order of nets* reports a net whose order cannot be worked out, for example because a device is not
placed. An order once worked out stays when devices are moved, until it is worked out again; on a released page it does not change.

**Several points on one connection** are joined with *Merge the points of the connection* in the properties of one of them, or for the whole project with
`merge_definition_points` (`dry_run`: only lists them): the point that counts first takes the values only the others give and their descriptions, and the others
go. The connection keeps its values. A point with a cable core of its own wire stays, and so do points on released pages.

**Release**: a revision that is released keeps the order of every net, also of those nobody set one for. While the pages of a net are released it is wired in
that order in reports, production data and the panel layout, also when a device is moved to another enclosure; once one of its pages is changed in the next
revision, the order comes from the definition point, the drawing and the panel layout again. The check *Wiring order of nets* names a net that has other
connection points than at its release.

A potential states its **frequency** and its **counter potentials**: those a consumer on it may also be connected to (`N`, `L2` and `L3` for
`L1`). The check of the potential definitions reports a motor, heater, coil, valve, brake, lamp or socket between two potentials of which one
states its counter potentials and neither names the other; a protective conductor goes with every potential. It knows only the potentials that
reach the consumer by name, through fuses or through main contacts: a coil behind a control contact is not checked, and neither is a potential
without counter potentials. `set_potential` takes `frequency` and `counter_potentials`.

## Connection classes

**Connection classes** (*Connections › Connection classes*) give wires that are
electrically separate but follow one standard – control 24 V, safety, analog signals –
a shared colour, cross-section and wire type, without joining their nets. The pane
lists the classes with the number of wires of each; a class is renamed in its field
(Escape keeps the old name) and its wires follow. A wire, several wires or a
connection definition point pick their class in the field *Connection class* of the
properties; a definition point gives its class to the wires of its connection.
A wire takes a colour or cross-section set on it or on a wire drawn joined to it, else
that of its class or of the class of a wire joined to it, else that of its potential,
otherwise the project default: changing a class changes every wire of it that has no
value of its own. Removing a class gives its wires the values of their potential back;
renaming or removing a class whose wires lie on released pages asks for the next
revision. Pages copied into another project bring the classes the target lacks. The
check names wires of a class the project does not have.

The **wire type** and the **part** (part number) of a wire have defaults in the same order as the colour: a
connection class, the definition of the potential and, for connections without a defined potential, the project
(*Connections › Potentials*, commands `set_connection_class`, `set_potential` and `set_wire_defaults`) can name them. An
empty field of a wire or a definition point shows the value in effect and where it comes from. Cable cores take no default, because
the cable is their material.

## Cables

Cable definitions (tag, type, cores, cross-section, length, part from the
product group *Cables*). Wires are assigned to cores (several wires at once get the free
cores in order, the wires of one connection share a core; *Move up* and *Move down* of the cable
navigator, or `move_cable_core`, change the order of the cores, and so which free core the
next wire gets, while the wires keep theirs); cores and the cable tag are
shown on the schematic, with a stroke across the wire where a cable definition line of
the cable crosses it (else at 30 % of the wire). The core designation and the cable tag
of a selected wire can be dragged into place and keep their offset from there; *Reset*
in the wire properties (or `update_wire` with an empty `core_offset` / `cable_offset`)
places them automatically again. Cable overview and
cable diagram reports, cables in the BOM by length, checks for unknown cables, cores
used twice or not in the cable.

*Unit of cable lengths* in *Connections › Wire crossings…* (`cable_length_unit --unit ft`) gives the lengths in the
window *Cables*, the cable overview, the cable connection diagram, the cable totals and the cable sizing in feet
instead of metres. The cables keep their lengths, stored in metres; a report form finds the length column in either
unit. The bill of materials, the tables, a report definition of your own and the commands stay in metres.

The *Rated voltage* of a cable is that of its part, or the one entered in the window *Cables* (`set_cable --voltage "300/500 V"`);
of two values the one between the conductors counts. Choosing another part that states a voltage clears the entry. The check
*Rated voltage of cables* and the cable navigator compare it with the voltages of the potentials the cable carries: one
above it is an error. Nothing is taken as good for want of data: without a rated voltage, with a connection whose potential
states none, or with several phases of 230 V that may have 400 V between them, the answer is not verified.
`list_cable_voltages` lists the comparison.

The filter box of the cable navigator keeps the cables whose tag, type, part or description contains
the text. *Choose view* in the pane menu (`⋯`) offers *Cables by structure*, *Cables by type* and *Cables by part*;
the same views run with `run_view`, with the text as its input `text`.

For a cable with a part, the cable navigator compares the cores with those the part states: a core marked *not in the part*
is one the part does not have, and a line below the cores names those of the part the cable lacks. When the part is
unknown or states no cores, the line says that nothing was verified. `list_cable_cores` answers the same with `in_part` at
each core and `missing`.

A cable definition line can draw a *Shield*. With a name in its properties it is the shield of that name of the cable
(`show_shield --page 1 --id 42 --name S1`): a new one covers the cores the line crosses, and another line with the
same name, on another page too, shows the same shield and adds the cores it crosses. Another name is another shield; typed
at the only line that shows a shield, it renames it. The name stands before the start of the line. A line made shorter
takes no core off the shield. The check of cable cores reports a name the cable has no shield of and a crossed core the
shield does not cover; `show_shield` with the same name adds the core.
The cores of a cable are typed as designations separated by blanks (`BN BK GY GNYE`) or as a
notation: `4x1.5` gives the cores 1 to 4 of 1.5 mm², `4G1.5` three cores and the protective conductor
GNYE, `2x2x0.5` two twisted pairs, `3x14 AWG` a size in AWG, and `4G` the cores alone. The wires stay on the
cores at their place. Enter or leaving the field takes the cores; a notation that gives no cable
(`3x120+70`, `0x1.5`) is refused with the reason. `add_cable` and `set_cable` take the same in `cores`.

**Core pairs** in the context menu of a cable in the cable navigator says which cores are twisted with each other: in pairs or in star quads, in the order of the
cores, without the protective conductor. Entering the cores as `2x2x0.5` does it too, and so does a cable part whose data names them
(`Core pairs: 1 1 2 2`). The property *Core pairs* of the cable takes any other division. Each core shows its pair in the
navigator, and the check `cable_cores` reports a pair with a single core.

*Extra length of field cables* in the properties of a device adds its length to every field cable that ends at the device, once per
end, e.g. for the way inside a machine from the last node to the motor. It comes on top of the reserve and the length inside an enclosure
that the rules of the *Field wiring* give every cable; the cut length is rounded up afterwards. `field_plan` shows both ends as
`extra_m`. A negative length is reported and not added. Cables routed in 3D inside an enclosure do not read it.

**Generate cables…** in *Connections › Cables* makes cables for the connections that have none:
those between devices of different locations (`+`) in the whole project or on the current page, or
all connections of the devices selected. Each pair of devices gets one cable with a core per
connection, or each symbol of a device its own (the motor and its brake); the protective conductor
takes the green-yellow core. The dialog lists the cables before anything changes, and a cable
definition line is drawn across the wires that run side by side. A cross-section no connection gives
stays empty. A further run, also with other settings, replaces the cables generated before; a cable
that still carries a connection keeps its tag, part and length. Cables made by hand are never
changed: *Keep as manual cables* turns generated ones into such cables, *Delete generated cables*
removes them. Cables shown on released pages stay as they are, and connections that end on a released
page are left without a cable; the dialog gives their number.

**Number cables…** in *Connections › Numbering* gives the cables new tags in the order of the
drawing, counted per structure and identifying letters, with a list of old and new tags first. *Keep
existing cable tags* numbers only the cables whose tag has a question mark (`-W?`). Each cable keeps its letters unless *Keep the identifying letters of each cable* is off.
The cables of released pages keep their tags and are named.

**Select cable parts…** in *Connections › Cables* gives the generated cables (or all of them) a part:
the first of the preselection list with enough cores for the connections and the spare cores. A
protective conductor needs a green-yellow core, and no other conductor is put on one. A part is never
thinner than the cable planned, nor for a lower voltage than its potentials state; of several
voltages the lowest that suffices is taken. What cannot be compared because the data is missing is
listed as *Not verified*. The list, the spare cores and the voltage of each entry belong to the
project; without a list every cable part is a candidate. *Choose the part by hand only* in the cable
navigator keeps a cable out of the selection. *Generate cables…* can number the cables and choose
their parts in the same step. Cables of released pages keep the part they have and are named.

**Reassign cores** in the context menu of a cable in the cable navigator puts its connections on
cores that fit: a protective conductor on a protective core, a shield on a shield, and a connection
whose wire or potential states a cross-section, or whose wire states a colour, only on a core that
states it too. A core without a cross-section is no answer to a connection that asks for one.
Connections that fit stay; *Reassign all cores* takes them anew in the order of the drawing. What no
core fits stays where it is and is named. Spare cores are left free.

*Core pair* in the properties of a connection definition point (`pair` of its commands) names the pair its connection belongs to: Reassign cores
puts it on a core of that pair only, and `cable_cores` reports a core of another pair. `2`, `2.1` and `2.2` are one pair: the part behind the dot
counts its cores. Left empty, any core will do.

**Conductor through a current transformer**: with *The conductor passes through* in the properties of a current transformer (`function.conductor_passes`) the
conductor of its primary runs through it in one piece, as in a ring or bar transformer. The connection then goes from the device before it to the device
behind it, with one number, one length and two wire ends; P1 and P2 only show where it passes. Potentials, the current and the protection pass as
before. `list_connections` and report formats name the transformers a connection runs through (`feedthroughs`), for whoever wires by the list; where several
connections share the wires of a net, none is named. Without the setting the wires end at P1 and P2.

**Splices and line connectors** (symbols *Splice*, *Splice, four connections* and *Line connector* among the terminals) are devices with a tag and parts.
Every wire ends at them and is a connection of its own, while the potential passes, unlike at a T-junction, which only says how a net is wired. *Continuous
connections* in the properties of a splice (`function.continuous_points`, e.g. `1:2`, or `1:2 3:4` at four connections) names the connection points
between which a conductor runs through uncut, as with a tap clamped onto a wire: that is one connection with one number and one length, the lists name the
splice as one it runs through (`feedthroughs`), and the branch still ends at the splice.
The check *Continuous connections of splices* (`continuous_connections`) reports a pair that lets no conductor through, such as one with a connection point
the splice lacks.

A line drawn by hand without a part numbers the cores of its new cable. With a *Standard cable* in *Connections ›
Wire crossings…* (`standard_cable --part GEN.CBL-5G2.5`) the connections it crosses get those cores of that cable that
fit them, with its cross-section and the twisted pairs; the new cable has only these cores and takes neither the part nor its type. A
connection no core fits gets none, and the check of the definition line names it. Drawn over wires of a cable, the line
is one of that cable and gives its free cores to the other connections.

*Length known* in the context menu of a cable in the cable navigator (`set_cable --cable -W1 --length 12 --fixed_length true`) keeps
the length you entered, e.g. that of a ready-made cable: *Take over cut lengths* of the *Field wiring* (`field_plan --apply true`)
and *Write cable lengths* of the building installation leave it alone. The check *Field wiring* reports a known length that is
shorter than the planned route with its drops and reserves, and a cable marked this way without a length.

## Connection and cable definitions

Cable core labels keep clear of the definition line and their wire automatically.
Layout checks estimated text areas, other cable labels, wires, nearby symbol
graphics, pin/property/tag texts and free texts. It tries a bounded set of nearby
positions in a deterministic order; it does not guarantee that every crowded
drawing has a free place. Remaining conflicts have a red outline in the editor.
Existing manual offsets retain their original meaning and are never silently reset.

This rendering change also applies to automatic labels in existing projects,
including released pages and PDF/SVG exports. Releasing a page protects its data
from edits; it does not freeze the renderer. Manual offsets keep their positions.
For an unchanged record of an earlier release, keep the PDF exported at release.
The editor calculates one page layout per frame and uses the actual drawn text
areas for both selection and dragging. Multi-page exports reuse their project index.

Hover a core text or the cable tag beside a wire to see its drag target. Drag it
directly to move only the text, without first selecting the wire; this also works
with a previous multiple selection. Wire ends remain separate geometry handles.
Released pages and projects opened read-only cannot be changed this way.

Select a cable definition and choose **Align core labels…** in its context menu,
the Connections ribbon or its properties. Choose above/left or below/right and a
minimum clearance. The page shows a preview; nothing changes until **Apply**.
The crossed core labels of that cable on this page are aligned together, using a
common clearance increased when needed to avoid obstacles. Applying deliberately
replaces their manual positions in one undo step. Cable tag positions, wire
geometry, cable/core assignments and other pages stay unchanged. If no clear
placement is found, change the options or place the texts individually. Stored
positions survive save/reopen and use the same rendering path for SVG/PDF export.

A cable drawn on several pages names below the label of each of its definition lines
where its lines on the other pages are, as `/2.4`. The references have the format of the
project's cross references (with *Show only the first cross reference to each representation type*: the first of them) and lead to the other line
with Ctrl + click and as links of the PDF. A cable drawn on one page shows none.

To rename a cable, right-click its definition line or label and choose **Rename
cable…**. The same action is in the cable navigator and in the properties opened
with F2 or a double-click. The dialog selects the full tag: type the new tag and
press Enter, or press Escape to cancel. References on all pages follow the rename,
which can be undone in one step. Duplicate tags and changes to released pages are
rejected. Shared projects acquire the project and affected page locks before
applying the change. Cancelling releases only the locks newly requested by the
dialog, after their request finishes; locks protecting other local edits remain.
The action is also in *Connections › Cables*. Automation can use `rename_cable`
with `cable` (current full tag) and `tag` (new full tag).
Older project servers are supported: if the session snapshot endpoint is absent,
the editor combines the older snapshot with the session's lock status at the same
revision. A newer revision during loading is retried instead of mixing states.

Drawing a cable definition previews the crossed wires and free cores. Its
properties show assigned/unassigned counts and the assignment order, starting at
the first point of the line. Reversing the line reverses the order for free cores;
existing assignments keep their core. Cores already used elsewhere in the project
are unavailable. The cable label (for example `4x1.5`) describes the entered cable,
not the number of crossings.

A selected cable definition line has a grip at each end. Drag one to make the line
longer or shorter, for example over a wire added for PE: the wires it then crosses take
free cores of the cable as when the line is drawn, in the same undo step. Wires it no
longer crosses keep their cable and core. The texts at the line are dragged on their own
while it is selected, and in text mode; *Reset text position* takes them back to the end
of the line.

A line that shows the shield of its cable has a third grip, at the middle of the shield:
drag it to move the shield alone, for example along the wires past other labels.
*Reset shield position* takes it back to the middle of the line.

To connect a shield, for example to the terminal `-X1:PE`, place the symbol *Cable shield*
(category black boxes) at each end where the shield is connected, choose the cable and its
shield in its properties and wire its connection point. The connection list then shows
`-W1:SH` to `-X1:PE`; the shield takes no core and is no device. All symbols of one shield
have the same potential. The symbol stays with its shield when the cable is renamed; a copy
has the shield of the copied cable, or none if the cable is not copied with it. The check
reports a symbol without a cable or with a shield that is gone, and a shield drawn at other
ends than those set for the cable.

The properties of the line are in the order data, part and display: the data of its cable
with function text and description, the part of the cable, chosen as in
*Connections › Cables*, with its manufacturer, type number and description, and the
properties of the cable and its part shown at the line. These are the tag, the type and
the cores with cross-section until others are chosen; one without a value takes no line.

If there are too few free cores or a crossed wire already has a conflicting
assignment, **none of the pending wires is assigned**. The line remains in the
plan with a check warning and a correction hint in its properties. Edit the core
list or select another cable, then choose **Assign crossed wires**. Existing
assignments must be changed explicitly in the wire properties; another cable is
never overwritten silently. The physical cable/core list is never enlarged
automatically to make a mismatch disappear.

When creating a new cable is blocked by a conflicting assignment, only the
definition line is kept: no unused cable is created. Select a cable in its
properties after correcting the conflict. An imported core designation without
a cable is also a conflict; clear or change it explicitly in the wire properties.
The disabled **Assign crossed wires** button explains shortages and conflicts
when hovered. Interactive previews reuse the session's assignment index; applying
always checks the current project again.

Automation uses `preview_cable_definition` with `page`, two `points` and an
optional `cable` for a read-only preview. `apply_cable_definition` takes `page` and
the definition `id`, and reports `changed` plus its resulting `assignment`.
`add_cable_definition` keeps its existing response fields and adds `assignment`,
including counts, free cores, conflicts and ordered wire/core candidates.
`update_cable_definition` takes `page` and the definition `id` with new `points`, the
list `shown` of property keys, or both. `move_text` and `reset_text` with the field
`cable_definition` move the texts of the line; `apply_cable_part` sets the part of the
cable, `set_properties` its function text (`cable.function_text`).
With `shield`, `shield_dx` and `shield_dy`, `update_cable_definition` draws the shield and
sets its distance from the middle of the line in mm.
`set_shield_point` (`id` of the symbol, `cable`, optional `shield`) binds a *Cable shield* symbol;
`place_symbol` with `cable_shield` and the cable as `tag` places it bound.

A connection definition point on a wire sets
number, colour and cross-section of the whole connection and the core of its wire; a
cable definition line drawn across wires makes them cores of a cable (new cable with
numbered cores, or a chosen one). A point stays on its piece of the wire when the wire
is moved, stretched, bent, rerouted, split by an inserted symbol or joined with a wire in line.
The number is read from the point, so it holds through these edits; a number typed for
the connection is the point's too, and automatic numbers written over those set by hand
take them off the points. Wires carry no number: numbering a connection without a
point places one for its number, drawn only as the wire number and moved with its wire, and
the wire numbers of an older project move onto such points when it is opened. When two
points of one connection give different values, as after joining two wires, the point
nearer the source of the connection counts; the check *Definition points that contradict
each other* (`conflicting_definition_points`) reports the connection once. The wire
properties show where the number and the values of
the points come from. The *Description* of a point is a remark on its connection, which report formats can show. A point placed on no line by the command
`place_definition_point` plans a connection between two connection points before it is
drawn; the command `list_connections` lists it with the values of the point. The connection drawn between them takes over the
point with its values; the check reports a planned point it could not take over, as on a released page. The check reports
lines of unknown cables; the check *Definition points on no line*
(`orphan_definition_point`) reports points beside wires.

Drag the tool *Connection definition point* across several wires to place a point on each of
them. The points are selected then: colour, cross-section and connection class
typed in the properties go onto all of them, and *Align* and *Distribute* slide the points along their wires.
The commands `place_definition_points` (a line of two `points`) and
`update_definition_points` (`ids` and the values) do the same.

A definition point also sets the **wire type**, the **part** (the part number of the wire) and the **length** in
metres of its connection. The wire type goes onto the wires like the colour; the part and the length are read from
the point. The length counts for one connection: on wires that several connections share it is not used, and the
lists leave the length empty. The commands that place or change definition points and `update_connections` take
`wire_type`, `part` and `length`; `list_connections` and the report formats `connection.wire_type`,
`connection.part` and `connection.length` give them.

The **grouping** of a connection is a free text at its definition point, e.g. `Safety`. A group of the wire numbering
can take all connections with one value (see the wire numbering). The same commands take it as `group`, and
`list_connections` gives it.

## Connection symbols: T-junctions, corners, crossings and bridges

Three devices on one potential can be wired as A–B and A–C or as A–B and B–C; the
netlist alone cannot tell them apart. A **T-junction** (*Insert › Connections ›
T-junction*, placed where three wires meet) stores this choice with the project, in the
spirit of the connection symbols of EPLAN: its three ports are the stem (the direction
of the junction: left, right, up or down) and the two arms of the bar across it. Four
variants per direction name the *source* port and the order of the two *targets*:

| Variant | Source | First target | Second target |
| --- | --- | --- | --- |
| 1 | left / upper arm | the other arm (straight on) | the stem |
| 2 | right / lower arm | the other arm (straight on) | the stem |
| 3 | stem | left / upper arm | right / lower arm |
| 4 | stem | right / lower arm | left / upper arm |

The two physical wires of the connection run from the device at the source to the
device at the first target and to the device at the second target. The device of a
port is the first connection point along its wire, also across interruption points;
where the wire reaches another T-junction it hands on its targets (when the wire comes
in at its source) or its source. The connection list, the connection diagrams, the
panel wiring, the harnesses and every other consumer of the connections use this
result. Connections without a T-junction keep the schematic order as before, and a
junction that does not fit its wires (not three wires, not one in its direction, a
connection point on the spot) is ignored and reported by the check *Connection
symbols*, as are two symbols on one point and a connection whose symbols wire it in a
loop (more wires than its devices need, e.g. the sources of two T-junctions facing each
other across a wire).

The symbol is a short diagonal from the source to the second target (the first target
lies straight on): the wire to the second target bends into the diagonal instead of
starting at the junction's point, in its own colour, so the branch reads at a glance;
*Representation › Dot* draws the usual connection dot instead and
keeps the routing. The properties pane shows the four variants as previews with the
targets numbered, the direction, and the wires of the connection. Rotating or mirroring
the drawing turns the junction with its wires. Connection symbols follow their wires:
when a device or a drop moves along the rail, the T-junction slides with the drop; when
the rail moves, its drops stretch and the junction stays on it; when the whole node
moves the junction moves with it.

While a connection symbol tool is active, the Properties pane (shown again by the tool
when it was closed) holds the routings of the next symbol to pick from, Tab cycles them and R (Rotate) turns the symbol. A symbol just
placed is not selected, so these choices only affect the symbols still to place; a
placed one is changed by selecting it. A T-junction or a corner turns to the wires
already at its point (on a wire running through it, across that wire) and, with
*Auto-connect* on, to the most connection points facing it; the preview shows the wires
it will get. The chosen routing stays, and where several directions do as well, the
direction of R.

A **corner** (*Insert › Connections › Corner*) is the second connection symbol: two
wires meeting at a right angle, with four orientations (Tab or R picks the next one while
placing). It
changes no routing; its use is automatic wiring: with *Auto-connect* on, placing a
corner (or a T-junction) draws wires from connection points that face its free arms
straight on (also from a T-junction on a wire running through it), and a symbol placed
or moved so that a connection point faces a free arm is wired to it. So a corner at the meeting point of two connections wires both of them
in. A corner that fits its wires is drawn as nothing but the bend; one without its two
wires shows its arms in the error colour and is reported by the check.

A **crossing** (*Insert › Connections › Crossing*) connects the two wires crossing at
its point, which stay unconnected without one. It is two T-junctions joined: each end of
its straight line (vertical or horizontal) is wired straight on to the other end first
and across to one arm second; the two variants decide which end takes the left / upper
arm. In EPLAN's example, a vertical crossing of variant 2 leads a connection from above
to the bottom first and to the left second, and one from below to the top first and to
the right second. A **bridge** (*Insert › Connections › Bridge*) has four wires as well
and is a star from the side the connection comes from to the three others: the opposite
side first, then the left or upper, then the right or lower. Both can be drawn as a
dot, keep their routing then, and turn with the drawing. Every symbol is a list of
links between its arms; where a wire reaches another symbol, that symbol hands on the
devices of the arms linked with the one the wire comes in at.

A connection symbol placed on another one **takes its place**: a T-junction on a corner keeps the two wires, turns to them and, with *Auto-connect* on, is
wired to the connection point its new arm faces. A symbol without an arm for one of the wires there is refused, and a break point replaces nothing.
While a symbol tool is active, *Dot* in the Properties pane draws the next symbols as a dot, for all tools until it is switched off; *Settings › 2D and 3D
environment* says with which the tools begin. Commands: `replace` of `add_t_junction`, `add_corner`, `add_crossing` and `add_bridge`.

A **diagonal connection** (*Insert › Connections › Diagonal connection*) runs straight between the two points clicked, also at an angle: two of them
change the places of two phases. Diagonals that cross do not join, and no connection symbol goes onto the end of one. Command: `add_wire` with the two
points.

A **break point** (*Insert › Connections › Break point*) keeps two connection points that face each other
apart: automatic connections do not run across it. Placed on a wire, it removes the connection up to the next
connection point or branch on both sides. It is drawn as a small cross on the screen only, not in prints and
exports, and joins no wires; the check reports one with a wire through it. Without the break point, *Auto-connect* draws the
connection again. Break points of EPLAN macros and project exports are placed as well.

Commands: `add_t_junction` (direction from the wires there when not given), `add_corner`
(arms from the wires there, e.g. `down left`), `add_crossing` (`line` vertical or
horizontal, `variant` 1 or 2), `add_bridge` (`direction` the connection comes from), all
with `autoconnect` to draw the wires to facing connection points, `add_break_point`, `update_connection_symbol`,
`list_connection_symbols` (kind, routing, links and the wires of each). `autoconnect`
takes the ids of connection symbols too.

## Cutting a section

*Home › Cut section* cuts the selection out and keeps its connections: every wire that leaves the section ends at an
interruption point with the next free number, and the section takes along a point of the same number on a short wire. Pasted on
another page, it is connected as before, and each point refers to its counterpart. The command `move_circuit_section` does both in
one step, with a `prefix` for the numbers.

## Source and target

Every connection runs from a source to a target: the *From* and *To* of the
connection list, the production wire list with its terminations of both ends, and
`list_connections`. The first rule that decides wins:

1. **Exchange:** *Exchange source and target* on a wire (its context menu or
   *Connections › Source and target*, `exchange_connection_ends --from -K1:13 --to -X1:3`)
   turns that one connection round in one undo step. The terminations and the other data
   of each end stay at their connection point, so they change columns with it.
2. **Preset:** a connection point of a placed function can be set as *Source* or *Target*
   (*Source or target* in its properties, `set_connection_point_end`); two ends with the
   same preset leave the decision to the next rule.
3. **The drawing:** directed T-junctions, drawn wire targets and the cables of a page with
   a cable per connection name their source.
4. **Project option** (*Connections › Wire crossings…*, *Source and target of
   connections*, `wire_settings --source_by`): *By placement* (the default, the end placed
   first: page, then left to right, top to bottom) or *By tag order* (the end whose device
   tag with its structure identifiers comes first, then the connection point, so that two
   functions give the same source wherever and whenever they are drawn). Ends without a tag
   keep the placement.

A cable has a source and a target of its own, which the cable overview, the cable diagram and the
cable connections list first and second. *Source and target of cables* in *Connections › Wire
crossings…* (`cable_end_rules`) holds the rules in their order; the first that tells the two ends
apart decides, looking at the first connection of the cable. A new project has these:

1. the end at a terminal or plug is the source, when the other end is at none;
2. the end whose structure identifiers come first in the structure management is the source;
3. an end with the letter X is the target of one with other letters;
4. the end whose device tag comes first is the source, numbers by their value (`-K8` before `-K12`).

Rules can be moved, turned round, added and removed; without a rule that decides, the source of the
first connection counts. A project from before these rules has none, so its reports stay as they were;
*Default rules* (`cable_end_rules --default true`) takes those of a new project. The table belongs to the project and goes along with a settings scheme.
*Exchange source and target* in the context menu of a cable in the cable navigator
(`set_cable --exchange_ends true`) turns one cable round. The connections themselves keep their source.

## Wire numbers

One number per connection (all its wire segments; the two sides of a
terminal are separate connections). Automatic numbering: sequential, page/column
(`3.4.1`) or by potential name (`L1`, `+24V`), with prefix and start value; manually
set numbers are kept. Shown on the schematic, in the connection list and the panel
wire list; checks for conflicting and duplicate numbers. A project with connection numbers
is written in file format 2026.12.20, which version 0.1.6 and older refuse to open.

For pre-cut wires the project can number every wire instead (*One number per wire*
in the wire numbering, `set_wire_numbering --per wire`): a connection is split into
its wires as drawn between device connection points, so a connection looped from A
over B to C gets two numbers, one for A–B and one for B–C. Corners and T-junctions
do not split a wire, nor do interruption points (the wire goes on on another page).
The wire list takes the number of the wire between its two connection points, and a
number typed into a wire's properties or set by a connection definition point holds
for that wire alone.

The button behind the field *Wire number* gives the next free number: the last digits of the number counted on past every
number in use, or for an empty field the first free one of the numbering (command `next_wire_number`). The *Connections* pane lists the
connections by number; *Choose view* in its menu (`⋯`) groups them by source and target, potential, class, cable or page.
A click chooses a connection and shows it, Ctrl adds others and Shift a range; number, colour, cross-section, class and description above
the list belong to the chosen ones and are changed for all of them at once, on their definition points; a connection without a point
gets one. An emptied field takes the value off again, so that class, potential and project count. Command: `update_connections`.
After a wire number changed there, the pane offers to give the new one to the other connections that still have the old one (command
`carry_over_wire_number`); connections on released pages and those the filter of the wire numbering leaves out keep theirs.
**Unplaced connections** join two connection points without a drawing: *New unplaced connection* in the pane, or
`add_unplaced_connection`. The pane shows them in italics, and the lists and reports contain them. The connection drawn between the two
points later takes over their values, and the unplaced one is gone. *Delete placement* in the menu of a drawn connection takes its wires away and
keeps it as an unplaced one with its values (`unplace_connection`); a cable core and a connection of more than two
connection points are refused.
*Place on a wire* in the menu of a connection, or below the values of the chosen ones, puts its data onto another wire of the drawing: click on the
wire, or drag across several to place the chosen connections in order. A connection definition point there gives the connection of the wire what is
set on the one placed. An unplaced connection is drawn then and gone from the unplaced ones; a drawn one keeps its number and its length to itself
(`place_connection`).
The other way round, *Data of an existing connection* in the properties of a wire or of a connection definition point lists the connections to take the
data from: those between the same connection points first, then those with one in common, then the other unplaced ones. The definition point
there takes it.

## Numbering

**Numbering** (in the spirit of EPLAN's offline numbering): *Devices › Device
numbering…* renumbers device tags per structure and identifying letter in schematic
order (page, column, top to bottom) after a format: `letter & n` (`-K1`),
`letter & page & "." & n` (`-K3.1`), `letter & page & column` (`-K34`) or NFPA style
`page & column & letter` (`-34K`), with start value, step, letters and scope, and a
preview of the new tags; everything that refers to a tag follows (parts, strips,
plugs, PLC data, panel layout, harnesses); tags of devices that are not placed
(device list, panel layout) are not given to others. The run counts column by column, or row by row
(left to right, then down; `renumber_devices --rows`). *Home › Renumber pages…* numbers pages
with start and step, restarting per structure and keeping sub-pages (`3.a`; *Home › New page › New
sub-page* inserts `3.1`, `3.2`, … after the current page). Page sections hold pages
and subsections like directories (*Home › New section*, drag pages onto them in the
*Pages* navigator); the page names carry the section numbers (`2.3.1`), follow when a
section is renumbered or moved, and renumbering counts per section. *Section properties* sets what stands between the section and the page number in the names of all sections: `.` (`C.1`, the default), nothing (`C1`) or another character (`C-1`); a page moved to another section keeps its number (`C3` becomes `D3`; `set_section_separator`). The wire
numbering gets a *Format* scheme with placeholders (`{page}`, `{column}`, `{row}`,
`{potential}`, `{kind}`, `{color}`, `{cross_section}`, counter `{n}` counted per
value of the rest), counter digits and step, and potential kinds that get no number
(e.g. PE). Commands: `renumber_devices`, `renumber_pages`, `set_wire_numbering`.

**Filters of the wire numbering** say which connections get a number: none of chosen potential kinds, only those of
chosen trades (electrical engineering, fluid power, process engineering), only those at a function with one of the
chosen function definitions, only those carried by single wires, cable cores or wires of harnesses. A connection that
is left out loses an automatic number; one set by hand stays. *Do not show the numbers on the pages* keeps the numbers
in the lists only; labels placed on a wire still show them. `set_wire_numbering` takes `skip_kinds`, `trades`,
`functions`, `conductors` and `hidden`.

**Numbering schemes of wires and devices** keep these settings by a name: *Save scheme* in the wire numbering and in
*Device tags…* stores what the project numbers by now, and the list beside it takes a scheme. The project numbers by a
copy, so a scheme changed later changes nothing until it is taken again; numbers and tags that exist stay until the
next run. A scheme holds the wire numbering, the tags of new devices with their formats per identifying letter, or
both. The pane *Schemes* edits, copies, exports and imports schemes; a scheme imported into another project numbers
the same way. They are library items: a standard of the project can bring them. A scheme can also hold a filter alone:
chosen beside *Number wires* (`renumber_wires --filter Control`), it limits that run, and all other connections keep
their numbers. Commands: `list_designation_schemes`, `set_designation_scheme`, `use_designation_scheme`, `export_designation_scheme`,
`import_designation_scheme`.

**Groups of the wire numbering** number some connections in their own way. They stand in an order: the first group that
takes a connection numbers it, no later one does, and the settings of the numbering number the rest. A group takes all
connections, those at PLC connection points, those at a device or those with a value of the grouping, each limited by
the filter of the numbering and by a filter of its own. It has its own designation, prefix and counter, and its own
extent: one number for a connection, for every wire or for a potential. A **subcounter** counts behind the designation,
so that connections with the same one differ (`24V.1`, `24V.2`); it starts again for every potential or page, or counts
through the project. The groups belong to a scheme: the pane *Schemes* edits them, and the wire numbering names those
in use.

A group by device keeps the ID of the device, so it holds after the tag is changed. In another project the same ID can
be of another device: there the group numbers nothing until its device is chosen again, and the pane, the wire numbering
and the commands name it (`groups_without_device`). The groups never match by the tag. *Save as* and new projects from a
template carry them along. On the command line, `set_wire_numbering` and `set_designation_scheme` take `groups`, with the
device by its tag:

```json
[{ "name": "Cards", "by": "plc", "prefix": "D" },
 { "name": "Supply", "by": "device", "device": "-T1", "extent": "wire", "scheme": "Potential", "sub": { "scope": "potential" } }]
```

The device numbering takes all devices, those on the current page, the devices selected on the page or
those of a structure with everything below it (`=A1` also takes the devices of `=A1.P2`). *Only tags with
a question mark* numbers the devices to be numbered later (`-K1?`) and leaves all others. *One counter for
different identifying letters* counts the devices of a structure together: `-K1`, `-K1?`, `-KT1` and
`-KA1` become `-K1`, `-K2`, `-KT3` and `-KA4`; without it every letter counts on its own. A tag in the
list can be corrected before the devices are numbered; the other devices are counted as without it, and
*Discard the corrected tags* takes the numbers again. A tag another device has then too, or one that
cannot be a tag, is red with the reason, and nothing is numbered until none is left. `renumber_devices`
takes `devices`, `structure`, `only_open`, `group` and `tags`; with `dry_run` it lists the new tags and
the clashes.

**Tags of new devices**: *Devices › Device tags…* sets how a device gets its tag when
it is placed. By default it gets its identifying letters and the next number of its
structure (`-K1`, `-K2`). With *Tag new devices by format* the tag follows a format
that may name where the device is placed: `letter & pad_digits(page, 2) & "." & column & row` gives
`-Q09.2B` to a breaker on page 9 in column 2, row B (`pad_digits(page, 2)` writes at least two
digits; `column` is the column the strip shows, continued over the project or the
structure when the plot frame numbers its columns so). A format is an expression of the format language
joining the names `letter`, `page`, `column`, `row` and the counter `n` (alone or as `pad(n, 3)`) with `&`;
formats of older versions (`{letter}{n}`) are converted when they are read. A format can be set per identifying letter, a second device in the same
place gets `.2`, and with `n` the counter counts per place. Contacts and other
functions of a device keep its tag; moving a device never changes it, *Device
numbering…* starts from the same format and brings the tags in line with their places
again. Numbers once given are not given again unless *Fill the gaps of deleted devices*
is chosen; every tag given automatically is marked in the history. Commands:
`device_tags`, `next_device_tag`.

*When a symbol is placed* chooses between a number, a tag to be numbered later (`-K1?`, no number is used
up) and no tag. Without a tag a device and its contacts stay unnamed; terminals, splices, plugs, PLC cards, device
boxes and placed parts always get one, and so does a symbol whose tag was typed. *Device numbering…* with
*Devices without a tag too* numbers the main functions without a tag on the schematic pages; contacts
without one keep none, as their device is not known. Until then the check `open_tags` names these
devices. Commands: `device_tags` with `insertion`, `renumber_devices` with `untagged`.
