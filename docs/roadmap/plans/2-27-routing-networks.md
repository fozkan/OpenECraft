# Plan 2.27: Routing networks stored, routes and fill derived

Roadmap item [2.27](../phase-2-object-model.md#2-27) (M, needs [2.20](../phase-2-object-model.md#2-20) and
[2.26](../phase-2-object-model.md#2-26)). Issue [#1518](https://github.com/nilres/OpenECraft/issues/1518). Decided in
[AG-09](../../architecture/coverage.md#ag-09-routing-networks-and-routes-as-derived-data): the network is stored, routes
and fill are results. Tables: [queries.md](../../architecture/queries.md#routing); its section
[Today's records](../../architecture/queries.md#todays-records) says which record holds which table.

Written by lane A. Cited code is `master` at `6786d2402`, with 2.26 up to its PR 3 merged.

## Done-when

A routing network is stored, and routes and duct fill derive from it and update after an edit, covered by a test. PR 1
gives this for the mounting plate of a cabinet, PR 2 to PR 4 for the rest.

## What exists today

Networks are stored already, and each kind has a search of its own.

- **Ducts of a cabinet.** `route_weighted` (`openecraft-design`, `panel.rs`) makes a graph of the cable ducts on the
  mounting plate: their centre lines, a junction where two ducts touch, and for each end of a wire an entry into the
  nearest duct ahead of it. `lineup.rs` leads wires through passages into the next cabinet, `route_door` through the
  ducts on a door. The graph is built anew for every wire.
- **Duct fill.** `duct_fill` adds up the wires in every stretch of a duct. When a duct is overfull, `reroute` lays the
  wires a second time, the thickest first, and counts full stretches ten times as long.
- **Drawn paths.** `RoutingPath` (`Enclosure::paths`) has an ID, a name, a kind (`PathKind`: any, wires, cables, tubes),
  corners, a width, a reserve and the classes it admits; a pipe run in a room is one with a `face`. Only the 3D router
  routes by it, for cables, tubes and wires routed in 3D.
- **The network of the plant.** `Field` has nodes, segments (tray, conduit, ...) with an optional length, places of the
  devices and, per cable, the nodes to pass in order and the segments to avoid (`RouteDef`). `field::plan` gives routes,
  lengths and fill.
- **Ways between buildings.** `Layout::site_links`, each with an optional length. The 3D router passes them from room to
  room. This item leaves them as they are.
- **What a user fixed.** Control points of a route (`Layout::controls`), routes frozen for production (`frozen`), the way
  a line is laid (`laying`). A wire with control points leaves the graph of the ducts and is routed in 3D
  (`has_controls`).
- **Harnesses.** Nodes and segments with string IDs, and a search in `harness/topology.rs`.
- **Updates.** `wiring_of(lineup)`, `rerouted`, `duct_fill(enclosure)`, `field_plan` and the component queries of the 3D
  router are queries (2.4), so an edit of an enclosure computes its line-up again and not the others. There are two
  exceptions: a change of the connections, or of the layout beside its enclosures, computes every line-up; and an overfull
  duct in one line-up lays the wires of all of them a second time (`rerouted`). Hoses (`fluid::hoses`) are no query.

**The gaps.** Two groups of ducts that do not touch cannot be joined: a drawn path between them is not used by a wire
that runs in ducts, and the wire goes straight across the plate instead. No path can be closed or given a length.
`add_routing_path` and `remove_routing_object` make and delete a path, but no command changes one; only the editor does.
A wire in the ducts cannot be told which duct to take. A path edited in one cabinet computes the 3D routes of every
cabinet again.

## Design decisions

1. **The present records are extended; there is no second network.** The tables `route_node`, `route_segment` and
   `route_pin` of queries.md are held by `Enclosure::paths`, the ducts, `Field` and the pins named above. Tables beside
   them would have to be kept equal by every command, import and export, as decided for
   [2.26](2-26-layout-space.md#design-decisions).
2. **Ducts are edges by themselves.** A duct is a `PanelItem` with an ID. Its edge, its nodes and its junctions follow
   from its place and are never stored, so a moved duct cannot disagree with the network. A mounting rail is no edge:
   wires do not run in it.
3. **A drawn path is a stored edge.** It joins the ducts where one of its stretches lies in a duct, or within 5 mm of
   one, in height too, and joins another path where they meet. Between them it runs at any height. Joined paths and
   ducts are one network. A path that touches no duct changes no duct wire; the 3D router uses it as before.
4. **Wires still enter at ducts.** A path links; it does not collect wires from connection points. So a path drawn past a
   row of devices for a cable does not draw their wires out of the duct above them.
5. **A path keeps its rules.** Its classes admit or refuse a wire (`class_of_net`), a tube never takes a path for wires, a
   closed path is never used, and a set length replaces the drawn one in the search and in the length of the wire. A set
   length is an input of the network, as `Segment::length` is; the length of a route stays derived, which the note on BIM
   in row [2.27](../phase-2-object-model.md#2-27) asks for.
6. **Derived and cached, never stored**: the graph of an enclosure, the route of a connection, the fill. They are in the
   queries that exist; hoses are computed where they are read, as today. The graph is built once for each enclosure and
   pass, not for each wire.
7. **Same result everywhere.** The order of ducts and paths in the record decides between ways of equal length today.
   PR 1 keeps this, so existing projects get the same routes. PR 4 breaks ties by ID for the plant network, as queries.md
   has it, where the search is replaced anyway.
8. **A pin names stored objects**: ducts, paths and segments by ID, never a derived node. A pin that no longer fits is
   ignored and reported, and stays in the file until it is removed, so undo and merges lose nothing silently.
9. **Pins keep their present key until [2.43](../phase-2-object-model.md#2-43).** Control points and frozen routes name a
   wire by both of its ends, bound to the devices by ID. `ConnectionKey` names it by symbol and pin. Neither tells two
   parallel wires between the same connection points apart. 2.43 gives connection points IDs, and the pins then move
   once instead of twice.
10. **Undo.** Paths, ducts, segments and pins are records changed by commands, one undo step for each command. Nothing
    derived is in the history.

### How an edit reaches the routes

| Edit | Computed again |
| --- | --- |
| A path or duct moved, closed, added or deleted | The wiring of its line-up, the fill of the enclosures whose routes changed, the 3D routes of its component; when a first duct gets overfull, the second pass of the other line-ups too |
| A segment of the plant | The cables of its component of the network (PR 4; today all cables) |
| A pin | The wiring of the line-up of its connection (with an input of its own, PR 3) |
| A connection made, changed or deleted | The wiring of every line-up, as today |
| Symbols moved or graphics drawn on a page, with the connections equal | Nothing |

## Older projects

- Nothing is converted. A file without the new fields is complete.
- **One result changes, on purpose:** in a project in which a drawn path already links ducts of a mounting plate, wires
  that run in ducts may now take it. Their length and the duct fill then change. The changelog says so, and
  closing the path for wires gives the old result. A project without such a path gives the same routes, lengths and
  fill; PR 1 compares them for the demo and every example project.
- **PR 4 can change a tie.** Between two ways of equal length in the plant network the order in the record decides today,
  then the segment ID. The cables on such ways, and the fill there, can then change. The changelog of PR 4 says so.
- A project that holds a closed path or a set length (PR 1), a closed duct or a preferred duct or path (PR 2), a pin (PR 3)
  or a closed segment (PR 4) is written in `NEWEST_FORMAT` (`Project::holds_newest`), also when only a panel macro holds
  such a duct, or a revision or baseline such a record. Every other project keeps its format.
- The records stay in `data/layout.json` and `data/field.json`. The merge driver merges paths, ducts and segments by `id`
  and field by field, so one branch can close a path that another moves. `RouteControl`, `FrozenRoute` and `RouteDef`
  have no `id`: two branches that each add one conflict in the whole list. A pin (PR 3) therefore has an `id`.

## Speed

Not measured yet. The case is one cabinet with 2,000 items, 100 ducts and 500 wires, on the desktop build. Targets: the
wiring of the line-up after an edit of a path in 200 ms, the duct fill in 20 ms, and nothing for the other line-ups while
no duct is overfull. Building the graph once removes the comparison of all pairs of ducts for every wire. PR 1 holds the
time with a test (`openecraft_base::timing::limit`).

## Pull requests

### PR 1: Drawn paths join the ducts of a mounting plate (M)

- The graph of ducts and paths of an enclosure, built once and searched for each wire (`panel::network`), used by
  `route_weighted`, by line-ups and by hoses.
- `RoutingPath::closed` and `RoutingPath::length`. The command `edit_routing_path`.
- The stretches of paths a wire takes are part of its route, so the 3D view and the load of a path show it there.
- The component queries of the 3D router no longer read the paths of other cabinets.
- Done when: two groups of ducts are joined by a path, and the route of a wire and the fill of both ducts change; closing,
  moving and deleting the path changes them again; undo gives the first result; the project reloads equal from a folder
  and from a file; a cabinet beside it is not computed again.

### PR 2: Closed and preferred ways, doors and planes (M)

- Ducts can be closed too. A duct or path can be preferred: its length counts for less in the search, never in the
  length of the wire. `route_weighted` never counts a stretch below its length today, so this limit goes.
- The network goes on over the hinge onto the door and through the passages of a line-up, and holds the ducts and paths
  on mounting planes and side walls.
- A set length counts for cables routed in 3D too.
- Done when: a wire from the plate to a device on the door runs in the ducts of both, as it does today; a closed duct is
  not used on either, and a path on the door joins two ducts there.

### PR 3: Wires led by hand (M)

- A pin for a connection: ducts and paths to pass, in order, and those to avoid, in the manner of `RouteDef` for cables of
  the plant (which passes nodes; a duct has no stored node). It has an `id`. Commands to set, list and clear it.
- The pins of a line-up are an input of their own. As a part of `Layout` beside `controls` they would be in the input that
  every line-up reads.
- `check_files` accepts a pin whose duct or path is gone (decision 8), as it does for the constraints of 2.26.
- The check `routing_pins`: a warning for a pin that leads to an object that is gone, closed or not reachable.
- Done when: a pinned wire takes the longer duct, the fill follows, and deleting that duct lays the wire the short way
  and reports the pin.

### PR 4: One search for the networks (M)

- `field::plan` uses the search of PR 1, with segments that can be closed, ties by segment ID and a query for each
  component of the plant network. The present function is the oracle of its tests.
- Done when: the plan of every example is equal to the present one, except for ties if an example has one, and an edit in
  one hall does not compute the cables of another.

### PR 5: The network in the editor (M)

- The network drawn in the front view and in the 3D view with its junctions, load and closed ways; the way of a chosen
  wire marked in it; a wire put onto another way by choosing the duct or path.
- Done when: a harness test draws a path between two ducts and sees the wire in it, then closes it and sees the wire
  leave it.

PR 2 and PR 4 need PR 1 and can be reviewed in either order. PR 3 needs PR 2, PR 5 needs PR 3.

## What others need from it

- **2.42 (harness design)** keeps its own nodes and segments and gives them to the search of PR 1, with its bundles as
  edges and its closed segments. It can start after PR 4. Its routes on a layout space hang on the points of
  [2.26 PR 3](2-26-layout-space.md#pr-3-poses-and-spaces-as-queries-s).
- **What users of EPLAN expect** of this item: ducts that touch are one network without drawing it, a drawn path links
  what does not touch, a path can be given a length, and a connection can be put onto a chosen way. PR 1 to PR 3
  give these. The rest is in the table below.

## Not in this item

| Work | Where |
| --- | --- |
| Routing ranges, cut-outs and wiring combs, curved paths, filters by property | [F16.15](../phase-4-parity/16-panel-layout.md#f16-15) |
| Network drawn on a page, its navigator | [F09.12](../phase-4-parity/09-cables.md#f09-12) |
| Extra lengths and rounding by rule, joint path of a cable | [F09.13](../phase-4-parity/09-cables.md#f09-13) |
| Routes between several mounting panels and layout spaces | [4.9](../phase-4-parity/README.md#4-9) |
| Harness routes and bundles in 3D | [2.42](../phase-2-object-model.md#2-42) |

## Assumptions

Open for the maintainer. The pull requests take the recommended answer.

1. **Are the present records the network?** Example: a cable duct is moved. Recommended: yes; its edge moves with it because
   the edge is not stored. With tables `route_node` and `route_segment` two records are written, and an import that
   knows only one of them breaks the network.
2. **May a drawn path take wires that ran in ducts only?** Example: a path was drawn from the upper to the lower duct for a
   motor cable. Recommended: yes; the wires between both ducts then take it too, and closing it to a class keeps them
   out. The other way is a switch on each path, off for old projects: no result changes, but a new path does nothing
   until the switch is found.
3. **How near must a path come to a duct?** Example: a path ends 4 mm beside a duct. Recommended: 5 mm join, 6 mm do not.
4. **Do wires enter a path at a device?** Example: a path runs right above a row of terminals, and the duct is further
   away. Recommended: no, they go into the duct as before. Ranges that collect wires are F16.15.
5. **What does a closed path stop?** Example: a cable in 3D runs along a path that is then closed. Recommended: everything,
   also the 3D router. A frozen route stays until it is thawed.
6. **What does a set length change?** Example: a path is drawn 300 mm long and set to 450 mm. Recommended: the search and
   the length of wires and hoses in ducts count 450 mm; the drawing stays. Cables in 3D count 300 mm until PR 2.
7. **Do pins wait for 2.43 to change their key?** Example: `-K1` is renamed `-K5` and a wire to it has control points.
   Recommended: yes; the present key follows the rename already. Plan 2.20 names 2.27 as the item that moves them to
   `ConnectionKey`; that would write the files in a new form now and again with 2.43.
