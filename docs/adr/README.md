# Architecture decision records

An architecture decision record (ADR) states one decision that shapes the platform: why it was needed, what was chosen,
what follows from it and what was rejected. The design itself stays in [docs/architecture/](../architecture/README.md);
an ADR is the short, dated reason behind one choice there. The roadmap's decision list is in
[decisions.md](../roadmap/decisions.md) and the phase 0 items in [phase-0-decisions.md](../roadmap/phase-0-decisions.md).

## Format

One file per decision, `NNNN-short-title.md`, numbered in the order they were written and never reused:

1. Title and a table with **Status** and the **Roadmap item**.
2. **Context**: why the decision is needed and what the code does today.
3. **Decision**: what is chosen, in a few short points.
4. **Consequences**: positive, negative, and what it rules out.
5. **Alternatives considered**.
6. **Links**: the architecture file and anchor, and the roadmap item.

Keep an ADR under about 120 lines. EPLAN facts are cited by row of [the EPLAN reference](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/README.md),
never stated from memory.

## Statuses

| Status | Meaning |
| --- | --- |
| Proposed | Drafted; the maintainer has not signed it off. Phase 0 items start here |
| Accepted *date* | The maintainer decided it; the design and roadmap follow it |
| Superseded by NNNN | Replaced by a later ADR; the old file stays |
| Rejected | Considered and refused; the file stays to record why |

## Proposing and accepting

1. Copy the format above into the next free number and set the status to Proposed, with the roadmap item it belongs to.
2. Open a pull request. The discussion happens there; the roadmap's [phase 0](../roadmap/phase-0-decisions.md) walks the
   open ones through with the maintainer one at a time.
3. When the maintainer signs it off, set the status to `Accepted <date>`, record the date in
   [decisions.md](../roadmap/decisions.md) and tick the item's "Done when" in the phase file.
4. An accepted ADR is not edited to change the decision: write a new ADR that supersedes it and update the status of the
   old one. Typos and added links may be fixed in place.

## Index

| No. | Title | Status | Roadmap item |
| --- | --- | --- | --- |
| [0001](0001-object-ids.md) | ObjectIds beneath device tags and names | Accepted 2026-11-30; amended 2026-12-03 by 3.28 | [0.1](../roadmap/phase-0-decisions.md#0-1) |
| [0002](0002-operations-write-path.md) | Operations as the only write path | Accepted 2026-11-30 | [0.2](../roadmap/phase-0-decisions.md#0-2) |
| [0003](0003-project-folder-and-store.md) | Project folder, `.oecdb` database and `ProjectStore` | Accepted 2026-11-30; database parts superseded by 0015 | [0.3](../roadmap/phase-0-decisions.md#0-3) |
| [0004](0004-incremental-analysis.md) | Incremental analysis off the UI thread | Accepted 2026-11-30 | [0.4](../roadmap/phase-0-decisions.md#0-4) |
| [0005](0005-schema-registry.md) | Schema registry with custom properties | Accepted 2026-11-30 | [0.5](../roadmap/phase-0-decisions.md#0-5) |
| [0006](0006-standards-as-library-items.md) | Standards as library items | Accepted 2026-11-30 | [0.13](../roadmap/phase-0-decisions.md#0-13) |
| [0007](0007-format-language.md) | The format language of block properties | Accepted 2026-11-30 | [0.14](../roadmap/phase-0-decisions.md#0-14) |
| [0008](0008-network-share-collaboration.md) | Collaboration on network shares | Accepted 2026-11-30; amended 2026-12-03 | [0.15](../roadmap/phase-0-decisions.md#0-15) |
| [0009](0009-connections-on-definition-points.md) | Connections with data on definition points | Accepted 2026-11-30 | [D-AG02](../roadmap/decisions.md#d-ag02) |
| [0010](0010-configuration-layer.md) | Configuration layer in scope | Accepted 2026-11-30 | [D-AG06](../roadmap/decisions.md#d-ag06) |
| [0011](0011-3d-snap-pairs-then-constraints.md) | 3D snap pairs, then constraints | Accepted 2026-11-30 | [D-AG08](../roadmap/decisions.md#d-ag08) |
| [0012](0012-sections-as-saved-filters.md) | Sections as saved filters | Accepted 2026-11-30 | [D-AG21](../roadmap/decisions.md#d-ag21) |
| [0013](0013-harness-design-in-editor.md) | Harness design in the editor | Accepted 2026-11-30 | [D-AG26](../roadmap/decisions.md#d-ag26) |
| [0014](0014-store-capabilities.md) | JSON and SQLite projects, with store capabilities | Superseded by 0015 (2026-12-03) | [0.17](../roadmap/phase-0-decisions.md#0-17) |
| [0015](0015-json-project-store.md) | JSON files are the one project store | Accepted 2026-12-03 | [0.18](../roadmap/phase-0-decisions.md#0-18) |
| [0016](0016-object-locks.md) | Object locks in shared sessions | Accepted 2026-12-03 | [0.19](../roadmap/phase-0-decisions.md#0-19) |
| [0017](0017-macros-as-component-classes.md) | Macros are component classes; symbols are their drawings | Accepted 2026-12-22 | [D-AG05](../roadmap/decisions.md#d-ag05) |
| [0018](0018-extensions-and-code-mode.md) | Three extension tiers and code mode on the command registry | Proposed | [2.50](../roadmap/phase-2-object-model.md#2-50) |
