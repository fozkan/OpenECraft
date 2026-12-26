# Plan 2.39: Working sections and subprojects

Roadmap item [2.39](../phase-2-object-model.md#2-39) (M, needs 2.41 and 3.12), issue
[#1588](https://github.com/nilres/OpenECraft/issues/1588). Decided in
[ADR 0012](../../adr/0012-sections-as-saved-filters.md); design:
[collaboration.md](../../architecture/collaboration.md#working-sections-and-subprojects).

**Status.** PRs 1 and 3 built.

## Done-when

"A subproject limited to a section merges back with only that section changed, and an export honours the filter."
PR 1 gives the second half, PR 4 the first.

## What PR 1 built

- **Stored as a view.** `ViewDef::working_section` marks a view definition as a section. It is a library file of the kind
  `view_definition`, so the project folder, the merge driver, the IDs, the schemas and the rewriting of formats when a
  property is renamed apply to it without a new kind.
- **Evaluation in core** (`openecraft_core::working_sections`), not in `openecraft-view`: the exports and, later, the host
  that checks rights are in or below core. A section selects pages, devices (tags of placed symbols) or cables. A
  filter that fails at an object is an error, not a smaller section.
- **Commands** `list_working_sections`, `define_working_section` and `delete_working_section` (plugin `working_sections`).
  Two sections overlap in the objects both hold; a section of pages holds the devices whose main function is on them
  and the cables first drawn on them.
- **Exports.** `exporters::pages` and `exporters::selected_pages` choose the pages of every page export and read the
  parameter `working_section`. A host that translates the project calls `exporters::fix_section` first, since the filter
  reads the texts as they are stored.
- **Reports.** `working_sections::limited_report` keeps the rows of the report of the whole project that are about an
  object of the section. A connection is in the sections of both its ends. A report whose rows gather several objects
  (nets, hoses, circuits, structure identifiers) or lead to none is refused. The bill of materials and the cable totals are made
  from the devices and cables of the section.

## Later pull requests

| PR | Size | Content | Done when |
| --- | --- | --- | --- |
| **2. Rights per section** | M | A grant is (operation kind, section) for a user or role; the project server evaluates the objects of an operation before and after it (`collab`) | An operation that touches an object outside the granted section, or moves one out of it, is refused with the reason |
| **3. Section table in the editor** (built) | S | A pane with the sections, their objects and overlaps, and a designer with a preview of the objects (`openecraft-panes`, `app::working_sections_ui`), written with the commands of PR 1. The editors come with PR 2, the holders with PR 4 | A section is made, changed and deleted without the command line |
| **4. Subprojects as branches** | L | A branch (3.12) that fixes the objects of a section when it is made; the rest is read-only context; the merge refuses operations outside; the section is held until it is merged or released | The done-when of the item |

Not planned in a pull request yet: sections of functions, terminals and connections (they need the roots in the views),
report definitions with groups and total rows made from the objects of a section, a check and a backup limited to one.

## Risks

- **Boundaries.** A connection between a section and the rest is listed in the sections of both its ends. Rights (PR 2) need a
  rule for such objects of their own.
- **Cost.** A list evaluates every section and each pair of them. Rights ask per operation and need the results kept
  between operations.
