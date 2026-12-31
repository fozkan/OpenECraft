# Documentation

Where each kind of document lives. Start with the set your task needs; each folder has a README of its own.
Agents: start with [For agents](#for-agents) below.

| Set | Holds |
| --- | --- |
| User documentation | [tutorial.md](tutorial.md), [installation.md](installation.md), [user-interface.md](user-interface.md), [features/](features/), [command-line.md](command-line.md), [plugins.md](plugins.md), [parts-server.md](parts-server.md), [project-server.md](project-server.md), [access-control.md](access-control.md), [privacy.md](privacy.md) (translated in `de/`, `fr/`, `es/`; shown on the website) |
| Today's code | [architecture.md](architecture.md) (crates, layers, enforced rules), [code-structure.md](code-structure.md) (where each feature lives) |
| Target design | [architecture/](architecture/README.md) (the architecture OpenECraft is moving to), [adr/](adr/README.md) (its decisions) |
| Plan | [roadmap/](roadmap/README.md): phases, items, decisions, progress; [roadmap/baseline.md](roadmap/baseline.md) for what existed when it started |
| EPLAN behaviour | [EPLAN reference](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/README.md), kept in the fork: every EPLAN function as a cited row, with OpenECraft's state and roadmap item |
| Project | [releasing.md](releasing.md), [website.md](website.md), [harness-interface.md](harness-interface.md), [launch/](launch/) |
| History | [archive/](archive/README.md): finished plans such as the refactoring and the editor shell of October 2026; kept as the record, not as plans |

[roadmap.md](roadmap.md) and [target-architecture.md](target-architecture.md) are pointers to the folders above.

## For agents

Which documents to read for a task, and which to skip. The rules every change follows are in
[AGENTS.md](../AGENTS.md); this section only says where to look.

### Four kinds of document: never mix them

| Kind | Where | Read it as |
| --- | --- | --- |
| Today's code | [architecture.md](architecture.md), [code-structure.md](code-structure.md), [agents/](agents/) | What exists and the rules the tests enforce. Build on this. |
| Target design | [architecture/](architecture/README.md), [adr/](adr/README.md) | Where the code is going. Mostly not built yet: never assume a type, module or file it names exists; check the code. |
| Plan | [roadmap/](roadmap/README.md) | What to build next and in which order; each item names what it needs. |
| Record | [archive/](archive/README.md) | Finished plans. Skip. |

When today's code and the target design disagree, the code is right for what exists, the target design for where a
new feature should head; an ADR decides between them.

### Task routing

| Task | Read | Skip |
| --- | --- | --- |
| Change code in a crate | [AGENTS.md](../AGENTS.md), [agents/crates.md](agents/crates.md), the rule of the area in [agents/](agents/), [code-structure.md](code-structure.md) (where the feature lives) | architecture/, roadmap/ unless the change is a roadmap item |
| Add a feature, check, report, export or command | The above, then [plugins.md](plugins.md) (the extension API) and [architecture.md](architecture.md) "Where a new feature goes" | user docs |
| Work on a roadmap item | [roadmap/README.md](roadmap/README.md#working-on-an-item) (the steps), the item in its phase file, its plan in [roadmap/plans/](roadmap/plans/) if one exists, the [architecture/](architecture/README.md) topic and [adr/](adr/README.md) it links | other phases, archive/ |
| Make or revisit a design decision | [adr/README.md](adr/README.md), [roadmap/decisions.md](roadmap/decisions.md), the [architecture/](architecture/README.md) topic | user docs |
| Change behaviour users see | The user document of the feature (below) and its translations in `de/`, `fr/`, `es/` ([agents/docs.md](agents/docs.md)) | architecture/ |
| Command line, MCP server, plugins | [command-line.md](command-line.md), [plugins.md](plugins.md) | |
| Servers and their access | [parts-server.md](parts-server.md), [project-server.md](project-server.md), [access-control.md](access-control.md) | |
| File formats read or written | [epr-format.md](epr-format.md) (Elektroplanung import), [harness-interface.md](harness-interface.md) (KBL and machine interface), [architecture/storage.md](architecture/storage.md) (the project folder) | |
| Build, package, release, CI | [agents/packaging.md](agents/packaging.md), [releasing.md](releasing.md), [installation.md](installation.md) | |
| The website | [website.md](website.md), [agents/website.md](agents/website.md) | |
| Announcements and listings | [launch/](launch/) (posts, MCP directory entries, the MCP demo) | everything else; never a source for how the code works |

### User documentation

Shown on the website, translated in `de/`, `fr/`, `es/` (same path one folder deeper; the tests of
`openecraft-site` compare them, so change all four together): [tutorial.md](tutorial.md),
[installation.md](installation.md), [user-interface.md](user-interface.md), [features/](features/),
[command-line.md](command-line.md), [plugins.md](plugins.md), [parts-server.md](parts-server.md),
[project-server.md](project-server.md), [access-control.md](access-control.md), [privacy.md](privacy.md). Their paths are listed in
`crates/openecraft-site/src/docs.rs` (`DOCUMENTS`): do not move or rename them without changing that list.
