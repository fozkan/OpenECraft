# Plan 2.39: Working sections and subprojects

Roadmap item [2.39](../phase-2-object-model.md#2-39) (M, needs 2.41 and 3.12), issue
[#1588](https://github.com/nilres/OpenECraft/issues/1588). Decided in
[ADR 0012](../../adr/0012-sections-as-saved-filters.md); design:
[collaboration.md](../../architecture/collaboration.md#working-sections-and-subprojects).

**Status.** PRs 1 to 6 built.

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

## What PR 4 built

- **A subproject is a branch of 3.12** whose start holds `subprojects.limit`: the branch, the section and the ids of the pages,
  devices and cables the section held then. The project holds the same record in `subprojects.held` until the branch is merged,
  discarded or the section released. Both count only under the project ID they were made with, so a copy of the project is free.
- **One set of rules.** The judge of `SectionRights` has three scopes now: a right on sections, a branch limited to one, and the
  project while sections are held, where what is held is refused instead of what is not
  (`collab/section_rights/held.rs`). `held::refused` is asked at every commit point beside `protection::refused`, also by the
  host of a project folder for the programs that edit it with it; `Branch::merge` judges the whole branch against its start.
- **Commands.** `branch_create --section`, `release_working_section` (plugin `working_sections`), the holders in
  `list_working_sections` and `branch_list`; in the editor the *Project branches* pane and a column of the section table.
- **Decisions.** Objects are fixed by id at the start and new ones have to match the filter as it was then or be on a page of the
  branch. Only the project tells what is held: a branch starts without that record, and its merge is judged against the project. Report pages are in no
  section here and do not follow on such a branch. The counters of automatic tags stay the project's. A released branch
  may still be merged. Sections that share an object are not held twice.
- **Not built:** new parts, macros and symbols brought in on such a branch (data of the whole project; add them before the
  branch is made or updated); a subproject as a file of its own for another
  computer (branches are local; `extract_subproject` writes pages to a file); holds on the project server, which has no
  branches; an undo in the project that reaches a step
  another program made before the section was held.

## What PR 5 built

- **One judge.** `openecraft_core::collab::ReadOnly` holds the answers of the judge that refuses the edits, asked of one state of
  the project: `held::read_only` (the branch shown, the sections held) and `SectionRights::read_only` (the stored project of the
  server, against which a save is judged). A test makes each kind of edit and compares the answer with the refusal.
- **When.** `Session::read_only` keeps it per committed state, `Remote::read_only` per state of the server. Opening a
  project tells the client its `SectionRights` (`Opened::sections`); an older server tells none, and the save says it as before.
- **Shown** by the read-only state of a page another user has locked: the page with the reason, its tab, the page list, the
  status bar and *Properties*. A page that may not be deleted has *Delete page* off.
- **Pages open in part.** On a page that is read only *Properties* stays open for an item of which some edit is accepted: the
  texts of a symbol, the data of its device or cable, the harness of a wire. On a page that may be drawn on, *Properties* names
  the device that is kept, and its texts are off where the judge refuses them. A further placement is asked about by its
  function, in which its texts are edited. *Rename device* follows the right on the pages for the symbols of a device and the
  right on the data for its row; a rename refused for other data that names the device is refused when it is made.
- **Not built:** the lists beside the pages (devices, cables, parts, panel layout) do not mark what is kept, an edit there is
  refused with the reason; a bulk replacement of symbols does not leave such pages out, it is refused as a whole; grants
  changed while a project is open show once it is opened again.

## What PR 6 built

- **An update of a branch** (`Branch::update`, command `branch_update`, *Take project changes* in the pane *Project branches*):
  the project as its folder holds it is merged with the changes of the branch by `Branch::merge` and becomes the start of the branch.
  What was taken or decided is thus in the start, and neither the next update nor the merge meets it again. It serves branches
  without a section too: the code is the same.
- **One undo step of the branch.** `subprojects.start` names the start a state of the branch goes on from, so undo and redo move
  between the starts and the files follow (`Stored::write`). The files of a new start have names of their own and count once
  `ids.json` names them: a write that fails leaves the branch as it was.
- **The section.** The objects held stay as they were fixed, with what the branch made. What the section selects of the project
  beside them is listed in `HeldSection::outside` and stays read only, since the project does not hold it. A section deleted in the
  project leaves the branch its pages. An update that would leave a branch that cannot merge is refused.
- **After a merge** the update is refused as long as the project may hold the work of the branch: in the start of the branch, an
  undo of the merge would take it from both. Once the merge is undone the branch is updated again. The mark of a merge by
  another program is read from the folder and stays with every start.
- **Ids.** Each update gives the branch a new block of ids after those of the project.
- **Not derived again:** the step runs no fixups (cable glands, structure boxes, definition points), whose results outside the section would refuse
  the merge, and is free of the protection of objects, which the project has already applied.
- **Not built:** a preview of what an update brings (the dry run lists the conflicts); a side per value instead of per file (3.12);
  what another program has open but not saved in the folder is not asked for.

## Later pull requests

| PR | Size | Content | Done when |
| --- | --- | --- | --- |
| **3. Section table in the editor** (built) | S | A pane with the sections, their objects and overlaps, and a designer with a preview of the objects (`openecraft-panes`, `app::working_sections_ui`), written with the commands of PR 1. It does not show yet who may edit a section; PR 4 added the holders | A section is made, changed and deleted without the command line |
| **4. Subprojects as branches** (built) | L | A branch (3.12) that fixes the objects of a section when it is made; the rest is read-only context; the merge refuses operations outside; the section is held until it is merged or released | The done-when of the item |
| **5. Read-only state in the editor** (built) | S | What the branch, a held section or the rights on the project server refuse is shown as read only before an edit | A page outside is marked with the reason, and no edit the judge accepts is blocked |
| **6. Update a subproject from the project** (built) | M | Takes what the project changed since into the branch, as one undo step of it | A second update and the merge bring neither the same changes nor the same conflicts |

Not planned in a pull request yet: sections of functions, terminals and connections (they need the roots in the views),
report definitions with groups and total rows made from the objects of a section, a check and a backup limited to one.

## Risks

- **Boundaries.** A connection between a section and the rest is listed in the sections of both its ends. For rights an object
  belongs to its page and to its device or cable (PR 2).
- **Cost.** What is read only is one more walk of the project per step while a section limits it.
  A list evaluates every section and each pair of them. Rights evaluate the
  granted sections twice per save, not per operation. A branch limited to a section evaluates it twice per step, and while a
  section is held every step of the project walks both of its states. A save that renames devices named in the data of the whole
  project walks the project once per rename.
