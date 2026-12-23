# Plan 2.47: Plugins with the powers of built-in features

Roadmap item [2.47](../phase-2-object-model.md#2-47), decision [D-R6](../decisions.md#d-r6), architecture
[automation.md](../../architecture/automation.md#extension-points). Needs 2.3 (typed operations), 2.12 (extension
points) and 3.12 (branches and merge). Issue #1586, Computer D. Cited code is `master` at `e4a766cf2`.

## Goal and done-when

A sample external plugin adds an operation kind and a record kind that are undone, redone, journalled, merged on two
branches and replayed after a takeover like built-in ones, and rejects a deletion through the before-removal check, in
tests.

## Current state

- **Operations** are the closed enum `TypedOp` (`crates/openecraft-model/src/engine/object.rs`). Each is data with its
  own inverse. What a plugin's command changes is recorded as these (P-3), so undo, history and sharing already work
  for data of the model.
- **Records** are the fields of `Project`, listed in `project_fields!` (`engine/op.rs`) and in the rules of the files
  (`RULES`, `openecraft-core/src/storage.rs`). A plugin has no place for data of its own.
- **Merging** happens in two places: the merge driver, which branches use too (`storage/merge.rs`), and the replay of
  the journal (`engine/replay.rs`). Undo in a shared session goes by the writes per `Target` (`engine/writes.rs`).
- **Protection** takes back a step that changes a protected object (`openecraft-api/src/host.rs`). The before-removal
  check of [automation.md](../../architecture/automation.md#operation-events) is not built.
- **External plugins** are programs started once per request (`openecraft-api/src/external.rs`).

## Decisions (made here, open to the maintainer)

- **An operation carries what it changed.** A plugin's program is asked once, when the operation is made. The step
  holds the resulting typed ops; undo, redo, replay and takeover apply those and never start the program. They work
  the same where the plugin is missing or has another version, and in the browser.
- **The inverse is derived, not asked for.** Every typed op has an exact inverse, so the plugin gives none. This
  replaces `invert` in the table of automation.md.
- **Merge rules are declared, not called.** Git's merge driver, a replay and a server run without the plugin. A record
  kind names a rule per field from a fixed list. This replaces `merge` in the same table.
- **The rules travel with the project.** The project holds the definition of each record kind it has records of. A
  definition a plugin update changes is written as an operation.
- **Data of a missing plugin stays.** Its records are kept, saved, compared and merged; they cannot be edited.

## Design

**Record kind.** `Project::records` holds the definitions and the records:

| Part | Content |
| --- | --- |
| Definition | Kind as `<plugin>.<name>`, title, version, fields with type, label and merge rule |
| Record | ID of its own from the project's counter, kind, values by field; a field may refer to an object by ID |

Merge rules of a field: `conflict` (default: changed differently on both sides is reported), `ours`, `max`, `min`,
`union` (a set). `ours` keeps the value of the side merged into: the only rule whose result depends on the direction of
the merge. Files: `data/records/<kind>/`, a group file per range of IDs as cables have (`Rule::Group`).

**Operations.** `TypedOp::Record { id, before, after }` creates, changes and deletes a record, and
`TypedOp::RecordKind { before, after }` sets a definition. The writes per target get `Target::Record(id)` with the
field, so an undo stops only at a later change of the same field.

**Operation kind.** A plugin declares name, title, parameters and the record kinds and areas it changes. The host sends
`apply` with the parameters and the project; the answer is a list of changes to records and objects, or a changed
project as commands answer today. The transaction keeps `kind` and the parameters beside its ops, so that the history,
the undo menu and an event name the operation. In-process plugins register the same through `Registry`.

**Before removal.** A plugin registers a check with the kinds of object it wants to see. It runs where the protection
is checked, once per step, with the IDs and kinds the step deletes and the project before it. A message refuses the
step. An external program gets `before_removal` and 2 seconds; one that fails or is late does not refuse, and a
notice names it. Undo, redo, replay and merges do not ask. This differs from
[automation.md](../../architecture/automation.md#operation-events), which gives the check the step budget of a format: a
program that has to start cannot keep it, so the 2 seconds hold for external plugins only.

**Other hooks.** PR 1 lists every entry of `Registry` against the external protocol; what an external plugin cannot do
yet is added in PR 5 or named in the plan with its reason.

## Steps

Each pull request is buildable and tested, in the editor, the command line and MCP, with texts in four languages.

1. **PR 1 (M). Records in the model.** `Project::records`, both typed ops with inverse, apply and writes, files, merge
   rules in the merge driver and the replay, comparison, format number if a release came in between. Tests: undo and
   redo, journal and replay after a kill, two branches that change different fields merge, the same field is reported,
   each rule, records of an unknown plugin survive a save.
2. **PR 2 (M). Record kinds of plugins.** `Registry::record_kind`, `record_kinds` in `describe`, the definition written
   on first use, commands `list_records`, `set_record`, `delete_record`, `docs/plugins.md` in four languages.
3. **PR 3 (M). Operation kinds.** `Registry::operation_kind`, `operations` in `describe`, the request `apply`, kind and
   parameters in the transaction, the journal and the history; front ends offer them as commands.
4. **PR 4 (S). Before removal.** The check in the host, `before_removal` for external plugins, the notice in the editor
   and as an error on the command line.
5. **PR 5 (M). Editor and sample.** A pane with the records of a kind as a table to edit, the hooks still missing, and
   the sample external plugin that runs the whole done-when.

PR 2 and PR 4 need PR 1 and nothing of each other. PR 3 needs PR 2, PR 5 all of them.

## Risks

- **Older versions.** A build without `records` would drop them. The format number is raised in PR 1 unless the current
  one is still unreleased.
- **Speed.** Before-removal checks of external programs run in the way of the user. Only steps that delete a kind the
  plugin asked for start one, once.
- **A field that refers to a deleted object.** The deletion does not know the records of plugins. PR 1 settles it;
  proposed: the field keeps the ID, and a check reports it.
- **Merge without the definition.** Two branches that both add a record kind with different definitions: the higher
  version wins, the same version with other content is a conflict.

## Open questions for the maintainer

- Is it right that plugins declare merge rules instead of being called to merge?
- May a before-removal check that fails let the deletion through, as planned here, or shall it refuse?
