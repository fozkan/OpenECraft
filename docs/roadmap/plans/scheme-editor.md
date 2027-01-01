# Plan: one editor for every scheme kind

Issue [#1126](https://github.com/nilres/OpenECraft/issues/1126). Its rules: a scheme is referenced by a stable ID, comes
from the company, a standard or the project, is copied into the project that uses it, and is edited in one generic
editor; workflow bundles choose one scheme per kind.

## State

| Rule | State |
| --- | --- |
| 1. Referenced by ID | Built for check schemes (#1163), revision styles and property arrangements. A comparison scheme is named when a comparison runs; nothing stored refers to it |
| 2. Levels | Built with [3.6](3-6-standards.md): the kinds are rows of `held_kinds!` |
| 3. The project keeps a copy | Built with #1163 and [3.8](3-8-master-data-sync.md): a sync shows what changed in the library |
| 4. One generic editor | PR 2, below |
| 5. Workflow bundles | Built, below: roadmap item [2.53](../phase-2-object-model.md#2-53) |

## PR 2: the editor

- **A kind is a row of data** (`openecraft_api::scheme_kinds::KINDS`): its library kind, the field a scheme is found by, its
  fields with title, help and how they are edited, the schemes the program ships, and the command that puts one into the
  project.
- **No new way to write.** *Apply* runs the command the kind already has (`set_comparison_scheme`, …), so the checks, the refusal
  of a scheme a standard shadows and the undo step are those of the command line and MCP.
- **The pane** *Master data › Schemes* draws the form from the fields: New, Copy, Edit, Delete, Import and Export. The file of an export
  names its kind, so an import finds the right one.
- **Tests:** every kind goes through its command and its file and comes back as edited; a field the data of a kind gains fails a test until
  it has a row.
- **Kinds:** comparison, numbering of library items, numbering of the revision index, import schemes, export profiles.
- **Not in it:** marking, check, property and report schemes and revision styles keep the editors where they are used: those show
  previews, message lists and drawn texts a form cannot give.

## Workflow bundles

A bundle is a library item (`workflow_bundle`) that names one scheme per kind by ID, for example *Supplier handover*: a check
scheme, a comparison scheme and an import scheme. Choosing it sets the schemes the project uses in one undo step.

As built (`openecraft_core::model::workflow_bundle`): a bundle names a check, comparison, import and labeling scheme, a
revision style and a numbering scheme of the revision index. An export profile is given to each export and is in use
nowhere, so a bundle names none. The comparison and the import scheme had no place in a project either: the project now
keeps the one it uses, taken where a comparison with another project or an import of records names none. Beside the ID a
bundle keeps the name of a scheme, for the message about a missing one and for a scheme a library sync matched by its
name, which keeps the project's ID. `use_workflow_bundle` needs the right to release, as it may set the marking of revisions.
Where a project lets programs only suggest check settings, a program suggests a bundle with `suggest_check_change`.

Test plan:

1. A bundle that names a check scheme and a revision style sets both in one step; undo takes both back.
2. A scheme renamed after the bundle was made is still found, by its ID.
3. A bundle whose scheme is missing is refused with the names of what is missing, and nothing changes.
4. A bundle of the company library is copied into the project with the schemes it names; the project opens and uses them without
   the library.
5. A kind the bundle does not name keeps its scheme.
6. The command line, MCP and the editor choose a bundle by the same command.
