# Plan 4.11: Rights per function and per project, checked per operation

Roadmap item [4.11](../phase-4-parity/README.md#4-11) (M, needs [2.3](../phase-2-object-model.md#2-3), done). Lane C
builds it (issue #1215). Cited code is `master` at `66a30c51e`.

## Done-when

An operation without the right is refused in the editor, the command line and MCP alike, covered by a test per right.

## What exists today

- **Roles and grants** (`openecraft_parts::access`): `trait Right`, `Role<R>`, `Grant` (scope, wildcards, deny),
  `Policy::access(&Identity, grants) -> Access<R>`, `Access::allows(scope, right)`; deny wins. Two right sets use it:
  `openecraft_core::collab::ProjectRight` (`view`, `review`, `edit_pages`, `edit_project`, `create`, `delete`,
  `manage_access`, `administer`) and `openecraft_parts::portal::PartsRight`. Described in `docs/access-control.md`.
- **Where they are checked:** only on the HTTP routes of the project server (`project-server/src/routes.rs`,
  `caller.need(..)`) and, on the client, `Remote::may(right)` (`openecraft-remote/src/remote.rs:501`). One change
  maps its targets to a right (`openecraft-panes/src/app/cable_rename.rs:66`: `collab::Target::Project` needs
  `edit_project`, `Target::Page` needs `edit_pages`). Nothing checks a right per command, and a project opened from
  a file has no rights at all.
- **The choke point:** every command of a plugin runs through `Plugins::run_txn` or `Plugins::run_batch`
  (`openecraft-api/src/host.rs:478`, `:604`), from the editor (`Session::run_command`), the command line and MCP
  (`cli/src/session.rs` `Session::run_command`, `run_entry`). `run_txn` already refuses after the fact and restores
  the project: protections (`protection::refused`, `ErrorKind::Locked`), placements (`placements::refused`),
  released pages (`START_REVISION`). `ErrorKind::Refused` ("The rights of the user do not allow it") exists and is
  used only by the MCP allowlist (`cli/src/mcp.rs` `check_step`).
- **Not through the choke point:** edits of the editor's canvas and panes that commit with `Session::commit`
  (`openecraft-session/src/session.rs:1749`), and the command line's own `Tool`s (`cli/src/tools/<area>.rs`).
- [automation.md](../../architecture/automation.md) ("Rights per command"): a command inside a script is checked as if
  called alone. [collaboration.md](../../architecture/collaboration.md) ("Edit rights"): a grant is (operation kind,
  section), checked on the state before and after.

## Design decisions

1. **One check, after the step, by what it changed.** `openecraft_core::rights::refused(rights, command, before,
   after) -> Option<String>` beside `protection::refused`, called at the same commit points of `run_txn` and
   `run_batch` and, for the editor's direct edits, in `Session::commit`. The project is restored as for a protection.
   Checking the change, not only the command name, keeps scripts, batches and plugins honest: a command cannot do
   more than its caller may.
2. **Rights per project are the existing `ProjectRight`s.** A change of a page needs `edit_pages`, any other change
   `edit_project`, review records `review` (`collab::changes(before, after)` gives the targets, as `cable_rename`
   does). No second right set for the same thing.
3. **Rights per function are a new, small set** (`FunctionRight`, `impl Right`, same roles and grants as above):
   - `edit_library`: symbols, forms, macros and item schemes copied into the project;
   - `edit_parts`: parts and part assignments of devices;
   - `generate`: reports, generated pages and macro generation (the "generate" right of the eBuild roles, E-20-128);
   - `release`: revisions, baselines, protections (`set_protection`), checkpoints;
   - `export`: exporters and printing (read commands, checked before they run).

   A command names its function right in the registry (`Command::right: Option<&str>`, built-ins in their area's
   `COMMANDS` table); a command without one needs only the project rights of what it changes. The roles gain the
   function rights: `editor` all but `release`, `manager` all, `viewer` and `reviewer` only `export`.
4. **Who gives the rights.** `Plugins` holds a `Rights` (`Access<ProjectRight>` and `Access<FunctionRight>` for the
   open project); the default allows everything, so a project opened from a file behaves as today.
   - Editor: from the project server for a shared project (`Remote`; older servers: by role, as `Remote::may`).
   - Command line and MCP: from the project server when they open a shared project; `--as-role <name>` narrows it
     further (an agent run as `viewer`), never widens it.
   - Rights of a project on a file share (without a server) come with 5.5 / F20.x; this item does not invent a file.
5. **The front ends only show.** The editor disables commands whose right is missing (`cmd_enabled` asks
   `Plugins::allowed(command)`) and says why in the tooltip; the refusal itself stays at the choke point, so a missed
   button cannot bypass it. Refusals are `ErrorKind::Refused` with the right's title ("Needs the right Edit parts").
6. **External plugins** declare `right` per command in their manifest (`external.rs`, `docs/plugins.md`); optional,
   so the protocol stays compatible and `API_VERSION` does not change.

## Pull requests

### PR 1: Rights and the check (M)

- `FunctionRight` with its roles beside `ProjectRight`; `Rights` and `rights::refused`; `Command::right`; the
  check in `run_txn` and `run_batch`; `Plugins::set_rights` and `Plugins::allowed`.
- Function rights on the built-in commands of the areas named in decision 3.
- Tests (`openecraft-api/src/host/tests.rs`): for each project right and each function right one command refused
  without it and run with it; a batch refused as a whole; a read command never refused by `edit_*`.

### PR 2: Front ends (M)

- Editor: rights from `Remote`, `Session::commit` checks direct edits, commands disabled with the reason.
- Command line and MCP: rights of a shared project, `--as-role`; the MCP answer carries the error kind `refused`.
- Tests: the same refusal through the editor's `Session`, the command line and the MCP server.
- Texts in four languages, `docs/access-control.md` and its translations, changelog fragment.

### PR 3: External plugins (S), done in PR 1

- `right` in the manifest of an external plugin, read by `external.rs`; `docs/plugins.md` and its translations.

## Order and parallelism

PR 1 (with PR 3), then PR 2. F04.11 (change protection), F20.3, F20.5, F20.15 and F24.5 can start after
PR 1.

## Risks

- **Direct edits of the editor** that do not reach `Session::commit` would bypass the check. The write guard of 2.3
  already forbids writes outside an engine step; PR 2 adds a test that every edit path commits.
- **Too fine rights annoy.** Five function rights only; more come when an item asks for one (F01.10, F28.11).

## Answered questions

1. Are the five function rights of decision 3 the right cut, or should each built-in plugin be a right of its own?
   *Answered: the five are the first cut.*
2. Should a project on a file share get rights before 5.5 (a rights file in the project folder)? *Answered: no.*
