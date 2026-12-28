# ADR 0001: ObjectIds beneath device tags and names

| | |
| --- | --- |
| **Status** | Accepted 2026-11-30; amended 2026-12-03 by [3.28](../roadmap/phase-3-project-file.md#3-28) (client numbers of working copies) |
| **Roadmap item** | [0.1](../roadmap/phase-0-decisions.md#0-1) |

## Context

Today objects are found by their readable names. A wire termination names its end by text (`-K1:13`, `WireTermination.at` in
`crates/openecraft-core/src/model/panel.rs`), a harness lists its wires by connection point designations
(`crates/openecraft-core/src/harness.rs`), and renaming a device has to patch every such text by hand (for example
`Layout::rename` keeps the chosen terminations of wire ends). Two edits to one device by two users, one renaming and one
changing a property, cannot be told apart from a delete and a create. Undo by snapshot comparison
(`crates/openecraft-core/src/history.rs`) needs no IDs, but co-authoring, a rename log, stable references from reports
and filters, and cheap incremental queries do.

## Decision

Every object inside a project gets a hidden, permanent 64-bit ObjectId: `client × 2^47 + counter`, a 16-bit client number
in the high bits and a 47-bit counter. A local install is client 0, so IDs are 1, 2, 3 and so on. A user, device, agent or
branch that joins a shared project takes the next number from the project's client table and keeps it, so offline edits
never collide. *Amended 2026-12-03 (3.28): a working copy picks its client number as in "Working copies" below, the
counter of every client starts at 0, and a join takes the lowest unused number.*

- Names (the device tag `-K1`, a page number, a cable tag) stay the readable identity, are editable and may be duplicated;
  functions with one device tag form one device, as in the model of [object-model.md](../architecture/object-model.md).
- All references between objects store the ID, never a name. Formats, reports and filters are bound to the IDs of the
  properties they name ([properties.md](../architecture/properties.md#property-definitions)).
- Items that travel between projects (symbols, macros, parts, property definitions) keep a UUIDv7 and a key instead
  ([ADR 0006](0006-standards-as-library-items.md)).
- Pasting between projects, or merging two projects, gives the copies new IDs and keeps a map from old to new.
- Needs a file format change; whether it is a new format number is decided in item 0.6.
- **Written form** (added 2026-12-03): in the project's files an ID is the string `"client.counter"`, always with both
  parts (`"0.17"`, `"3.17"`), so it is readable and safe in JavaScript; in memory it is the 64-bit number. A file named
  by an ID uses the same form (`pages/0.17.json`). Plan [3.25](../roadmap/plans/3-25-readable-files.md).
- **Working copies without a server** (added 2026-12-03): each computer picks a random unused client number for the
  project and records it in `data/clients/<n>.json`, mapped to a random computer ID kept in the user's settings
  folder, so a reclone reuses it. The counter of every client starts at 0 and continues from a record kept on the
  computer outside git; IDs are never reused, also after a branch switch. Two working copies that picked the same
  number before either pushed are found when a pull or merge brings in a `data/clients/<n>.json` with another
  computer ID: before merging, the local copy takes a new client number and renumbers its unpushed objects and the
  references to them. This replaces the random jump of the counter on every open (item
  [3.28](../roadmap/phase-3-project-file.md#3-28)).
- **Programs of one computer** (added 2026-12-27) share its client number. Each takes blocks of counters for itself in the
  record of the computer: 64 when it gives its first ID, twice as many with every further block, up to 65,536. What is left
  of a block is skipped, which 2^46 counters allow for; when they are used up, no file with a new ID is written.
- **Linked work trees** (added 2026-12-26): a work tree made with `git worktree` counts as a working copy of its own and
  takes its own client number, also on the same computer; the main work tree and clones keep theirs.
- **Kind blocks** (added 2026-12-03): IDs stay unique across all objects. A kind whose records are grouped in files
  (devices, cables, …) takes its IDs from a block of aligned IDs reserved for it from the client's counter, so a
  group file holds the records of one block ([plan 3.25](../roadmap/plans/3-25-readable-files.md#grouping-key-open)).

## Consequences

- Positive: a rename is one operation on one value; co-authoring and the rename log work on IDs; incremental queries
  depend on IDs and properties; small IDs stay small on disk.
- Positive: the user still sees and types names only; hidden IDs appear in exports only as name-based UUIDs derived from
  the project ID and the ObjectId ([storage.md](../architecture/storage.md)).
- Negative: every model struct that refers to another by text must change, and old projects need a one-time upgrade that
  resolves names to IDs. Names that did not resolve are reported, not dropped.
- Negative: IDs are not meaningful to a person; tools must always show the name.
- Rules out: names as keys of references, and random 128-bit IDs for rows inside a project.

## Alternatives considered

- **Keep names as identity.** No migration, but renames stay a patch of every reference and co-authoring cannot
  merge a rename with another edit.
- **UUIDs for every object.** Global uniqueness without a client table, but 16 bytes per reference, larger files and indexes
  and no append-only ranges.
- **Counter only, no client number.** Smallest, but two offline computers would create the same ID.

## Links

- [ids-and-names.md#ids](../architecture/ids-and-names.md#ids), [object-model.md](../architecture/object-model.md#object-model)
- [Roadmap 0.1](../roadmap/phase-0-decisions.md#0-1)
- Follows from: [ADR 0002](0002-operations-write-path.md) (operations address objects by ID)
