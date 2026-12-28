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
   `route_pin` of queries.md are held by `Enclosure::paths`, the ducts, `Field`, the list of routing rules (decision 8) and
   what a user fixed above. Tables beside them would have to be kept equal by every command, import and export, as decided for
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
8. **One ordered list of routing rules** in the project says which way wires take, instead of a pin for a wire beside its
   control points ([decided on 23 December 2026](https://github.com/nilres/OpenECraft/issues/1518)). See
   [Routing rules](#routing-rules).
9. **A rule for one wire keeps the present key until [2.43](../phase-2-object-model.md#2-43).** Control points, frozen
   routes and rules name a wire by both of its ends, bound to the devices by ID. `ConnectionKey` names it by symbol and pin.
   Neither tells two parallel wires between the same connection points apart. 2.43 gives connection points IDs, and the
   keys then move once instead of twice.
10. **Undo.** Paths, ducts, segments and rules are records changed by commands, one undo step for each command. Nothing
    derived is in the history.

### Routing rules

A rule says what it applies to and which steps to take. Contactor `-K1` is at the top, terminal strip `-X1` at the bottom,
duct A is the short way and duct B the long one:

```
1  wire -K1:2 -> -X1:1    through duct B, then point (300, 460) on the plate
2  potential 24V          avoid duct A
3  class signal           avoid duct C
4  all cables             through path "cable entry"
```

- **Steps.** A step takes a duct or a path, or avoids it; a point on a surface becomes a step later. The steps to take are
  passed in their order, and the automatic routing lays what is between them. The wire runs in the ducts and counts in
  their fill.
- **What a rule applies to**: one wire (PR 3), or a potential, a class, all cables or all wires (general rules). A general
  rule also holds for wires added later.
- **The order is the priority.** Rules that do not disagree all apply. Where two disagree, the higher one wins, whichever is
  the more special: in the example the wire of row 1 would take duct A if row 1 said so, although it carries 24 V. Two rules
  disagree when one takes what the other avoids, or when no way holds the steps of both.
- **Hard limits are no rules.** Closed ducts and paths, the classes a path refuses and the bend radius hold for every wire,
  and no row overrules them.
- **Objects by ID.** A rule names ducts, paths and devices by ID, so it survives renaming; never a derived node.
- **A broken step is skipped and reported.** The duct or path is gone, closed, refuses the wire or cannot be reached. The
  other steps of the rule still hold. The rule stays in the file until it is removed, so undo and merges lose nothing
  silently.
- **Data, not a program.** The routing runs again after every edit, within the time of [Speed](#speed). The editor writes
  a rule on a click; commands and scripts write the same rules.
- **Control points** load as before. They become steps when the points on surfaces of
  [#1564](https://github.com/nilres/OpenECraft/issues/1564) are merged. Until then the rule of a wire wins over its control
  points where the wire has both, and the check says so.

### How an edit reaches the routes

| Edit | Computed again |
| --- | --- |
| A path or duct moved, closed, added or deleted | The wiring of its line-up, the fill of the enclosures whose routes changed, the 3D routes of its component; when a first duct gets overfull, the second pass of the other line-ups too |
| A segment of the plant | The cables of its component of the network (PR 4; today all cables) |
| A rule for a wire | The wiring of the line-up of its connection (with an input of its own, PR 3) |
| A general rule | The wiring of the line-ups with wires it applies to |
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
- Every project is written in `NEWEST_FORMAT` since 2026.12.22, so 0.1.7 refuses a file with a closed path, a set length or
  a routing rule instead of dropping it on a save. A new field needs its line in `docs/architecture/versions.md`.
- The records stay in `data/layout.json` and `data/field.json`. The merge driver merges paths, ducts and segments by `id`
  and field by field, so one branch can close a path that another moves. `RouteControl`, `FrozenRoute` and `RouteDef`
  have no `id`: two branches that each add one conflict in the whole list. A routing rule (PR 3) therefore has an `id`. The
  order of the rules is the order of the list.

## Speed

The case is one cabinet with 2,000 items, 100 ducts and 500 wires, in an optimised build. Targets: the wiring of the
line-up after an edit of a path in 200 ms, the duct fill in 20 ms, and nothing for the other line-ups while no duct is
overfull.

PR 1 measured the search, the part of the wiring that grows with the ducts: 500 wires through 100 ducts take 0.12 s with
the graph built once (2.1 s before, 0.31 s with the new search and the graph built for each wire). A test holds this case
(`openecraft_base::timing::limit`, 2 s for slow machines).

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
- As built: a preferred duct or path counts half its length. The network of the mounting plate goes on by paths into the
  ducts on mounting planes and side walls; the door has a network of its own up to the hinge. A rule reaches the first, not
  yet the ducts and paths of the door.

### PR 3: Routing rules for one wire (M)

- The list of rules in `Layout`, each with an `id`, the wire it applies to and its steps: ducts and paths to take, in order,
  and those to avoid. Commands to set, list, move and remove a rule.
- The rules of a line-up are an input of their own. As a part of `Layout` beside `controls` they would be in the input that
  every line-up reads.
- `check_files` accepts a rule whose duct or path is gone, as it does for the constraints of 2.26.
- The check `route_rules` (`routing_rules` is the command for the settings of the 3D routing): a warning for each step that
  is skipped, with the reason, for a rule whose wire is gone, and for a wire whose control points give way to its rule.
- Done when: a wire takes the longer duct by a rule, the fill follows, and deleting that duct lays the wire the short way
  and reports the rule; of two rules that disagree the higher one wins, and moving the other above it changes the way; a
  wire with control points and a rule follows the rule, and the check reports it.

### PR 4: One search for the networks (M)

- `field::plan` uses the search of PR 1, with segments that can be closed, ties by segment ID and a query for each
  component of the plant network. The present function is the oracle of its tests.
- Done when: the plan of every example is equal to the present one, except for ties if an example has one, and an edit in
  one hall does not compute the cables of another.
- Compared when built: neither the demo nor an example has a plant network, so their plans are empty before and after. The
  test therefore lays a network under each of them and compares routes, lengths, fill and problems with the search before.

### PR 5: The network in the editor (M)

- The network drawn in the front view and in the 3D view with its junctions, load and closed ways; the way of a chosen
  wire marked in it; a wire put onto another way by choosing the duct or path, which writes a rule. Built for the
  mounting plate; doors and mounting planes come with PR 2.
- The list of the rules with their order, and at a wire the rule that decided its way.
- Done when: a harness test draws a path between two ducts and sees the wire in it, then closes it and sees the wire
  leave it.

### Further pull requests

- **General rules** (after PR 3): a rule for a potential, a class, all cables or all wires. Built: a step concerns the line-up
  or room its duct or path is in; cables follow the rules in the 3D routing; what is led by hand is left alone.
- **Door crossings** (after PR 2 and the hinge loop of [#1564](https://github.com/nilres/OpenECraft/issues/1564)). Today
  every wire to a door device crosses the hinge at the height where its own way on the door ends, with a loop of 150 mm
  (`DOOR_LOOP`). A door leaf gets stored crossings that many wires share, several for each leaf. Each has its height at the
  hinge, its width, the length of its loop, what it is used for (wires, cables, tubes or any) and the classes it admits. For
  example, the cables cross at the bottom and the wires at the middle of the same door. A rule can name a crossing like a
  duct. A door without crossings keeps the present way.
  In steps: the crossings are stored on the enclosure (`Enclosure::door_crossings`), with commands and the check
  `door_crossings`; then wires, cables and the calculated length of hoses go through them, first through one for their
  kind or class, then the nearest; then the rules that name one and their place in the front and 3D view. The way of a
  hose in 3D follows.
- **Points as steps** (after PR 3 and #1564): the points on surfaces move into the list of rules, and a wire can mix ducts and
  points. Planned below, in [Points as steps](#points-as-steps).

PR 2, PR 3 and PR 4 need PR 1 and can be reviewed in any order; until PR 2 a rule reaches the ducts and paths of the mounting
plate only. PR 5 needs PR 3.

### Points as steps

Plan for the pull requests P1 to P3 below. Cited code is `master` with #1573, #1627, #1641 and #1642.

**Today** a route laid by hand is a `RouteControl` beside the list of rules: its points, the route it follows, its layer and
where its sheath ends. A wire has either ducts from a rule or points, never both. What wins is fixed in the code: the rule
of a wire before its points, its points before every general rule.

**After it** the points are steps of a rule, in one list with the ducts and paths:

```
1  wire -K1:2 -> -X1:1    point (120, 300) on the plate, through duct B, slot 460 of duct A, straight to the end
2  wire -K1:4 -> -X1:2    point (120, 310) on the plate, beside -K1:2 -> -X1:1 up to (400, 310)
3  cable -W3              point (80, 40) on the side wall
4  all cables             through path "cable entry"
```

#### What becomes a step

| Today | In the list |
| --- | --- |
| A point free in space, on a face, on the door or in a slot of a duct (`ControlPoint::on`) | A step *point*, with the same place: enclosure, surface, lift |
| `slant` of a point, `slant_end` | The same mark on the step, and on the rule for the last stretch |
| `follow`, and the points with a `joint` | One step *beside*: the route it runs beside, from a point and up to a point, each optional. Without both it runs beside it all the way. A rule may hold several, in order (see Decided, 4) |
| `layer` | No step. It orders the routes in a duct among each other and changes no way, so it stays a setting of the route |
| `strip` | No step. It says where a cable ends and its cores begin; each core is a route with a rule of its own |

- `RouteControl` keeps `key`, `layer` and `strip`. Its `points`, `slant_end` and `follow` are read from older files only.
- A rule can name any single route by its key (`RuleTarget`): today only a wire, then also a cable, a core of a stripped
  cable, a hose or a pipe. A hose or pipe takes points and *beside* only; ducts for it are not part of this.
- Points are numbered as today: the ducts between them do not count, the ends of a *beside* do. So
  `move_control_point --index 2` means the same point as before.

#### What beats what

The order of the list, as for every rule. One thing has to be added, because points say the whole way and not a part of it:

- **A rule that lays by hand stands alone.** It has a point that is not on a door, or a step *beside*. It is not mixed with
  the steps of other rules: of the rules for a route, the first one that can be followed leads it. If that is one laid by
  hand, the rules below it add nothing; if it is another one, the rules laid by hand below it are skipped and reported.
  Ducts and points are mixed inside one rule.
- **Points on a door only** lead the wire on the door, as today, and the rules for ducts still hold in the cabinet.
- **Hard limits** (closed ways, refused classes, the bend radius) stay above the list.

A new rule laid by hand is put at the head of the list, but below the rules of ducts the same wire has: they come before its
points today, and the check says that the points are not used. A new rule of ducts for a wire that is laid by hand goes above
the rule that lays it, unless a position is given. Both give what the fixed order gives today.

Rules without points keep the present behaviour: those that do not disagree all apply.

**How a mixed rule is routed.** A rule of ducts only runs on the graph of the ducts, a rule of points only as it is laid by
hand today; neither path of the code changes. In a mixed rule the stretch between two points is laid as today where no duct
stands between them, else by the 3D routing through that duct (`routing3d::steps::way`, which cables use already). A duct to
avoid counts for the stretches the routing finds, not for a stretch laid from point to point.

**A step that cannot be followed** is skipped and reported, and the others hold: the duct of a slot is gone, the route to run
beside is gone. A point whose duct is gone is left out today without a word; the message is new.

#### Files that have points

- They are converted when they are opened: each `RouteControl` with points or `follow` becomes a rule with a new ID, in the
  order of the keys, at the head of the list. If the wire has rules of its own, these move up in front of it. Not so for points
  on a door only: there the general rules hold as well today, and a rule of the wire moved above one that disagrees with it
  would win where it does not now. Its rules stay where they are.
- Opening alone writes nothing. The next save of a project folder writes the list, in a format of its own number, which an
  older version refuses instead of dropping the points. `docs/architecture/versions.md` gets its line.
- **A converted rule gets a normal ID** from `Project::new_id`, as the bus systems and stations of older files do
  (`upgrade_plc_ids`). Two copies converted apart therefore give the same rule different IDs, and so would a baseline or a
  revision converted by itself. They are matched by their route instead: there is at most one rule laid by hand for a route.
  - *In the project:* a baseline or revision takes the ID of the rule for the same route here, so it still equals what it was
    taken of.
  - *In the merge driver:* a side that still has the points beside the list is put into the form of the other side before the
    merge, as is done for the IDs of properties. Its rule takes the ID the other side gave the rule for that route. One the
    other side does not have gets the ID 0, is named by its route in the merge, and gets its ID when the project is opened.
    Where all sides have the old form, nothing is converted and they merge as today. Two branches that each lay the *same*
    route also meet by the route: that is a conflict in its steps, not two rules.
  - *After a rename:* the files name the devices and cables of a route by ID (`~17:A1|~23:B2`), so a renamed device is the same
    route. The connection point is text. If one branch renames it before it converts, the merge keeps two rules, one for a route
    that is gone; the check reports it and nothing is lost.
- **Not an ID derived from the route.** The number itself would do: with the mark of `objectid::derived` it does not raise the
  counter and stays below 2^53 for the client numbers a working copy takes. But it would be a hash of two devices and two
  pins. That is unique only by chance, against the rule that an ID is given once, and `derived` gives one ID for *one* object,
  which a wire between two connection points does not have. A renamed connection point would change it as well.
- As a rule has an `id`, two branches that each lay a wire no longer conflict in the whole list, as they do today.
- A route whose wire is gone keeps its rule, as it keeps its points today, and the first route that ran beside it takes
  them over.
- **One result changes, on purpose:** a wire with points, a rule of its own *and* a general rule that applies to it. Today the
  points keep the general rule away although they are not used themselves. Then the general rule holds beside its own rule.

#### What must not change

Each row is held by a test. Those that exist stay as they are and pass without a changed number; only how they set a
project up may change where they write `layout.controls`.

| Behaviour | Held by |
| --- | --- |
| Points on the plate, on faces, on the door, in slots; follow by command | `control_points_on_surfaces_and_following_routes_by_command` |
| The same points give the same way, whatever the wire had before | `the_same_points_lay_a_wire_the_same_way_whatever_it_had_before` |
| Two bends at most from point to point; no long way round at the end | `from_point_to_point_there_are_two_bends_at_most`, `a_long_wire_goes_no_long_way_round_from_its_last_point_to_its_terminal` |
| A wire through two slots runs in the duct between them | `a_wire_led_through_two_slots_of_one_wall_runs_in_the_duct_between_them` |
| Follow all the way, from a place on, on the door and in the cabinet | `a_route_that_follows_from_a_place_on_keeps_its_points_before_it`, `wires_to_the_door_follow_each_other_along_the_door_and_in_the_cabinet` |
| A route gone: its first follower takes over its points; a circle is led by its own points | `the_first_follower_takes_over_the_points_of_a_route_that_is_gone`, `routes_that_follow_each_other_in_a_circle_are_led_by_their_own_points` |
| Routes are laid after the one they follow | `routes_are_laid_after_the_one_they_follow` |
| Layers in a duct | `a_way_of_a_lower_layer_lies_under_the_others_in_a_duct`, `a_route_is_put_under_the_one_clicked` |
| Stripped cables, their cores one by one, straight out of the sheath | `a_cable_is_stripped_and_its_cores_run_on_one_by_one`, `a_core_runs_on_the_way_its_cable_comes_whatever_way_that_is`, `a_control_point_beside_the_end_of_the_sheath_leads_the_core` |
| Slots go along with a moved device | `the_slots_a_wire_is_laid_through_go_along_with_its_devices` |
| Points turn round with the ends of the wire | `exchange_turns_the_route_of_the_wire_round`, `a_changed_source_rule_keeps_the_route_of_the_wire` |
| The rule of a wire before its points, and the message | `a_routing_rule_comes_before_what_is_set_by_hand` |
| A general rule leaves alone what is laid by hand | `a_general_rule_leaves_what_is_led_by_hand` |
| Laying, dragging and following with the mouse, in the front view and in 3D | the tests of `panel_ui/hand_ui` |
| A slanted stretch stays straight, also turned round | `a_turned_route_keeps_the_slant_of_each_stretch`; the way itself: new, before P1 |
| Every way, length, fill and message of a project laid by hand | new, before P1: see below |

**The comparison.** Neither the demo nor an example has a wire laid by hand. So a test lays some in the demo first: a wire with
points on the plate, one through slots, one over the door, one slanted, one that follows all the way and one from a place on, a
stripped cable with a core that has a point, a hose, and two routes with layers. It is written and merged before the change, with
the ways and lengths of today as its numbers, and run again on the converted project.

#### Pull requests

1. **P0, tests (S).** The comparison and the slanted stretch, on the code of today.
2. **P1, one list (M).** The steps, the conversion and the order. The routing reads the points through one function that takes
   them from the rules, so `manual.rs` and `controls.rs` keep their algorithms. The commands keep their names, parameters and
   answers; `list_route_rules` shows the points as well. Undo stays one step for each command. Done when every row of the table
   passes, the comparison is equal, a file from before gives the same routes after it is opened, saved and opened again, and
   two copies converted apart, one with a device renamed, merge into one rule for each route.
3. **P2, ducts and points in one rule (M).** Routing of a mixed rule. `add_route_rule` and `edit_route_rule` take the steps in
   order. Done when a wire runs over a point, through the longer duct and over a second point, the fill counts it in that duct,
   and deleting the duct keeps both points and reports the step.
4. **P3, the editor (S).** The list of the rules shows points and routes to run beside. Choosing a duct for a wire laid by hand
   puts it between its points instead of writing a second rule.

#### Decided

By the maintainer on 2026-12-24.

1. **A general rule may go above a wire laid by hand.** Example: *all cables through path "cable entry"* is moved to the head of
   the list, and a cable has points. The order decides, and the check names each route whose points are not used. It happens
   only when someone moves the rule there. Were points always to win, the list would show an order that does not hold.
2. **Files are converted**, not read in both forms for good. With both, every command, check, merge and export would have to
   look in two places, as today.
3. **`layer` is no step.** As a step it would need a place in the order, and it has none.
4. **Several *beside* steps in one rule** (asked by schnebeck on #1518, in P1 while the format is unreleased). Example: a
   wire follows route A out of a full duct, the automatic routing takes over, and further on it follows route B. The
   steps keep their order with the points; the automatic routing lays each stretch between two steps, also from where it
   leaves A to where it goes over to B. Only the first *beside* may start at the start of the route and only the last
   may run on to its end, so the joints pair up in order (`joint_stretches`). In the command line `follow_route` takes
   `stretch` (from 1; the number after the last adds one). Where the route of a further step is gone, its places lead the
   route as points and the check says so; the first one keeps today's rule (the routes beside it take over its points).
   On a door a route runs beside the first route only for now; P3 shows the further steps in the editor.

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
7. **Do rules wait for 2.43 to change their key?** Example: `-K1` is renamed `-K5` and a wire to it has a rule.
   Recommended: yes; the present key follows the rename already. Plan 2.20 names 2.27 as the item that moves them to
   `ConnectionKey`; that would write the files in a new form now and again with 2.43.
