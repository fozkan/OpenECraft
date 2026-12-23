# Plan 2.26: 3D layout space

Roadmap item [2.26](../phase-2-object-model.md#2-26) (L, needs [2.19](../phase-2-object-model.md#2-19) and
[2.22](../phase-2-object-model.md#2-22)). Issue [#1437](https://github.com/nilres/OpenECraft/issues/1437). Decided in
[ADR 0011](../../adr/0011-3d-snap-pairs-then-constraints.md): pairs of a handle and a mounting point first,
constraints stored in the same model from the start, no solver (that is [6.17](../phase-6-beyond.md#6-17)). Tables:
[layout-3d.md](../../architecture/layout-3d.md); its section
[Today's records](../../architecture/layout-3d.md#todays-records) says which record holds which table.

Written by lane A. Cited code is `master` at `971c3a2d4`.

## Done-when

A part snaps by handle and mounting-point pair onto a rail, and a stored constraint reloads without data loss. PR 1
gives the first half, PR 2 the second.

## What exists today

The panel layout is already a 3D model. What the front view draws and what the 3D view draws are the same records.

- **Spaces.** `Enclosure` (`openecraft-model`, `model/panel.rs`) has an ID, a name, a size, its items and its kind:
  cabinet, room or open assembly. Line-ups (`bayed_to`), a place in a room (`room`, `site`) and a level of a building
  (`level`) relate enclosures to each other.
- **Placements.** `PanelItem` has an ID, a kind, its device by ID, its part, a face, `x`, `y`, `z`, a size and a turn in
  quarters. `face_frame` and `to_enclosure` give its place in the enclosure in 3D.
- **The assembly hierarchy.** `PanelItem::mounted_on` names the support (a rail, a plate, another device).
  `carry_mounts` moves what is mounted along; `can_mount` refuses loops and supports on another face.
- **Snapping.** `snap_to_rail` seats a device on a rail by the rail datum of its part (`RailMount`: offset of the clip
  from the middle and its depth); `snap_device` also puts it against a neighbour. Anchors (`Align`) hold an item to the
  edges of its face.
- **Planes.** The faces of an enclosure (`Face`) and mounting planes with two sides (`MountingPlane`).
- **Patterns.** Holes, cutouts and further drilling patterns of a part (`MountingData`), restricted areas of an
  enclosure (`RestrictedArea`). Drilling, collisions, fill, weight and heat are derived.
- **Representations.** `list_placements` (2.19) gives a panel item of a device as the `panel_2d` placement of its main
  function.

**The gaps.** A device meets a rail only by the middle of its clip, anywhere along the rail: no point of either can be
named, so "left edge on the end of the rail" cannot be said or kept. Accessories, plates and further devices have no
points at all. No record relates two placements, except for the support. Turns are quarters in the face.

## Design decisions

1. **The present model is extended; there is no second one.** `Enclosure` is the layout space and `PanelItem` the
   placement. There are no tables `layout_spaces` and `placements_3d` beside them: two models of one cabinet would have
   to be kept equal by every command, import and export (135 source files name these records today).
2. **One placement for the 2D and the 3D view.** The front view, the mounting pages and the 3D view draw the same
   `PanelItem`, so an edit in one shows in the others without a rule that copies it. `panel_2d` and `layout_3d` are two
   views of the one placement, not two placements to keep in step.
3. **Coordinates stay in the frame of the face.** `x`, `y`, `z` are not made relative to the support. The pose in the
   space and the pose relative to the support are queries (PR 3). A move of a panel therefore writes its items too,
   as `carry_mounts` does today, in one undo step.
4. **Points are derived first, stored later**, as the representation types of 2.19 were. The handles of a device and
   the mounting points of a rail follow from their place, size and rail datum. Points of a part's own (drill holes,
   the points of a maker's 3D macro) come to the part with [4.5](../phase-4-parity/README.md#4-5).
5. **A pair is stored on the placement**: `PanelItem::pair` with the keys of the handle and of the receiver; the support
   is `mounted_on`. It is written only where it says more than today's snapping. A device that sits anywhere along its
   rail has none. `pairs::holds` compares the two points, so a pair that no longer fits is seen and never trusted.
6. **Every pair gives a state the present code knows.** A device mounted by a pair is `seated_on` its rail, with the
   place `snap_to_rail` gives across the rail. Drilling, fastening, routing and the parts lists need no change.
7. **A constraint is a record of its space**: `Enclosure::constraints`, each with an ID, a kind, its references (item
   ID and point key) and its parameters. Its state is computed and not in the file. A move never stops at a
   constraint; the check reports it as broken.
8. **A reference that leads nowhere is kept.** Deleting an item leaves its constraints, which the check reports, so that
   undo, a merge and a device placed anew lose nothing silently. `delete_constraint` removes them.

## Older projects

- Nothing is converted. A file without `pair` and `constraints` is complete and reads as before; its rail devices are
  mounted "on the line", which is what no pair means.
- A project that holds a pair or a constraint is written in `NEWEST_FORMAT` (`Project::holds_newest`). 0.1.7 refuses it
  with its message instead of dropping the records on a save. Every other project keeps its format.
- The records stay in `data/layout.json`, so the folder layout does not change. Two branches that each add a
  constraint merge, because the merge driver merges lists by `id`.

## Pull requests

### PR 1: Mounting by handle and mounting point on rails (M)

- `panel::pairs`: the handles of a device (`start`, `center`, `end`, at the clip), the mounting points of a rail (`line`,
  `start`, `center`, `end`), `mount`, `holds`. `PanelItem::pair`.
- The commands `list_mounting_points` and `mount_panel_item` of the plugin `panel`.
- A pair ends when the item is moved off its point, is copied without its rail, or loses its rail. It moves along
  with the rail.
- Done when: a device snaps with its right edge onto the right end of a rail, and the pair is there after a reload as
  a folder and as a file.

### PR 2: Constraint records and their check (M)

- `Enclosure::constraints`: the kinds `coincide`, `align`, `distance`, `offset`, `angle`, `fix`; parameters `value`
  (signed for an offset), `axis` and, for `fix`, the place `at`; the flag `driving`. Points are the corner of an item
  (`origin`) and the points of PR 1.
- The commands `list_constraints` (with the computed state), `add_constraint`, `edit_constraint`, `delete_constraint`.
- The check `layout_constraints`: a warning for each driving constraint that is broken or leads to an item that is gone.
- A device placed anew in its enclosure (`place_cabinet_device`) keeps its constraints. Copies of items, macros and
  patterns do not take constraints along yet.
- `file_check` accepts a constraint whose item is gone; the merge driver is tested with a constraint added on each side.
- Done when: a constraint of each kind reloads equal from a folder and from a file, and moving a part turns it `broken`.

### PR 3: Poses and spaces as queries (S)

- `pose(item)` gives the translation and the rotation (quaternion) in the space and relative to the support, for rooms
  with their line-ups too. `candidate_receivers(item, handle, at)` gives the points in reach, nearest first.
- `list_placements` gives the pose, and the type `layout_3d` beside `panel_2d` for the same item.
- A bench holds the limit of [layout-3d.md](../../architecture/layout-3d.md#speed-budgets): candidates below 1 ms at
  2,000 items.
- Done when: a test compares the pose with the box the 3D view draws, on every face and both sides of a plane.

### PR 4: Points on plates, planes and other supports (M)

- Mounting points of mounting plates, faces and planes (corners, edge middles, middle), the nine points on the back of
  any item, and the drill holes of a part. So a rail goes with its end on the corner of a plate, and an accessory on a
  device.
- The rule which handle fits which receiver, and the item and plane types as a built-in table (`panel::types`) read by
  it, by `auto_planes` and by the choices of the editor.
- Done when: a rail snaps by its left end onto a corner of a plate and an accessory by a drill hole.

### PR 5: Pairs in the editor (M)

- While an item is dragged or placed in the front view and in the 3D view, the points in reach are marked, the handle
  is changed with a key, and the drop makes the pair. The pair is shown and changed in the properties.
- Done when: a harness test drags a device by its left edge onto the end of a rail in both views.

### PR 6: Constraints in the editor (M)

- Drawn in both views with their state, made from two chosen points, edited in the properties, listed in a pane.
- Done when: a harness test makes a distance between two devices and sees it broken after a move.

PR 1 and PR 2 can be reviewed in either order. PR 3 and PR 4 need PR 1; PR 5 needs PR 3 and PR 4; PR 6 needs PR 2 and
PR 5. 2.16 and 2.27 can start after PR 3, 2.42 after PR 4.

## Not in this item

| Work | Where |
| --- | --- |
| Main functions over all representations, 3D placements counted there, the check for a main function not placed | [2.16](../phase-2-object-model.md#2-16) |
| Routing networks as records with nodes on placements | [2.27](../phase-2-object-model.md#2-27) |
| The solver, and items that follow their constraints | [6.17](../phase-6-beyond.md#6-17) |
| Mounting points, placement areas and handle logic stored on parts, their editor and their import from 3D macros | [4.5](../phase-4-parity/README.md#4-5) |
| Panel pages edited as drawings | [4.8](../phase-4-parity/README.md#4-8) |
| Exchange of mounting surfaces, groups with a handle | [F16.4](../phase-4-parity/16-panel-layout.md#f16-4) |
| Free angles, rails along a curve | [F16.3](../phase-4-parity/16-panel-layout.md#f16-3) |
| Names, structure identifiers, saved views and copies of spaces | [F16.6](../phase-4-parity/16-panel-layout.md#f16-6), [F16.7](../phase-4-parity/16-panel-layout.md#f16-7) |
| Model views on pages, NC records, copper, imported design spaces | [F16.9](../phase-4-parity/16-panel-layout.md#f16-9), [F16.10](../phase-4-parity/16-panel-layout.md#f16-10), [F16.17](../phase-4-parity/16-panel-layout.md#f16-17), [F16.12](../phase-4-parity/16-panel-layout.md#f16-12) |

## Assumptions

Open for the maintainer. The pull requests take the recommended answer.

1. **Is the enclosure the layout space?** Example: `+CAB1` and `+CAB2` stand bayed in a room. Recommended: each is a space
   of its own, as today, and the room is one too. The other way is one space that holds both cabinets; every command,
   import and page that names an enclosure would then change.
2. **Is one placement enough for 2D and 3D?** Example: `-K1` is moved in the front view. Recommended: it is the same item
   in the 3D view, so it moves there too. EPLAN keeps a 2D panel layout and a 3D layout as two placements, which can
   differ.
3. **Do coordinates stay in the frame of the face?** Example: a plate with 500 devices is moved by 10 mm. Recommended: yes;
   500 items are then written in one undo step. With coordinates relative to the support one record is written, but
   every reader and every file changes. The budget "one row written" of layout-3d.md is given up; its time stays.
4. **What happens to a pair when the device is moved?** Example: `-K1` sits with its left edge on the end of the rail and
   is dragged 30 mm along. Recommended: it stays on the rail and the pair ends. The other way is to refuse the move.
5. **What happens to a pair when the rail gets longer?** Example: `-K1` sits on the right end and the rail grows by 50 mm.
   Recommended: the device stays and its pair is reported as not holding; mounting it again puts it on the new end.
   Following by itself is the work of the solver (6.17).
6. **May a constraint cross enclosures?** Example: a distance between a device in `+CAB1` and one in `+CAB2`. Recommended:
   not now. A record in the room can name both later, without a change of the form.
7. **What happens to a constraint when its item is deleted?** Example: a distance from `-K1` to `-K2`, and `-K2` is
   deleted. Recommended: it stays and the check reports it until it is deleted or edited.
