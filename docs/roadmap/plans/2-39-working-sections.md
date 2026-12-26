# Plan 2.39: Working sections and subprojects

Roadmap item [2.39](../phase-2-object-model.md#2-39) (M, needs 2.41 and 3.12), issue
[#1588](https://github.com/nilres/OpenECraft/issues/1588). Decided in
[ADR 0012](../../adr/0012-sections-as-saved-filters.md); design:
[collaboration.md](../../architecture/collaboration.md#working-sections-and-subprojects).

**Status.** PRs 1 to 3 built.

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

## What PR 2 built

- **Grants.** A grant whose scope is `project/section` in the access settings of the project server; the operation kinds are
  the rights `edit_pages` and `edit_project` of its role. Older servers and clients read it as a grant on no project.
- **The check** (`openecraft_core::collab::SectionRights`) runs on every save, on the project properties and on the
  inspection results. The server sees whole projects, so it judges the operations of the comparison with the stored one.
  The rules are in [access control](../../access-control.md#rights-on-a-working-section).
- **Not built:** the editor does not show what is outside a section before the save.

## Later pull requests

| PR | Size | Content | Done when |
| --- | --- | --- | --- |
| **3. Section table in the editor** (built) | S | A pane with the sections, their objects and overlaps, and a designer with a preview of the objects (`openecraft-panes`, `app::working_sections_ui`), written with the commands of PR 1. It does not show yet who may edit a section; the holders come with PR 4 | A section is made, changed and deleted without the command line |
| **4. Subprojects as branches** | L | A branch (3.12) that fixes the objects of a section when it is made; the rest is read-only context; the merge refuses operations outside; the section is held until it is merged or released | The done-when of the item |

Not planned in a pull request yet: sections of functions, terminals and connections (they need the roots in the views),
report definitions with groups and total rows made from the objects of a section, a check and a backup limited to one.

## Risks

- **Boundaries.** A connection between a section and the rest is listed in the sections of both its ends. For rights an object
  belongs to its page and to its device or cable (PR 2).
- **Cost.** A list evaluates every section and each pair of them. Rights evaluate the
  granted sections twice per save, not per operation. A save that renames devices named in the data of the whole
  project walks the project once per rename.
