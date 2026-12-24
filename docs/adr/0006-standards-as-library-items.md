# ADR 0006: Standards as library items

| | |
| --- | --- |
| **Status** | Accepted 2026-11-30 |
| **Roadmap item** | [0.13](../roadmap/phase-0-decisions.md#0-13) |

## Context

Symbols, macros, forms and parts are built into the program or stored in the project document, and a symbol is addressed
by name (`SymbolRef` and the per-project `SymbolCache` in `crates/openecraft-core`; the symbol catalog in
`crates/openecraft-core/src/symlib/`). Switching a project from IEC to NFPA, or giving a client its own symbols, means
editing the project item by item. Libraries cannot be reviewed in git, and the same symbol has no stable identity across
libraries.

## Decision

A **standard** is a library of every kind of item drawn or written one way (IEC, NFPA, GB, a client's standard); the
**General** standard holds what is the same everywhere ([standards.md](../architecture/standards.md#standards)).

- Each library item is one JSON file (pictures and models beside it in a folder of the same name).
- Each item has two identifiers ([ids-and-names.md](../architecture/ids-and-names.md#ids)): a hidden UUIDv7 that identifies
  this exact item and its history, and a **key**. The key is a structured item number such as `1.10.20.10.2.0.1.A` for
  symbols and function definitions, or a name (a path such as `motors/direct_on_line/3_kw`) for macros. The key is the same
  across libraries: the normally open contact has one number in IEC, NFPA and every customer standard.
- A project keeps an **ordered list of standards**, a project setting (default from the user's settings or the project
  template). A placed item refers to its key, never to a file; the engine looks the key up in the first standard, then the
  next, down to General. The first that has it wins.
- Every kind resolves the same way (symbols, macros, plot frames, forms, title blocks, reports, tables, schemes,
  arrangements, parts); a kind may have its own list. *(Amended 2026-12-24: parts and nine other kinds do not belong to
  a standard and stay General's alone, with the reasons in
  [plan 3.6](../roadmap/plans/3-6-standards.md#which-kinds-belong-to-a-standard).)*
- Placed objects refer to a record of the project's library keys (`library_keys` in `data/`), which has a hidden
  ID, so the rule that no user-facing value is a reference still holds ([ADR 0001](0001-object-ids.md)).
- The project keeps a copy of every item it resolved in the folder of its standard, so it opens without the company
  libraries ([ADR 0003](0003-project-folder-and-store.md)).
- Switching standards is editing the list; connection points are matched by designation, so wires stay connected, and an
  item that does not match is kept and reported. An object can be pinned to one standard. Mixing is shown by the check.

## Consequences

- Positive: a client's standard holds only what differs; a standard switch is one edit; library files are readable,
  diffable and reviewable; the same key keeps meaning across libraries.
- Negative: every place that stores a symbol or macro by name must store a key; resolution must be cached so drawing
  stays within [speed budgets](../architecture/speed.md); a rename of a key changes one row but must be coordinated across
  libraries.
- Rules out: items stored by value only in the project document, and hidden IDs as the only handle of a library item.

## Alternatives considered

- **UUID only.** Stable, but different per library, so a standard switch cannot map one symbol to another.
- **Key only, no hidden ID.** Renumbering an item would break its history and hash-based updates.
- **One file per library.** Fewer files, but merge conflicts and no per-item history.

## Links

- [standards.md](../architecture/standards.md), [ids-and-names.md#ids](../architecture/ids-and-names.md#ids), [storage.md#storage](../architecture/storage.md#storage)
- [Roadmap 0.13](../roadmap/phase-0-decisions.md#0-13)
- Related: [ADR 0005](0005-schema-registry.md)
