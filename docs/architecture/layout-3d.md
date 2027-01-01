# 3D layout space

Resolves [AG-08](coverage.md#ag-08-3d-layout-space-assemblies-mates-mounting-logic-drilling-and-nc-data-adr)

The 3D layout space holds cabinets, panels, rails, ducts, busbars and devices as placements with a transform and a parent, and the features that say where a part may sit: mounting points, lines, areas and planes. Decision [D-AG08](../roadmap/decisions.md) fixes the order: placement by **handle and mounting-point pairs with snapping first** ([E-16-084](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)), and **parametric constraints** (align, coincide, distance, offset) **stored in the same model from the start**, kept by a constraint solver later (roadmap [6.17](../roadmap/phase-6-beyond.md)), with no storage change. Drilling, NC data, collisions, fill, weight and heat are queries on this model, never stored.

Built on [object-model.md](object-model.md) (a 3D placement is a function placed in a layout space) and [domain-model.md](domain-model.md#functions-placements-and-representations) (the `placements` table). Roadmap item [2.26](../roadmap/phase-2-object-model.md) builds it.

**Conventions.** As in [domain-model.md](domain-model.md): a table is a record kind and a row a record in the project's files ([storage.md](storage.md#storage)); every record has an `id`; `x_id` points to a record; `key` points to a library item. Lengths are in millimetres, angles in degrees: placement geometry is drawing coordinates, like the positions on a page, so it is the one exception to SI storage of property values ([properties.md](properties.md#property-definitions)). They are in the right-handed layout space frame (X red, Y green, Z blue, [E-16-043](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). A transform is a 4x4 matrix stored as translation (3 numbers) and rotation (quaternion, 4 numbers); no scale, because a part has its real size.

## Today's records

The panel layout already holds most of these tables. Item 2.26 extends its records instead of adding a second model beside them ([plan](../roadmap/plans/2-26-layout-space.md)). Where this file and the table below differ, the table says what is built; the rest of the file is the target.

| Table or column here | Record today (`openecraft-model`, `model/panel.rs`) | Difference |
| --- | --- | --- |
| `layout_spaces` | `Enclosure`: `id`, `name`, `kind` (cabinet, room, assembly) | Its place in the project structure is its name (F16.7); no `view_state` (F16.6); `design_space` comes with F16.12 |
| `placements_3d` | `PanelItem` | One record for the front view and the 3D view; `representation` follows from `kind` and the part |
| `parent_id` | `PanelItem::mounted_on` | Support and parent are one: an item without a support belongs to its face |
| `transform` | `face`, `x`, `y`, `z`, `rotation` | In the frame of the face, not relative to the parent; quarter turns only. The pose with a quaternion is a query ([Poses](#poses)), and moving a support writes what it carries |
| `length` | `w` or `h`, the longer one | |
| `mounted_on_id`, `handle_key` | `mounted_on` with `pair` (`handle`, `receiver`) | The receiver is named by its key on the support, not by an ID. A pair without `mounted_on` is one with the face. No `pair`: anywhere on the support |
| `state` | `panel::outside`, computed | Not stored |
| `mounting_features` | Computed from the item, its face, the drill holes of its part (`panel::pairs`) and its mounting points and placement areas (`MountingData::points`, `panel::part_points`) | Keys are the names on the part, not IDs; features of one placement follow later |
| Rail handle | `PanelItem::rail_mount`, from `MountingData::rail` of the part | |
| `plane` features | `Face`, and `MountingPlane` with its two sides; the fronts of items are computed (`panel::types::auto_planes`) | |
| Locked areas | `MountingData::restricted` of the enclosure's part | On parts only, not drawn by the user |
| `constraints` | `Enclosure::constraints` | The space is the record's place, so there is no `layout_space_id`; a reference is an item ID and the key of a point |
| Patterns | `MountingData::holes`, `cutouts`, `patterns` | |
| Another cabinet as a template | Nothing is stored: `panel::similar` compares when asked and adds what the cabinet lacks | The templates are the cabinets of the open project, not those of other projects or of parts |
| `item_types`, `plane_types` | `ItemKind`, `PlaneKind`, with their rules in the table `panel::types` | Built in, library items when a company type is needed |

### Handles and mounting points built in

| Item | Handles | Mounting points |
| --- | --- | --- |
| Device | `start`, `center`, `end`: the points of its rail clip at the left (top) edge, in the middle and at the right (bottom) edge; the nine points of its back; its drill holes | The nine points of its front, its drill holes |
| Mounting rail | The nine points of its back | `line` (anywhere along it), `start`, `center`, `end` |
| Mounting plate, accessory | The nine points of its back, its drill holes | The nine points of its front, its drill holes |
| Duct, busbar | The nine points of its back | |
| Cutout | | |
| Face, side of a mounting plane | | The nine points of the area inside its flanges; a barrier has none |

The nine points are `top_left`, `top`, `top_right`, `left`, `middle`, `right`, `bottom_left`, `bottom`, `bottom_right`, as the face is seen, whichever way the item is turned. Drill holes are `hole1`, `hole2`, … in the order of the part's data, or of the drilling pattern the item is fitted with. On a rail that runs down, `start` is the top. The keys are fixed: they are stored in projects.

A part adds points of its own (roadmap 4.5), to a device, a mounting plate or an accessory: `point:<name>` for a point, `area:<name>:<one of the nine points>` for a placement area. They are handles or mounting points as the part says, stand for a drill hole in the rules below, and one that takes a handle does so wherever the middle of the item comes to lie.

`panel::types` holds the kinds of items and planes as a table: their handles, their mounting points and what those carry. A clip goes on a rail; a point of a back or a drill hole goes on a point of a surface or on a drill hole. The middle of the item has to be on its support.

`panel::pairs::candidate_receivers` gives the mounting points within a reach of a position on the face that a handle can be put on, with the place the item would get. Points come before places on lines, each nearest first: a line is never farther than the points of its own rail, so it would always win.

### Poses

`panel::poses` computes the pose of an item from its record: in its enclosure (`pose`), against its support (`pose_on_support`) and, for an enclosure that stands in a room alone or in a line-up, the pose of the enclosure in the room (`pose_in_room`). `list_placements` gives them with the placement `layout_3d`.

- **Coordinates** are those of the 3D view: x to the right, y up from the bottom of the enclosure, z from the rear wall to the front. Constraints and mounting points keep their own: y down.
- **The item's own axes** are those of its part's model, from its left bottom rear corner: x to the right, y up, z to the front. A rail, duct or busbar has x along it.
- **The rotation** is a unit quaternion `[x, y, z, w]` with `w` not negative.
- **Mirrored faces.** The coordinates of the sides, the rear, the roof and the bottom of a cabinet and of the ceiling of a room are left-handed, and the 3D view draws models left to right the other way round there. A pose cannot mirror: its box, top and front are those drawn, left and right those of the real device.

## Layout spaces

A layout space is an object of its own, not a page ([E-16-043](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). It holds the 3D data and the logic that places parts; deleting it deletes its placements but never the devices of the project, which stay as unplaced functions.

**`layout_spaces`**

| Column | Type | Meaning |
| --- | --- | --- |
| `id` | ID | Identity |
| `name` | text | Shown name; editable, not unique by itself |
| `kind` | enum | `cabinet`, `room`, `design_space` (an imported fixed volume, [E-16-183](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `structure_id` | ID | Place in the project structure ([ids-and-names.md](ids-and-names.md#ids)); a layout space is a structure scope for its devices |
| `source_key` | library key | The macro or design space it was made from, empty when drawn |
| `view_state` | JSON | Saved named views (viewpoint, section planes, visible layers), per [E-16-062](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md); a view is not content and creates no operation history |
| `locked_areas` | rows | Restricted placing and cut-out areas, see [Mounting features](#mounting-features) |

**Copying a layout space** copies its placements, features and constraints with new IDs and adapts the structure identifiers of the devices ([E-16-065](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). The relations between copied rows are remapped in one operation.

## Placements

A 3D placement is a row of the `placements` table of [domain-model.md](domain-model.md#functions-placements-and-representations) with `type_key` of a 3D representation type and `container_id` of a layout space. Its 2D columns `x`, `y`, `rotation` and `mirror` are replaced by the columns below; one table keeps cross references, selection and "first reference" working across 2D and 3D. The columns here live in a side record kind `placements_3d` keyed by the placement `id`, so a 2D placement carries nothing it does not use.

**`placements_3d`**

| Column | Type | Meaning |
| --- | --- | --- |
| `placement_id` | ID | The placement |
| `parent_id` | ID | Parent placement or none for the layout space itself; the assembly hierarchy (cabinet, panel, rail, device on the rail) |
| `transform` | translation + quaternion | Pose **relative to the parent**; the world pose is derived by the query `world_pose` |
| `representation` | enum | `model` (the part's 3D macro or mesh), `box` (cuboid from the part's width, height and depth when it has no macro, [E-16-047](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)), `cutout` (manufacturing placeholder, [E-16-071](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)), `length_item` (rail, duct, busbar with a length, [E-16-070](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `length` | number | Length of a `length_item`, otherwise empty; changing it is `set_length` ([E-16-080](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `local_points` | JSON or none | Local connection point pattern; empty means the part's pattern is used (see [Patterns](#patterns)) |
| `fixed` | bool | An item on a base point or fixed by the user cannot be moved by the solver or by arrangement commands ([E-16-091](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `mounted_on_id` | ID | The mounting feature this placement sits on, when it was placed by a pair; empty for a free placement |
| `handle_key` | text | The handle of the part used for the pair ([Pairing](#pairing-handle-and-receiver)) |
| `options` | flags | `consider_clearance`, `add_to_cabinet` ([E-16-194](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `state` | enum | `placed`, `outside_parent` (moved out of its panel; a check reports it, normal placement rejects it, [E-16-020](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |

**Rules.** *Rejected:* a parent chain that loops; a placement whose parent is in another layout space. *Checked:* `state` is `outside_parent` when the bounding box leaves the mounting surface it sits on. *Derived:* the world pose, the world bounding box and the bounds of an assembly (parent plus children). The parent relation is the only hierarchy; a group of 3D objects with one handle ([E-16-087](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) is a placement with `representation = model` and no part, whose children move with it.

**Moving a parent** changes one `transform`; children follow because their pose is relative. This keeps a panel move at one row, however many devices are on it.

## Mounting features

A mounting feature is something on a part or placement that can receive a part or be placed. The kinds are those of EPLAN's mounting aids: point, line, area, plane, grid, base point ([E-16-088](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-089](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-090](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-091](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-092](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). Features of a part live in its library item (`patterns`, [domain-model.md](domain-model.md#part-references-and-function-templates)) and are copied to a placement only when the user makes them local, like a connection point pattern ([E-16-099](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)).

**`mounting_features`**

| Column | Type | Meaning |
| --- | --- | --- |
| `id` | ID | Identity |
| `owner_id` | ID | The placement (local feature) or the part key (library feature) |
| `kind` | enum | `point`, `line`, `area`, `plane`, `grid`, `base_point` |
| `role` | enum | `handle` (the thing to place) or `receiver` (the mounting point that takes it), see [Pairing](#pairing-handle-and-receiver) |
| `name`, `description` | text | Taken optionally from an existing feature ([E-16-097](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `frame` | translation + quaternion | Pose in the owner's frame; the Z axis is the surface normal, so the point orients the placed object ([E-16-088](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `geometry` | JSON | By kind: a point has none; a line has start and end; an area has an outline and the nine automatic handle positions ([E-16-085](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)); a grid has X and Y increment and count ([E-16-090](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), counts not both 1) |
| `origin_kind` | enum | `automatic`, `user` (shown orange or green, [E-16-084](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `visible_when_used` | bool | A feature shown only while it is used ([E-16-098](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |

### Features by kind

| Kind | Receives or places | Degrees of freedom it leaves (of the six: 3 move, 3 turn) | Reference |
| --- | --- | --- | --- |
| `point` | A point, surface or line of another object; takes the Z direction of its surface; XY turns in 90 degree steps or a free angle | Turn about Z (4 or free, per `rotation_rule`) | [E-16-088](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `line` | Items along a fixed-length item (cable clamps on a C-rail) | Slide along the line; turn about the line normal | [E-16-089](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `area` (placement area) | A macro's attaching surface and its turn directions; its position sets the mounting depth | Move in the plane; turn about Z | [E-16-085](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `plane` (mounting surface) | Any part placed on a face; X and Y axes and size are editable | Move in the plane; turn about Z | [E-16-092](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-093](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `grid` | Parts only where grid lines cross (a maker's hole pattern) | None except turn, per `rotation_rule` | [E-16-090](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `base_point` | A fixed accessory or enclosure corner; named (frame corners 1 to 8, housing corners 9 to 24, user points 1 to 100) | None: fixed | [E-16-091](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-195](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |

`rotation_rule` is one of `fix`, `free`, `r45`, `r90`, `r180` ([E-16-194](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)); it belongs to the pair, not to the feature.

### Locked areas

A locked area is a rectangle on a `plane` with `purpose` `no_placing` or `no_cutout` ([E-16-072](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-073](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). A no-cutout area hides drilling patterns inside it from the derived drilling and from exports, on both sides of the item. It is a feature row with `kind = area`, so it moves with its plane.

### NC surfaces

A plane has `nc_field` (four lines, the field size production sees, [E-16-094](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)), set only on planes suited to NC machining: front of a panel, outside of a rear or side panel, inside of a flange plate. The origin is fixed at the lower-left crossing and is not movable ([E-16-093](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)).

## Pairing: handle and receiver

A handle is the point or area of the placed object; a receiver is the mounting point that takes it ([E-16-084](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). A pair is allowed when the handle's logic names the receiver or allows all of them ([E-16-096](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)).

**`handle_logic`**

| Column | Type | Meaning |
| --- | --- | --- |
| `handle_id` | ID | The handle feature |
| `allow_all` | bool | True (default): every receiver of the project fits |
| `receiver_keys` | list of text | When `allow_all` is false: the receiver names that fit |
| `rotation_rule` | enum | `fix`, `free`, `r45`, `r90`, `r180` |

**Snap query.** `candidate_receivers(placement, handle, cursor)` returns receivers in the layout space that the handle may pair with, within the snap radius of the cursor, nearest first, with the transform the placement would take. It uses the bounding volume tree of [speed.md](speed.md) and must answer within the 1 ms hit-test budget.

**Pairing is stored as the result.** A placed part stores `mounted_on_id` (the receiver) and its `transform`; there is no hidden pairing state. Re-pairing is one operation (`mount`), which sets both.

## Constraints

Constraints are stored from the start and are inert until a solver exists. They are rows like others, with IDs, so the later solver changes no storage ([D-AG08](../roadmap/decisions.md)).

**`constraints`**

| Column | Type | Meaning |
| --- | --- | --- |
| `id` | ID | Identity |
| `layout_space_id` | ID | The space |
| `kind` | enum | `coincide` (a point on a point, a face on a face), `align` (axes or edges parallel or on one line), `distance` (between two references), `offset` (a fixed offset from a reference), `angle`, `fix` ([E-16-194](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md): fix and free rotation exist as mate types too) |
| `refs` | ordered list of (placement ID, feature ID or face) | The references; arity by kind (two for most, one for `fix`) |
| `parameters` | typed columns | `value` in mm (signed for `offset`) or degrees, `axis`, and `at`, the place of a `fix` |
| `driving` | bool | A driving constraint is to be satisfied; a non-driving one only measures (a dimension) |
| `state` | enum | `satisfied`, `broken`; a **derived** value given by the query `constraint_state`, never in a file |

**Without a solver.** `constraint_state` evaluates each driving constraint on the current transforms within a tolerance (default 0.01 mm, 0.01 degrees) and reports `satisfied` or `broken`. Moving a placement with a driving constraint does not stop the move; it makes the constraint `broken`, and a check reports it as a warning. This lets constraints be drawn, shown and checked in the first release.

**Mate types of EPLAN map to the same table.** Face, point, line, fix, free rotation, grid and grid line ([E-16-194](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) are the pairing between a handle and a receiver (stored as `mounted_on_id` and `rotation_rule`), not constraints; a mate is thus a stored pairing, and a constraint is an additional relation the user states. An imported mate of a STEP assembly is read as a pairing when it has a handle and receiver, and as a constraint otherwise.

## Patterns

Patterns repeat data across parts so a part is defined once. They live in the part's library item (`patterns` section) and are used by placements.

| Pattern | Holds | Used by | Reference |
| --- | --- | --- | --- |
| Drilling | Holes (drill, thread), rectangles, slots, hexagon, octagon, user outlines, each with position, size, depth and side | The derived drilling and NC data; inherited between touching copper items | [E-16-071](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-170](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-181](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| Cut-out | A shape that penetrates an item with coordinates and material thickness; a placeholder, not 3D geometry | Panels, sheets, copper items | [E-16-071](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| Connection | Per point: designation, plug designation, level, position (X Y Z), routing direction, direction vector, additional length, connection category and dimension | Routing and wire termination | [E-16-099](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-100](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| Grid | X and Y increments and counts | The `grid` feature | [E-16-090](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |

**Connection pattern rules.** The points belong to the part. A placement may make them local ([E-16-099](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)): this copies the points to `placements_3d.local_points`, cuts the link to the part, and each point can then be edited. The status of a local point against the part (`equal`, `additional`, `error`) is derived. *Checked:* a point lies within the geometry of the device; a point outside prevents routing ([E-16-099](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). Per-point logic that is not geometry (signal, potential, direction) is in [AG-27](coverage.md#ag-27-connection-point-logic).

**Importing patterns.** Drilling patterns come from vendor machine files and from DXF or DWG layers (drill holes, threads, outlines, items) through import schemes ([E-16-180](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-181](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). Import writes the pattern into a library item with an operation; the importers are plugins.

## Item and plane type registry

A registry gives every kind of item its rules, so code never branches on a name. Entries are library items (`layout/item_types/`, `layout/plane_types/`), like representation types ([domain-model.md](domain-model.md#functions-placements-and-representations)).

**`item_types`** (library)

| Column | Meaning |
| --- | --- |
| `key` | `enclosure`, `mounting_panel`, `door`, `side_panel`, `rail`, `duct`, `busbar`, `device`, `cutout`, `copper`, ... |
| `function_definition_keys` | Function definitions that get this type (body, mounting panel, door, panel, partition, floor sheet, flange plate, [E-16-092](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `has_length` | A length item ([E-16-070](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `auto_planes` | Planes generated on placement (the faces of a body, a panel's front) |
| `default_features` | Features every item of the type gets (for example nine handles on a placement area, [E-16-085](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |
| `nc_capable` | Whether its planes can have an `nc_field` |
| `weight_rule`, `heat_rule` | How its weight and dissipation count in totals |

**`plane_types`** (library): `mounting`, `master`, `opposite`, `profile` ([E-16-196](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) with the meaning "face a part is placed on", "the plane of a pattern's origin", "the face behind it", "a cross-section of a profile"; each says whether placing is allowed and whether it takes an `nc_field`.

**Automatic planes.** A part with no plane and no macro is a cuboid with none ([E-16-092](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)); its planes are added by hover, by placement (only if it has none) or by the type's `auto_planes`. These are operations, so they can be undone.

## Copper

Bent copper items (busbars) are length items with a path ([E-16-164](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)): a form (path), bending positions (radius, flat or edgewise per position, [E-16-196](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) and a `bundle_id`. Bundles ([E-16-167](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) are a small table of `id`, `name`, `number` and members. The **unfolded length and bending table** ([E-16-169](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-171](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) are queries on the path, never stored. A busbar laid on another inherits holes while their faces overlap ([E-16-170](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)); that inheritance is the query `inherited_drilling`.

## Operations

Every change is an operation ([operations.md](operations.md)); a drag is one undo step, written when it ends.

| Operation | Effect |
| --- | --- |
| `create_layout_space(kind, name)`, `delete_layout_space`, `copy_layout_space` | Spaces |
| `place(part, layout_space, parent, transform)` | Creates the function placement, the 3D row and the placement |
| `move(placement, transform)` | Sets the transform; rejects a loop or a different space |
| `mount(placement, handle, receiver, rotation)` | Sets `mounted_on_id`, `handle_key` and the transform from the snap result |
| `reparent(placement, parent, keep_world)` | Changes the parent; with `keep_world` the transform is recomputed |
| `set_length(item, length)` | Length items |
| `add_feature`, `edit_feature`, `delete_feature` | Mounting features, locked areas and planes |
| `set_handle_logic(handle, allow_all, receivers)` | The logic of a handle |
| `localise_points(placement)` | Makes the connection pattern local |
| `add_constraint`, `edit_constraint`, `delete_constraint` | Constraints; state is never edited |
| `add_panel_dimension`, `edit_panel_dimension`, `delete_panel_dimension`, `set_layout_units` | Dimensions on a face and the units of the layout; the measured value is never stored |
| `arrange(placements, mode)` | Align horizontally or vertically, distribute evenly, line up without gaps ([E-16-105](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-106](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-107](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)); one transaction of `move`s |
| `exchange_surface(a, b)` | Swaps the equipment of two planes ([E-16-114](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) |

**Arrangement and snapping are command logic, not storage.** `arrange` reads positions and writes `move`s; it works on one plane or rail only and skips `fixed` placements.

## How a solver proposes transforms later

Roadmap [6.17](../roadmap/phase-6-beyond.md) adds a solver. It changes nothing stored: it is a query that reads placements, features and constraints and returns a **proposal**, a list of `move` operations.

1. Input: a layout space, a set of driving constraints (all, or those touching a moved placement), the `fixed` placements as anchors.
2. The solver finds the placements that can move (not `fixed`, not on a `base_point`), solves the constraints within the degrees of freedom the pairings leave ([Features by kind](#features-by-kind)), and returns one `move` per changed placement, with the constraints it could not satisfy listed as `broken`.
3. The editor shows the proposal (a preview) and applies it as **one transaction**; an agent applies it through the same operation API. A solver result is thus never written directly.
4. Because the proposal is a list of operations, it is undoable, logged and visible in history like any edit, and it works on a branch.
5. Over-constrained or conflicting sets are reported, not forced: the result names the constraints in conflict.

A first version of the solver may be a plugin ([automation.md](automation.md)) that the engine calls by name; built-in and third-party solvers use the same entry point.

## Derived data

None of these is stored. Each is an incremental, cached query ([queries.md](queries.md)) on placements, features and parts; an edit recomputes only the affected plane or assembly.

| Query | Result | Reference |
| --- | --- | --- |
| `world_pose(placement)` | World transform from the parent chain | this file |
| `drilling(plane)` | Holes and cut-outs on a plane: part patterns transformed to the plane, minus no-cutout areas, plus inherited copper holes | [E-16-071](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-073](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-170](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `nc_data(plane, machine)` | Machine records for a plane's `nc_field`, in the format of a machine scheme; exported as files by an exporter | [E-16-037](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-094](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-173](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `collisions(layout_space)` | Pairs of placements whose bounds overlap, with clearances where `consider_clearance` is set; the same query backs the check while placing | [E-16-108](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-109](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `fill(duct_or_path)` | Fill ratio from routed connections ([queries.md](queries.md#routing)) | [E-16-156](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `weight(layout_space)` | Own weight plus parts plus routed connections | [E-16-192](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `dissipation(layout_space)` | Total power loss and a heat map | [E-16-187](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-189](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `constraint_state` | `satisfied` or `broken` per constraint | this file |
| `mounting_list` | A report of the placements (parts, quantities, positions) | [E-16-055](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `copper_unfold(item)` | Unfolded length and bending table | [E-16-169](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-171](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |
| `model_view(layout_space, view)` | The projection a model-view page shows; the page stores the view settings, not geometry | [E-16-124](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-125](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md) |

**Model views** are an object on a page ([E-16-124](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)): `layout_space_id`, viewpoint and style, scale, a selection scheme for content ([E-16-131](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)) and labelling and dimensioning schemes. The page shows the query result; it updates when the layout changes unless `frozen`.

**Exchange.** A design space is imported as a `design_space` layout space with its planes; the layout and NC data go back as an export of the same queries ([E-16-183](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-184](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md), [E-16-186](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/16-panel-layout.md)). Importers and exporters are plugins.

## Speed budgets

These add to [speed.md](speed.md) and are enforced by the same CI benchmarks (a layout space of 2,000 parts).

| Operation | Target |
| --- | --- |
| Frame while orbiting or dragging a placement | < 16 ms |
| `candidate_receivers` while dragging | < 1 ms |
| `move` of a panel with 500 children | < 16 ms (one row written) |
| `collisions` after moving one placement | < 5 ms |
| `drilling` of one plane with 500 holes | < 50 ms |
| `weight`, `dissipation` after one edit | < 100 ms |
| Open a layout space of 2,000 parts | < 1 s |

How they are met: a bounding volume tree per layout space with world bounds cached per assembly; the pose of children is relative, so a move of a parent touches one row; derived queries cache per plane and recompute only the planes an edit touched; the scene uses instancing for repeated parts.

## Open points

| Point | Note |
| --- | --- |
| Constraint set | The kinds above are the first set; `angle` and `fix` may be dropped if a solver does not need them |
| Tolerance | 0.01 mm and 0.01 degrees are a proposal |
| Imported mates | Whether to keep all STEP mates as constraints or only the pairings is to be tried on real files |
| Harness design | Depends on [AG-26](coverage.md#ag-26-scope-of-harness-and-cable-design-adr); it will use these placements and the `line` kind ([D-AG26](../roadmap/decisions.md)) |
