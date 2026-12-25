# Plan 4.2: Several representation types in one macro

Roadmap item [4.2](../phase-4-parity/README.md#4-2) (M, needs [2.19](../phase-2-object-model.md#2-19) and
[3.4](../phase-3-project-file.md#3-4), both done). Issue [#1745](https://github.com/nilres/OpenECraft/issues/1745).
Builds on [ADR 0017](../../adr/0017-macros-as-component-classes.md), point 2: "a macro may hold any of these, one per
representation type", and on the representation types of [plan 2.19](2-19-placements.md)
(`openecraft-model::representation`). It does not build what [plan 2.49](2-49-macro-classes.md) covers (parameters,
bindings, combinations, the project keeping its macros, live instances).

Written by Computer C. Cited code is `master` at `49c76aebe`.

## Done-when

One macro holds multi-line, single-line, panel layout and pre-planning, and placing it on each kind of page draws the
matching one (PR 1, by command; PR 2 in the editor).

## Where it stands

- **The macro** (`crates/openecraft-design/src/macros.rs`) holds one drawing, `clip`, and its variants, each a drawing of
  the same kind. Nothing says which representation type the drawing is: a macro of single-line symbols is placed on a
  schematic page as readily as one of multi-line symbols.
- **Panel layout macros** are a separate record, `PanelMacro` (`openecraft-model::panel`), kept in the project (library
  kind `macro`) and placed into an enclosure by `insert_panel_macro`.
- **Pre-planning** names a page macro per planned device (`PlannedDevice::macro_name`) that generates its schematic;
  segment templates (`SegmentTemplate`) hold planned devices, but no macro does.
- **Representation types** are derived from where a placement sits (2.19 PR 1): `multi_line`, `single_line`,
  `panel_2d`, `preplanning` and eight others.
- **The placed macro** (`MacroBox`) names its macro and variant; an update pastes the macro's `clip` again.

## Design

1. **The macro's own drawing keeps its place.** `Macro::representation` names its type, empty for `multi_line`, so
   every macro there is reads as before. Further types are a list, `Macro::representations`, one entry per type, each
   holding what its surface needs:

   | Type | Holds | Placed on |
   | --- | --- | --- |
   | `multi_line` | a clip | a schematic page (and every page kind not below) |
   | `single_line` | a clip | an overview page |
   | `panel_2d` | a `PanelMacro` (items relative to a face) | a mounting layout: the enclosure it shows |
   | `preplanning` | planned devices | a pre-planning segment |

   The four keys are those of `representation::TYPES`; other types (P&ID, fluid, topology) can join the list later
   without a format change.
2. **The page picks the type** (`macros::page_representation`): mounting layout, `panel_2d`; overview page,
   `single_line`; every other page, `multi_line`. A macro without the type of the page is placed with its own drawing,
   as today, so nothing changes for macros without further types. On a mounting layout or in a segment, a macro without
   that type is refused, naming the type.
3. **One command places all four.** `insert_macro` takes `page` or `segment`. On a drawing page it pastes the clip of
   the page's type and records the box; on a mounting layout it inserts the panel items into the enclosure as a group
   (as `insert_panel_macro` does); with `segment` it adds the planned devices (a tag the segment has is left out, as
   with segment templates). Placeholders are filled in all four: texts and tags of the clips, tags and parts of panel
   items, tag, kind, description, voltage, part and macro of planned devices.
4. **One command adds a type.** `set_macro_representation` returns the macro with a type added or replaced, from items
   of a page (multi-line, single-line), panel items of a mounting layout, or the planned devices of a segment. Like
   `make_macro` it changes no project. Panel items keep their tags, so `{TAG}` in them names the same device as the
   schematic.
5. **The box remembers the type.** `MacroBox::representation` names it when the placed drawing was not the macro's own,
   so updating a box placed on an overview page takes the single-line drawing again.
6. **Further types belong to the macro, not to a variant.** Variants (and 2.49's `variant` parameter) choose among
   drawings of the macro's own type. Per-variant representations wait until EPLAN import needs them (4.3, 2.49 PR 4).

## File format

- **Macro libraries:** two new fields, left out when empty; libraries without them load and save byte for byte. 0.1.7
  reads a library with them, ignores the further types and drops them when it saves the library (the macro file has no
  version; the changelog says so).
- **Projects:** `MacroBox::representation`, left out when empty. Every project is written in `NEWEST_FORMAT`
  (2026.12.24), which no release reads yet, so no new format and no converter are needed; the doc comment of
  `NEWEST_FORMAT` lists the field. Files from before have no such field and update as before.

## Pull requests

### PR 1: Model and placing by command (M) — this PR

- `MacroRepresentation`, `Macro::representation(s)`, `as_representation`, `for_page`, `panel`, `planned`,
  `set_representation`; `MacroBox::representation`.
- `insert_macro` with `page` or `segment`; `set_macro_representation`. The editor's macro list and Insert center place
  the drawing of the open page's type.
- Done when: a test builds one macro with all four types and places it on a schematic page, an overview page, a
  mounting layout and in a segment, each drawing its own; a macro without further types places as before.

### PR 2: Editor (M)

- The macros pane shows the types a macro holds and adds one from the selection of the open page (schematic,
  overview, mounting layout) or a segment of the pre-planning pane.
- Placing a macro from the macro list or the Insert center on a mounting layout inserts its panel items (the panel
  view's insert tool); in the pre-planning pane, "Insert macro" adds its planned devices.
- Done when: a harness test places one macro on each of the four.

### PR 3: Page macros and documentation (S)

- A page macro with a single-line drawing inserted after an overview page becomes an overview page.
- Documentation of the macros pane in four languages.

PR 2 and PR 3 need PR 1 and can be reviewed in either order.

## Not in this item

| Work | Where |
| --- | --- |
| Macro projects that generate macros of every type | [4.3](../phase-4-parity/README.md#4-3) |
| Representation type, version and source shown on the box, navigator tree of boxes | [F12.4](../phase-4-parity/12-macros.md#f12-4) |
| Parameters, bindings, combinations, live instances | [2.49](2-49-macro-classes.md) |
| P&ID, fluid, topology and 3D layout types in a macro | Later; the list takes them without a format change |
