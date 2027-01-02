# Wire harnesses

Harnesses with 3D topology, protections and fixings, KBL export, the harness interface
for machines and nailboard drawings (*Connections › Harnesses…*). The example project
`conveyor` has a door harness.

## Harnesses and their wires

Single point-to-point connections (`-S1:13 – -K1:A1`) are assigned to harnesses
(`-WH1`), independent of the other connections of the same potential section;
assignments follow renamed devices, missing connections are reported by the check. The
*harness data* report lists their wires with length (routed in the panel layout or the
harness's field length) and end treatment, the harness window shows the connectors with
their pin assignment and the bundle diameter.

The *Harness navigator* (*Connections › Harness navigator*) lists the harnesses with their connectors, wires,
protections, fixings and parts. A click on a row selects it on its page and in the panel layout; the wire or the
connector selected on the page is marked in the list. *Edit harness* in the context menu of a harness opens its
window. The rows are those of the view `harness_items`, which can be copied into the project and changed.

## 3D harness geometry

Nodes and segments with centre curves derived from the 3D routes of the panel layout
(connectors outside it placed around a common node), or stored in the harness and
edited (positions, bend radii, formboard lengths, control points); every wire is routed
through the segments, each segment has its bundle diameter; tape, tubes, corrugated
tubes, sleeves and heat shrink on (parts of) segments, clips, cable ties, grommets and
brackets at locations; the check reports broken topologies and too small bend radii;
export of the bundle in 3D (glTF, JT, SolidCraft).

The 3D view of the panel layout shows the bundles of the harnesses with a stored topology:
their segments as thick as their bundle, with the protections and fixings on them. A
click on a segment shows its length, its diameter, what is on it and its wires; a wire
chosen marks the segments it runs through. *Show › Hide harnesses* leaves the bundles out.

The segment chosen shows handles: a node or a point of its curve is dragged, also onto the
mounting points of a plate or an item; a node on a device goes with the device. The
context menu splits the segment at the pointer, joins two at a node, draws a new one
from a node, adds a fixing or a protection, closes or deletes the segment and leads a wire
through it or keeps it out (a routing rule).

In a harness laid out in an enclosure a cable runs in the bundle as a whole: it counts
with its own outer diameter, its cores have one length, and the exports name its shield.

## Material

The material of a harness is the terminals, seals and cavity plugs of its ends, its protections by the length they
cover (in metres when the part is sold by the metre), its fixings and its further parts. The bill of materials has the
part of a harness, or the material of one without a part; the choice *Harnesses in the bill of materials* in the harness
window (setting `project.harness_material`) makes it the material always, or both. A ferrule of a harness wire is counted
with the harness and not with the panel wiring again. The harness window and the command `harness_material` list the
material.

## KBL

VDA 4964, schema KBL 2.4 SR-1, checked against the schema in the tests: one container
per harness with general wires and cables (cores), connector housings with slots and
cavities, terminals, seals and cavity plugs, wire protections, fixings, accessories,
co-pack parts, assemblies and components, the connections between contact points,
schematic connections (potentials), wiring groups, project options as modules,
revisions, approvals, units, default tolerances and the 3D topology (exporters `kbl`,
`kbl_zip`).

## Harness interface

For machines and tools ([harness-interface.md](../harness-interface.md)): the complete
harness data as JSON (`harness_json`, command `harness_data`) and the wire processing
list for cutting, stripping and crimping machines (`harness_processing`, CSV in
processing order with cut lengths, stripping lengths, terminals and seals), also in the
formats of Komax (`wire_komax`, CSV), Schleuniger (`wire_schleuniger`, XML) and Rittal
Wire Terminal (`wire_rittal`, CSV); the plugin
*Harnesses* edits topology, protections, fixings, end treatment and further parts from
the command line and MCP.

The single wires of a cabinet reach these four lists too: `source` chooses `harness`,
`panel` (the wires routed in the panel layout that belong to no harness and are no cable
core) or `all`, `enclosure` one cabinet. Without them the lists hold the harnesses, and the
panel wires in a project without any. A wire that runs on into another cabinet is in the
list of the one it starts in, so that it is cut once. The lengths are those of the panel
routing, stripping lengths and ferrules those of the wire ends; of a twin ferrule the list
names the part once, at the first of its two wires that is in the list. Connections the panel
layout could not route have no length and are not listed: check the open wires first.

**Only what is new:** the project can keep which wires the machine got. *Save new wires…* in
*Layout space › Machining* saves the wires that are new or changed since the last list and
records them (parameter `scope=new` of the four lists, then `mark_wires_exported`). A wire
counts as changed when its number, colour, cross-section, cut length, stripping lengths,
terminals or seals differ, not when a device is renamed. `wire_removals` lists the exported
wires that are of no use any more: `deleted`, `changed` (the state made before) and
`not_routed` (still connected, but without a way or a length now). A single wire that became
a cable core, or a core that became a single wire, is changed too; the list names the cable
and core it was. A wire without a length waits until it has one, and a copy of the project
starts without the record. *Taken out*
(`forget_exported_wires`) clears the deleted and changed ones, `wire_export_status` counts
them all. The production wire list (`wire_list`) always holds every wire.

**Only the wires selected:** *Save selected wires…* in the same place saves the list of the
wires selected on the page shown; parameter `wires` names them in the four lists. They are not
recorded as exported. The general list also names the bundle of each wire, the direction it
leaves its ends in and the ducts and routing paths it runs through, and takes another
separator and character set (`separator`, `encoding`).

**Texts on the wires:** a machine that prints on the wires gets a text for the start, the end and the middle of each
wire (`text_from`, `text_to`, `text_middle` of the lists for Komax, Schleuniger and Rittal). `{wire}`, `{from}`, `{to}`,
`{harness}`, `{color}` and `{section}` stand for the values of the wire: `{wire} {to}` prints its number and where it goes.
The list then has the columns `TextFrom`, `TextTo` and `TextMiddle`; an export profile keeps the texts for a machine.
A single wire of a cabinet has no `{harness}`. *Save new wires…* and *Save selected wires…* write the list without
texts: export it with `scope=new` or `wires` and the texts instead, after `scope=new` then `mark_wires_exported`.

## Nailboard drawings

Formboards to scale: the bundle as branches from a common node to the connectors, each
as long as the wire lengths require and as thick as its bundle, with nails, branch
lengths and the pin table of every connector, on A3 at the smallest standard scale that
fits (harness window › *Nailboard (SVG)…*, exporter `nailboard`, command
`harness_nailboard`).

A harness whose topology is stored is drawn with that topology: every segment in its set
length and as thick as the wires through it, the branches where they leave the bundle, a
nail at every node, protections and fixings at their place and listed with their parts
below. Branches keep apart, so directions are those of the board and not of the
cabinet. A segment that closes a loop is a dashed line, one too short for the scale has
a break mark. A large bundle gets a larger sheet, up to A0.
