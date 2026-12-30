# Harness and cable design

Harness and cable units, the 3D harness workspace, routing of bundles, nailboards, cable drawings, library parts,
reports and exchange, as kinds and queries on the shared engine.

Resolves [AG-26](coverage.md#ag-26-scope-of-harness-and-cable-design-adr). Decision
[D-AG26](../roadmap/decisions.md#d-ag26): harness and cable design like EPLAN Harness proD and Cable proD is fully
integrated in the editor, in Rust, on the 3D layout ([layout-3d.md](layout-3d.md), being written), routing
([queries.md](queries.md#routing)) and line kinds ([domain-model.md](domain-model.md#bundles-of-connections)). This is
option C of the gap. There is no second application and no second model: a harness is a project object.

**In short:** a harness is a *unit* in a project that owns a set of lines and wires, a 3D topology of nodes and segments
in a layout space, and its documents (nailboard, cable drawing, reports). The same routing query that routes a cable in
a cabinet routes a wire through a bundle. Every feature is an operation, a derived query or a library item, so the
command line, MCP and the editor have all of it at once.

## Today's records

Item 2.42 extends the records of today instead of adding a second model beside them ([plan](../roadmap/plans/2-42-harness-design.md)). Where this file and the table below differ, the table says what is built; the rest of the file is the target.

| Table or column here | Record today (`openecraft-model`, `model/harness.rs`) | Difference |
| --- | --- | --- |
| Harness unit: `id`, `name` | `Harness`: `id`, `tag` | No `kind`, `separator`, `variant`, `configuration` and `revision` |
| `space` | `Harness::space` | The ID of an `Enclosure` (cabinet or room); 0: laid out in none, and the positions are coordinates of the panel layout |
| `harness_member` | `Harness::lines`, `Harness::wires` | Lines by ID, wires no line carries by the key of their connection; connectors follow from the wires |
| `route_node` | `Node`: `id`, `name`, `pos`, `connectors`, `bend_radius` | No kinds: a node with connectors is a connector, another one a branch |
| Tie of a connector node to its device | `Node::item`, `Node::mounted` | The item of the panel layout by ID, not a mounting point. Its place is computed (`harness::space`); `pos` is used only when the item is gone |
| `route_segment`, `bundle_curve` | `Segment`: `start`, `end`, `points`, `length`, `closed` | One record; the curve is a polyline, the diameter is computed without an override |
| `protection`, `fixing` | `Protection`, `Fixing` | A fixing has a location along its segment and a part number, no attached part |
| `twist`, `constraint` | none | Not built |

## What EPLAN does, in the rows this design follows

| Need | Rows |
| --- | --- |
| Two apps: Library and Studio; Cable proD is the reduced twin with a cablespace and without nailboard and reports | [E-27-001](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-002](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-003](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Part library: connectors, wires, cables, terminals, protections; versions, categories, search, import | [E-27-010](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-011](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-013](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-016](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-017](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| 3D part model with handles and mounting points; 2D symbols and windows | [E-27-020](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-021](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Text import of library data | [E-27-022](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-112](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Projects with variants and electrical configurations, revisions, multi-user, project-wide BOM ID | [E-27-030](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-033](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-034](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-035](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-036](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| MCAD geometry import, wire list import, harness object, constraints, scenarios, rapid prototyping, integration hub | [E-27-040](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-041](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-042](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-043](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-044](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-045](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-046](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Auto routing, bundles, protections, fixings, task list, length with extra length | [E-27-050](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-051](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-052](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-053](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Nailboard, cable drawing, display configuration sets | [E-27-060](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-061](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-062](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-063](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Reports and their export | [E-27-064](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-432](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27b-harness-cable-prod.md) to [E-27-440](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27b-harness-cable-prod.md) |
| Exchange with the schematic and with other tools | [E-27-070](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-071](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-072](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| API object model | [E-27-090](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-091](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-092](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |

Where OpenECraft differs: EPLAN keeps harness data in a separate application with its own library, its own project and
an exchange file to Electric P8 (hpdex, or a direct import through the platform interface,
[E-27-070](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)). Here the schematic, the 3D layout and the harness are one
project, so that exchange is not a file transfer but a query between kinds of one model, and the same ID follows the
wire from the schematic to the cutting list.

## What exists today

Today a harness is stored data of the project with its own commands and exports; see
[../harness-interface.md](../harness-interface.md) for the user view. In code:

- `crates/openecraft-design/src/harness.rs` and `harness/`: harness model, protection kinds, fixing kinds, part kinds,
  wire assignment by device and pin, stale-assignment query.
- `crates/openecraft-design/src/harness/queries.rs`: the wires and the topology of each harness as queries, read by
  the commands, the check, the report, the nailboard, the exports and the harness window.
- `crates/openecraft-design/src/harness/space.rs`: a harness laid out in an enclosure, with its nodes on their devices.
- `crates/openecraft-harness-formats/src/harness_export.rs`: wire processing list and the harness JSON format
  (`openecraft.harness`).
- `crates/openecraft-harness-formats/src/kbl.rs`: KBL 2.4 SR-1 writer.
- `crates/openecraft-api/src/builtin/harnesses.rs`: the `harnesses` plugin, the commands that read and edit the data.
- `crates/openecraft-canvas/src/panel_ui/routing_ui.rs` and `scene3d.rs`: routing on the panel layout and the 3D scene.
- Today's topology comes from the stored harness, from the panel layout's wire routes, or as a generated star
  ([../harness-interface.md](../harness-interface.md)).

Not found by search of the code: an MCAD importer for harness geometry, a nailboard or cable drawing page kind, a
rule-based harness generator, VEC. They are what this design adds. Statuses of the EPLAN rows are not set here; they
stay in the row files.

## Model

### Units

A **harness unit** is a project object of its own kind, `harness`, not a device. It groups what is built and tested
together, as the EPLAN harness object does ([E-27-042](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)).

| Field | Meaning |
| --- | --- |
| `id`, `name` | Stable ID; the name is the harness tag, unique in the project |
| `kind` | `harness` (the unit has a nailboard) or `cable_assembly` (the Cable proD case: a cable with its ends, drawn as a cable drawing; [E-27-002](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) |
| `space` | The layout space it is laid out in ([layout-3d.md](layout-3d.md)); null until laid out |
| `separator` | Device IDs where propagation stops (a PLC, for example; E-27-042) |
| `variant`, `configuration` | Which mechanical variant and electrical configuration it belongs to (below) |
| `revision` | Per [Revisions](operations.md#revisions) |

Membership is a link, `harness_member(harness, object)`, for lines, wires, connectors (devices), protections and
fixings. Adding an object adds the objects connected to it unless a separator stops the walk: a derived suggestion the
user confirms, as with the automatism of E-27-042, not a hidden rule.

### Line kinds and wires

Wires and cables are the **lines** of [domain-model.md](domain-model.md#bundles-of-connections). A wire is a line of
`media = cable` with one core; a multi-core cable is a line with several cores; a shield, a twist and a ribbon cable
are shield and link records of that section. Nothing in this file duplicates them. What a harness needs beyond them is
added there as properties of core and line (the fabrication data: stripping length from and to, wire terminal, seal,
colour, cross-section; [E-27-041](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md),
[E-27-165](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) and as the harness membership above. Fabrication data are
properties, so formats, checks and reports read them with the one expression language.

Connection points of a connector are the pins of [Connection points](domain-model.md#connection-points); a pin has a
cavity position in the connector's 3D model, a seal and a terminal as part references, and the same ID as the
schematic's connection point, which is what makes the exchange a query.

### The 3D topology

The topology is placed objects in a layout space, using the routing record kinds of [queries.md](queries.md#routing)
without new kinds where they fit. The harness adds kinds that the routing network has no field for:

| Table | Fields |
| --- | --- |
| `route_node` (existing) | Kinds extended: `connector`, `branch`, `control_point`, `clip`, `grommet`; a node of kind `connector` ties to a device's mounting point |
| `route_segment` (existing) | Medium class `bundle`; `diameter` is derived from the wires through it (a query), with an override |
| `bundle_curve` | Segment ID, ordered control points, bend radius per point, the centre curve (polyline or spline) the segment follows; a stored edit |
| `protection` | ID, kind (tape, tube, corrugated tube, braided sleeve, heat shrink), part reference, segment ID, start and end (0 to 1 or whole segment) |
| `fixing` | ID, kind (clip, cable tie, grommet, bracket), part reference, segment ID, position, attached part ID |
| `twist` | ID, wire IDs, lay length; fewer than two wires is a finding (see E-27-051) |
| `constraint` | Object, master object, kind (simple, offset), offset, flip; kept by the constraint solver of D-AG08 when it exists, stored in the same model from the start |

Protections, fixings and twists are the list of [E-27-051](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) (whose detail is
marked not confirmed in the reference, so this table is a design, not a copy). The set of kinds is a settings list,
like the line media, so a plugin or a standard can add one.

The model on which the topology is laid out is imported geometry: see MCAD import below.

## The 3D workspace

The workspace is the 3D layout of [layout-3d.md](layout-3d.md) with a harness mode, not a new editor. A harness unit's
`space` is a layout space; the harness tools work on the harness's objects in it.

- **Imported MCAD geometry** ([E-27-040](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) is placed into the layout space
  as a part of a mechanical class and used as the leading geometry that bundles follow and fixings attach to. The
  geometry importers belong to the layout, since a cabinet uses them too; the harness adds only the options of E-27-040
  (unit, coordinate system, keep the original, split multi-body solids), which are parameters of the import command.
  The formats in use come from the importers the layout provides (`openecraft-step` for STEP, IGES and Parasolid,
  `openecraft-jt` for JT, per the workspace table of AGENTS.md); formats beyond them are plugin importers.
- **Placing** connectors, wires, accessories and protections is the placing of a part in a layout by mounting point and
  handle pairs ([D-AG08](../roadmap/decisions.md#d-ag08)); a connector placed on a surface uses the same snapping
  as a device on a mounting panel. Accessories attach to their parent
  ([E-27-017](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) accessory lists place their parts when the parent is placed).
- **Constraints, cutting planes, highlight, scenarios.** Constraints are records above. Cutting planes and highlight are
  view state, saved with the workspace's view settings, not project data. A **scenario** (named steps with a stored
  view, a done flag, an order; [E-27-044](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) is a project record, so assembly
  instructions travel with the harness.
- **Rapid prototyping** ([E-27-045](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): a part that has no library item is a
  placed part with `provisional = true` and a snapshot of its properties; replacing it with a library item keeps its
  ID and connections, the way a part reference is swapped on a device.
- **Variants and electrical configurations** ([E-27-035](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)). A mechanical
  variant is a layout variant ([layout-3d.md](layout-3d.md)); an electrical configuration is a project *option set*
  naming which wires, connectors and accessories are in. Both reuse the options of the project, so
  [D-AG05](../roadmap/decisions.md#d-ag05) (the content of a switched-off option stays on its page) governs them too:
  a harness document shows one
  configuration and a query lists what each configuration contains.
- **Generation.** A class of [configuration.md](configuration.md) may have an output of kind `harness` that creates
  harness units and wires from a configuration. Provenance and regeneration are as there.

## Routing of bundles

Routing is the existing routing query ([queries.md](queries.md#routing)) applied to a `bundle` network, plus bundle
rules. Nothing about it is a second algorithm.

- **Network.** The nodes and segments above, in the harness's layout space. Leading parts (clips, grommets, trays,
  ducts) are nodes and segments of the network with a capacity.
- **Commands** ([E-27-050](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): route all, route the selection, route
  unrouted wires, route unrouted cables; the targets (into bundles, trays, ducts, leading parts, clips) are filters of
  the query's candidate segments. Each is an operation batch that writes routing rules only where a person leads a wire
  through a segment (`RouteStep::Segment`); the route itself stays derived, so it is recomputed when geometry moves, as the Routing section says.
- **New bundle through unrouted wires.** Routing makes a `bundle_curve` and the nodes it needs as proposals in the plan
  of a dry run; accepting writes them (an operation), because a bundle that people edit is stored.
- **Length.** `route.length` as in the Routing section, plus: the bend radius from the part, the formboard length
  (the flattened length used on the nailboard), the stripping length at each end, and an optional **extra length**
  ([E-27-053](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) looked up in a settings table by length, off by default.
  The raw length stays readable beside the corrected one.
- **Fill.** `fill(segment)` from the Routing section gives the bundle diameter and the check for a full tray or duct.
- **Checks.** The task list ([E-27-052](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) is the [findings](queries.md#checks)
  of harness checks: unrouted wires, a twist with fewer than two wires, minimum bend radius, over-full ducts,
  a pin without terminal or seal where its part requires one, wires of one pin outside the allowed cross-section range.
  User tasks (notes with a resolved state) are records of their own kind, `harness_task`, listed beside the findings;
  they are not finding states, so the maintenance that drops finding states without a finding never removes them.
  Batch resolve is a command; findings that need input stay listed.

Today (roadmap 2.42 PR 6): the single wires of a harness laid out in an enclosure run along its stored segments.
`harness::routes` works out their ways from the harness, the connections, the placements and the routing rules, never from
the wiring: from the connection point straight to the node of the device, along the segments, straight to the other
connection point. The length is that way with the set segment lengths, the wire reserve of the layout and 150 mm
(`DOOR_LOOP`) wherever it goes over from a door leaf, unless the length of that segment is set. The panel wiring takes
the way and the length (`RoutedWire::bundled`); such a wire is in no cable duct but where a segment lies in one, and the
3D router does not search it. A wire whose end is at no node or out of reach, or that has no way, and the cores of cables
are laid by the panel as before, and the check *Harnesses* says so.

## Nailboard and cable drawing

Both are **derived documents** with a stored layer of edits, which is how the page kinds of
[domain-model.md](domain-model.md#page-kinds) already handle a generated page.

- **Nailboard** ([E-27-060](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): a 2D flattening of one harness. A page of
  kind `nailboard`, owned by the harness (`origin = automatic` for the geometry, regenerated by comparison; hand edits on the page's edit layer). Derived
  from the topology: segments straightened to their formboard length, branches angled by a rule or by the stored
  `layout2d` position of each node, nails at the control points. Stored edits: a node's 2D position, a segment's
  fixed angle, annotation, dimensions. Re-deriving keeps the stored edits that still apply and lists those that
  do not, as in [configuration.md](configuration.md#generation-is-one-batch-with-provenance).
- **Cable drawing** ([E-27-061](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): the production drawing of one cable
  assembly, with real dimensions, wires leaving at an angle, and only the start and end control points of insulators
  and shields. A page of kind `cable_drawing`, derived the same way with its own rules for what is shown.
- **Display configuration sets** ([E-27-062](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): a library item (visibility,
  properties and decorations per object kind); one default; editing a set does not change drawings made before,
  applying it does. This is the same as the property arrangements and layer sets of the schematic
  ([properties.md](properties.md#property-arrangements), [drawing-output.md](drawing-output.md#layers-and-plot-styles)),
  and uses their mechanism.
- **Drawn through `Draw`.** Both pages draw through the one `Draw` path, so screen, PDF, print, SVG and DXF are
  identical ([drawing-output.md](drawing-output.md)). Tables placed on them (accessory list, part accessory,
  E-27-063) are the same table objects the report blocks use.
- **2D windows of a part** ([E-27-021](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): a part carries 2D drawings; one is
  the default for the nailboard. They are items of the part, like its symbols.

## Library parts

Harness parts are library items of the existing part library ([storage.md](storage.md#storage),
`openecraft-parts`), not a second library; the two products' libraries were made interchangeable in EPLAN
([E-27-003](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)), which here is the default.

| Part family | Notes |
| --- | --- |
| Connector, housing, backshell, terminal block | Pins with cavity positions, terminal and seal compatibility, mating part, 3D model with handles and mounting points |
| Wire, cable, ribbon cable | Cores, colours, cross-section, outside diameter (mandatory for a cable per [E-27-165](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)), minimum bend radius |
| Wire terminal, seal, plug | Cross-section range, crimp data, tool reference |
| Surface protection | Kind, diameter range, length behaviour |
| Fixing | Clip, tie, grommet, bracket; mounting data |
| Accessory list | A non-graphical part grouping parts placed together ([E-27-017](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) |
| Special and electrical device | A device with connection points |

- Part rows, product groups, function templates, versions and the master-data sync are the ones of
  `openecraft-parts`. The category mapping of the P8 sync ([E-27-015](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) is
  a mapping of the part's product group ([domain-model.md](domain-model.md#part-references-and-function-templates));
  a part is one record with a harness-relevant property set, not a copy.
- The 3D model is the part's mesh with handles and mounting points of [layout-3d.md](layout-3d.md), and its pin
  objects are connection points with a position.
- **Text import** ([E-27-112](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) is an import scheme
  ([storage.md](storage.md#interchange)): column to property mapping, units, existing-part rules. Parts, wires and
  accessories come in through it with a dry run.
- **Batch actions** ([E-27-016](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) are library commands, as any other.

## Reports

A harness report is a report of [queries.md](queries.md#reports): a definition over harness objects, a form and a
scope, not a separate generator ([E-27-064](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md),
[E-27-432](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27b-harness-cable-prod.md) to [E-27-440](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27b-harness-cable-prod.md)).

- **Types** (design, to be fixed against the keyword pages of E-27-440): wire cutting list, cable list, connector and
  pin list, accessory list, assembly and device list, bill of materials in a single-line and an aggregated form, and
  one report per harness or for all.
- **Scope.** A report is generated for a harness, a document or a configuration; state live or frozen as the
  [report block](queries.md#report-blocks) states it. The "up to date or outdated" status of E-27-064 is the
  live-versus-frozen state with a changed-since mark.
- **Length types** ([E-27-437](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27b-harness-cable-prod.md)): "from" and "to" values for stripping and
  other lengths are fields of the core, so a report column is a format over them.
- **Export** as text, spreadsheet, XML and CSV ([E-27-438](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27b-harness-cable-prod.md)): the exporters
  of the registry. XSLT is not needed; an export profile maps columns ([storage.md](storage.md#interchange)). The
  external report program (E-27-439) is a plugin that receives the data as JSON on a path and returns a file, the way
  other external plugins work ([plugins.md](../plugins.md)).
- **Project-wide ID** ([E-27-036](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): every placed object has its stable ID;
  a displayed *BOM item number* is allocated by the numbering schemes ([ids-and-names.md](ids-and-names.md)), the same
  for identical parts across the project.

## Exchange

All as exporters and importers of the registry, so each is in the editor, the command line and MCP.

| Exchange | Design | Rows |
| --- | --- | --- |
| Schematic to harness | A query, not a file: the harness reads the project's connections and devices. The **integration hub** is a view of that query with the states place, exclude, mark for deletion, and repair (reposition, replace, reconnect) | [E-27-046](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md), [E-27-070](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Harness to schematic | Operations: write back the wire and core data the harness settled (lengths, terminals) as properties of the same cores | E-27-070 |
| KBL (VDA 4964) | Writer exists (`kbl`); add a reader. The mapping of line, core, shield, connector and part to KBL elements is a table of the exporter, tested by round trip | [../harness-interface.md](../harness-interface.md); not in the EPLAN reference |
| VEC (VDA 4968) | Not in the EPLAN reference, so nothing is claimed about EPLAN; planned as a second exchange format beside KBL after KBL's reader, because it carries more than KBL (3D and specification data). Decision to schedule: open | |
| JSON interface | The existing `openecraft.harness` format stays; its fields track the model above | [../harness-interface.md](../harness-interface.md) |
| Wire processing list | The existing CSV for cutting and crimping machines; machine limits as in the manufacturing item ([AG-11](coverage.md#ag-11-cables-shields-cores-conduits-pipe-and-hose-lines-harness-units), AG-22) | E-26-039, E-26-048 in [26-manufacturing.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/26-manufacturing.md) |
| 3D | glTF and JT exist as exporters of the harness; STEP and JT, selectable versions, and "write repeated geometry once" are options of the layout's exporters | [E-27-072](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) |
| Drawings | DXF and images from the `Draw` path | E-27-072 |
| Wire list as text | An import scheme of the columns in [E-27-041](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md) (wire, parts, from and to object and pin, terminals, stripping lengths, cable, options, harness, class) | E-27-041 |

## Revisions, variants and several users

- **Revisions** ([E-27-034](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): a harness document revision is a project
  snapshot of the harness's records ([Revisions](operations.md#revisions)), read-only, openable beside the original.
  Promoting a revision makes it the editable state through an operation that is itself in the history.
- **Several users** ([E-27-033](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): a harness unit is lockable like a page
  ([collaboration.md](collaboration.md)); other users open it read-only. The project-structure change reaching others
  only after save is not carried over: every operation is saved at once.
- **Attached documents** ([E-27-037](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)): files in the project folder with
  an owner (project or variant), the same as other attached files.

## Commands and plugin

A built-in plugin `harnesses` already exists. It grows these commands, every one an entry of its `COMMANDS` table
(parameters through `openecraft_api::params`): `create_harness`, `add_member`, `place_bundle`, `route_harness`,
`set_protection`, `set_fixing`, `make_nailboard`, `make_cable_drawing`, `import_wire_list`, `import_mcad`,
`generate_harness_report`, `export_kbl`, `check_harness`. Reports, checks and exporters are registry entries of the
plugins `project_reports`, `project_checks` and `project_exports`, as the extensibility rule requires. No front end
special-cases harness.

The pane layout: a `Harness` workspace (the 3D view in harness mode, the project tree filtered to the harness, a task
pane, the part navigator and the property panel), and two page editors for the nailboard and cable drawing, all shell
commands with a place in the ribbon ([windows.md](windows.md)).

## What is not carried over, and why

| EPLAN | Here |
| --- | --- |
| Separate Library and Studio applications, connection files (`hxcn`), a SQL Server library | One part library and one project |
| Cablespace as a special project kind of Cable proD | A harness of kind `cable_assembly`, or a layout space |
| The `hpdex` exchange file to Electric P8 | A query inside one project; a file only to a project that is not OpenECraft |
| An own plugin API of 39 namespaces ([E-27-090](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27-harness-cable-prod.md)) | The plugin registry and the one object model |

## Open points

1. [D-AG05](../roadmap/decisions.md#d-ag05), decided 2026-12-22: a switched-off option keeps its content on its page. How the
   wires of an electrical configuration, which lie on no page, follow it is open.
2. Final shape of [layout-3d.md](layout-3d.md); the fields named for `space`, handles and mounting points are fixed
   there, this file follows.
3. Whether VEC is planned, and when (not in the EPLAN reference).
4. Protection and fixing details: the reference marks them not confirmed, so they are designed here and to be
   completed when the pages are read.
5. How the nailboard's stored edits are matched on re-derivation (by node ID, as proposed).
6. Whether the harness keeps its own report type list or reads it from the reference's keyword pages
   ([E-27-440](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/27b-harness-cable-prod.md)).
