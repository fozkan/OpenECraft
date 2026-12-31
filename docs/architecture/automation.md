# Agents and automation

How AI agents and scripts create and change projects, with or without the editor.

OpenECraft is designed for AI agents as much as for people. Whatever an agent uses to reach it, now or later, it gets
the same powers as the editor.

- **One command registry for every front end.** The Rust API, the command line, the MCP server and any future protocol
  take their commands from the same registry. The rule is that every change a user can make in the editor is a command
  there ([D-H1](../roadmap/decisions.md#d-h1)). That is not reached yet: see
  [Parity with the editor](#parity-with-the-editor). Every command is also to be reached without hover or a
  right-click (from the ribbon, a pane or a selection's command list), so a touch interface (item
  [6.16](../roadmap/phase-6-beyond.md#6-16)) offers the same commands.
- **Without the editor.** The engine runs headless: an agent creates, opens, changes, checks and exports projects
  through the command line, MCP or the API without the editor ever starting.
- **Through the files.** The project folder is readable: library items are JSON files with a published schema per
  kind, and the project's own files have a published schema too. An agent can write library files directly; the
  engine validates them and applies them as operations. While a project is open its files are changed only through
  operations; a change made to them from outside (a git pull, an agent editing a closed project) is validated when
  the engine reads it, and refused with the place of the error, so the project is never left inconsistent.
- **Skills that work like the software.** So that an agent editing files never breaks anything, every release ships
  an agent skill set:
  - context files for every kind of file: what it holds, its schema, its rules, the item numbering and examples;
  - scripts that validate a file and write it in the canonical form (fixed key order). Files carry no hash,
    revision or date; those come from `history/`, where the engine records the change when it reads the edited
    file ([storage.md](storage.md#storage)). They run the engine's own code through the command line, so a file a script
    accepts is a file the editor accepts;
  - the steps an agent follows: read the context, edit, run the validation, and only then hand the file over.
  CI runs every script against the engine and every example in the context files, so the skills cannot drift from
  the software.
  The skill set is `skill/` ([plan 3.21](../roadmap/plans/3-21-agent-skill-set.md)); every installed command line
  writes it with `openecraft-cli skill --path <folder>`.
- **Side by side with people.** When a project is open in the editor, the editor hosts a session, as on a network
  share, and the command line or MCP server of an agent joins it as a guest instead of opening the files a second
  time. Agent and person then work in the same project at the same time without taking focus from each other: the
  agent's edits appear live, its selection is shown as presence, and either can undo its own work. When the editor
  is not open, the agent's process is the host, and an editor that opens the project joins it. On a team server,
  editor and agent both join the server.
- **Its own identity.** Every agent gets its own client number and appears as itself in the history, the audit
  views and presence; rights can be set per agent, for example read-only or branches only.
- **Safe ways to work:** a dry run that previews an agent's operations as a diff, branches that people review and
  merge, and batches that change much at once and recompute once (section
  [Operations and history](operations.md#operations-and-history)).

## Parity with the editor

**The rule.** Every change of the project a user can make in the editor is a command of the registry or, when it needs
the session or the machine (files, undo, branches), a tool of the command line and MCP server.

**The exception.** Releases and safety sign-offs stay with a named person: releasing or approving a revision, accepting
a safety finding, and the signature and verdicts of an inspection report. An agent may prepare them, never complete
them. The editor's steps `release_revision` and `decide_revision` have no command. What holds the exception is
[below](#sign-offs-and-check-settings).

**The gaps.** Not every edit has its command yet. `openecraft/src/conventions/command_parity.txt` lists the edits whose
command has another name, those reserved for a person, those that only follow from another edit, and the known gaps
with a note each. An edit whose equivalent is not certain is on the list of gaps too. The largest gaps are creating and
deleting harnesses, the revision workflow (create, submit, withdraw), reviews and change requests and the symbol editor.

**The test.** `every_edit_of_the_editor_has_a_command` (`openecraft/src/conventions/steps.rs`) reads the source of the
editor, its crates and the website as syntax trees and follows the name of every undo step to where it is written, also
through imports under another name. It fails for a step that is neither a command nor in the file, for a name or a call
it cannot read and for a line no longer needed. The lines without a command (gaps, reserved for a person, no change of
their own) each have a highest number in the test. It is to be lowered whenever lines go: it is no exact count, so it can
stay above the lines there are after merges, and what is left between them would let a new edit in.

The test compares names, not what a command does. A reviewer has to watch what it cannot see:

- a step that takes the name of a command, or of a line that maps to one, but changes something else;
- a further change inside a step that is listed already, or in the same file under a listed name;
- a change made by a method of the session that names no step, such as `Session::sync` or `Session::replace`;
- a further change inside a view that writes its copy of the project while it is drawn (the page editor, the panel
  layout, the property panes): only the function that writes is listed.

## Sign-offs and check settings

What a program may not complete, and what it may change of the project check. One gate decides it,
`openecraft_core::signoff`: it reads the recorded ops of a step before it is committed, so it does not matter which command,
plugin, script or program made the step. A step whose ops touch none of the guarded fields (revisions, approvers, protections,
reviews, check settings, rule sets, inspection, the revision index, page locks) costs a look at its ops, however large the
project is. `signoff::judge` answers for every way in (`signoff::Way`: a step, a branch or values taken over, library files) with all
of it at once: what is left to a person, what the setting forbids, what is recorded and which acceptances lapse. The
conventions test `every_way_of_changing_a_project_asks_the_gate_of_the_sign_offs` lists the callers that put steps into a project. Otherwise only those fields are compared, never the pages, except the page snapshot of a revision the step itself wrote.

Not decided from ops: a plain plugin command (`Registry::command`), whose ops are made by comparison at its end as before;
and `Plugins::run` without a history. A tool that changes a project file without a session (`batch_project_properties`,
`output_reports`) gives the gate the project before and after (`signoff::settle_file`), so it does not matter by which name or
parameter a value was written; `batch_project_properties` on the project folder open in the session is a step of it. Two tests hold the pattern: every writing tool of the command line is in a group that says how
the sign-offs stay with a person there (`every_writing_tool_is_known_to_the_sign_offs`), and every place that writes a project file
or a setting is listed (`every_place_of_a_program_that_writes_a_project_file_is_listed`).
Opening a project is no step and is not looked at. Writing one over a file that exists could bring an earlier state back, which no
step shows: over MCP a project is written over no other file than that of the project open from there (`Session::may_replace`:
`save_project`, `convert_project`, `new_project`, `archive_project`, `extract_subproject`, the vault tools). When that file
changed since it was opened, the save ends with `changed_elsewhere`, as for everybody; with `overwrite_changed` it is written
over only when `settle_file` finds nothing to judge between it and the open project (`Session::may_overwrite`). `repair_project` puts back over MCP only files that come back as last saved. On the command line
scripts do both as before; an agent with a shell can, too. The output of a tool (`write_output`) is never written over a
project or the own files of a project folder, whoever asks.

**Person or program.** A step carries where it came from (`engine::Origin`):

| Way in | Taken as |
| --- | --- |
| The editor: a click, a typed value, a built-in command | A person |
| The editor: a command of an external or WASM plugin, a stored script | A program |
| An event handler of a plugin or script | A program |
| The assistant of the editor, agents at its MCP endpoint, the MCP server of the command line, `run_code` there | A program |
| The command line at a terminal (input and error output both) | A program that asks: it names what is signed, and the person answers `yes`. The name signed with is that of the settings of the computer, not a parameter |
| The command line without a terminal (a script, a pipe, a scheduled run) | A program |
| Another editor on a shared folder or a project server | As it was taken where the step was made; the receiving side cannot check it |

**What cannot be told apart.** The question at the terminal protects against accidents and ordinary agents: an agent with a
terminal of its own can answer it like a person. So can a program signed in at the project server, whose web page takes every
request as its user's. An agent that controls the mouse and keyboard of the editor is the person for the program. Whoever may
write the files of a project can change them without any command. The gate keeps an agent from completing a sign-off by
the ordinary commands; it is no protection against somebody who controls the computer.

Library files (check schemes) another program changed while the project is open, and a master library the project follows, are
read as they are and recorded as "library files" (`signoff::Way::Files`): nobody knows who wrote them, and a refusal would leave
the file and the project apart. A scheme changed while the project was closed, of General or of another standard, is found by the history of the folder
(`store::history::schemes_changed_outside`) and named in the Revisions pane and in the question at the terminal. A new scheme file without a
revision is not named: the schemes of a folder just made have none either. A safety check it switches off is shown like any other.

**Always left to a person,** whatever the setting below says:

- a revision released, a released one changed or deleted, an approval given or changed, the approvers, the pages of a
  revision under review, the revision index of the project once something is released;
- released pages unlocked without a revision that takes the changes, and a protection taken off;
- a finding of a safety check accepted (`signoff::SAFETY_CHECKS`: functional safety, short circuit, the ratings of busbars
  and of the assembly; the check of the SCCR joins them when there is one);
- in the inspection report the inspector, the tester, the signature, the limits and every answer that is a verdict
  (OK, Not OK, Not applicable), any change of a signed report, and a measured value under a tester or a verdict (an empty one
  is filled in);
- a revision with approvals of its round changed, or submitted under approvals given before; the approval texts of the title
  block (`project.approved_by`, `page.approved_by`, `page.approval_date`);
- the name of the person of the computer (`project.identity`), which signs at the terminal;
- the setting below. The record of what programs changed is written by the gate: what a program writes there is dropped.

A program prepares: it starts the next revision as a draft when something is released, fills in the measured values of
the inspection report, and suggests an acceptance or a check setting (`suggest_check_change`), which a person confirms
in the check settings of the editor (`decide_check_suggestion`).

A program does not undo or redo a step when that would bring back or remove one of these. A program does not take over a branch, or values of the journal,
that bring one either, even if a person signed it there: a person takes such a branch over. The editor lists the
sign-offs before the merge, with name and date, since the files of a branch may have been written by another program; which one
it does not tell, as the merge reads the two states and not the steps between them. The setting of the project that receives the branch
holds for what comes in, and its acceptances lapse as in a step. `merge_project_file` sees one file and no project, so
it is refused to agents over MCP; git calls it from the command line. An agent with a shell can run git or this command itself:
the refusal holds for MCP only. Bringing a branch up to date
with its project is not looked at: what it takes over stands in the project already.

**The setting** ([D-H11](../roadmap/decisions.md#d-h11)), `set_agent_check_policy`, says what programs may do to the check settings (checks switched on or off,
levels, types, schemes, trades, rule sets, also when the scheme in use comes from a standard of the project), to the required performance level of the safety functions and to findings of other checks they accept, always under their own name:

| Value | A program may |
| --- | --- |
| `all` (the default, also for a project without the setting) | Change all of them. Every change is recorded: what, when, by which program, the value before |
| `suggest_safety` | Change those of other checks, recorded; for the safety checks, a lower performance level, a safety function removed and the rule sets only suggest |
| `none` | Change none, only suggest |

A higher performance level or a new safety function is recorded with every value and never refused. Where a program may lower
a level or remove a safety function, the accepted findings of that function lapse, each recorded, and count again.

The setting does not cover the data the safety checks work with (`Electrical`, the declared ratings of an enclosure): entering it is the
work of a program, and any value can make a finding go. It is recorded value by value as safety data and never refused. Changes of part data (breaking
capacity, for example) are not recorded. A signed
inspection report keeps the verdicts and limits it was signed with (`Header::sealed`) and is shown out of date when the project gives others.

It is kept in the check settings of the project (`CheckSettings::agents`), so it travels with the project and its
templates and is shown in the check settings of the editor. The file format version stays: the fields are optional, and
a build that does not know them drops them when it saves, which gives the default again. The default is a deliberate exception beside
D-H1: switching a check off removes the finding, but accepts nothing. It relies on the person who releases reading the list. The Revisions pane always shows the setting in force, so
that a reset is seen, and beside the button that releases every safety check that is off or lowered now with the number of its findings,
whoever set it and whenever (`signoff::weak_checks`): a check stays off after a release, so the next one names it again. Below it lists what programs changed since
the last release, one line for each setting with its single changes, the safety checks first. The question at the terminal and the
prompt that starts the next revision show the same. The findings are
counted in a job, as that takes seconds on thousands of pages; until then the check is named without a number. Every record has an ID of its own,
so it stays listed after a change back, a save, a branch and a merge, until a release holds it.

## Operation events

Resolves [AG-28](coverage.md#ag-28-api-surface-events-extension-points-stored-scripts).

Anything that must react to a change, a plugin, an agent, a guest editor or a cache, subscribes to **events**. An event
is derived from the operation log, so there is no second source of truth.

| Field | Content |
| --- | --- |
| Sequence | The log sequence number of the committed group; events are ordered by it |
| Origin | Client, front end and command ([operations.md](operations.md#operations-and-history)); the event that triggered it, if any |
| Changes | Per (kind of change, object kind): object IDs and property IDs. Never values; a subscriber reads them from the snapshot at that sequence number |

- **Subscribe by filter:** kind of change (created, changed, moved, deleted), object kind, property IDs, an object
  set (a query as in [queries.md](queries.md#checks) scopes), client or front end. A subscriber never gets its own
  operations unless it asks.
- **After the commit,** never inside the writer thread or the transaction: an event is delivered when the group is
  stored, coalesced per transaction or batch, so a batch of 10,000 changes is one event with 10,000 IDs
  ([E-01-182](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md), [E-24-038](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md)).
- **Before removal** ([E-24-038](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md)): a plugin, in-process or external ([2.47](../roadmap/phase-2-object-model.md#2-47)), may register a check that runs
  when an operation that deletes objects is applied, and may reject it with a message, in the same place as the
  protection check ([properties.md](properties.md#validation-and-protection)). It sees the group, not a partly applied
  state, and has the same step budget as a format.
- **Delivery.** In-process plugins get a callback on the job pool. Guests and agents send `Subscribe` and receive
  `Event` messages in the session protocol ([collaboration.md](collaboration.md)); MCP shows them as updated
  resources. An external plugin is a process started per request ([plugins.md](../plugins.md#external-plugins)), so
  its events are batched into an `events` request: the host starts the process when a matching event has been waiting
  for the plugin's interval (declared in `describe`, at least one second).
- **No loops.** An operation made by a handler carries the event that caused it; a chain deeper than eight is stopped
  and logged. Delivery is at least once and ordered; a subscriber that was away asks for the events since its last
  sequence number, which the log answers.

## Extension tiers

Code that is not part of OpenECraft runs in one of three tiers
([ADR 0018](../adr/0018-extensions-and-code-mode.md), accepted 2026-12-24). All three call the command registry, so a command
written once is available to every tier. General features go into OpenECraft itself; the tiers are for what does not
belong upstream.

| Tier | For | Runs on | Trust |
| --- | --- | --- | --- |
| Process plugin (exists, [plugins.md](../plugins.md#external-plugins)) | Integrations that need the machine: other programs over .NET or COM, databases, ERP clients, vendor SDKs; existing tools in any language | Desktop, command line, MCP | The rights of the user |
| WASM plugin ([2.13](../roadmap/phase-2-object-model.md#2-13)) | Mods and shared extensions, report code steps, plugins in the web editor | Desktop and browser | Sandboxed: the capabilities it declares, no files or network |
| Code mode (exists as `run_code`, [2.50](../roadmap/phase-2-object-model.md#2-50), [below](#code-mode)) | Programs written and run at once, as one batch | Desktop, command line, MCP and browser | Sandboxed: the commands its caller may use, within budgets |

Formats stay declarative ([ADR 0007](../adr/0007-format-language.md)): a report that needs code names a registered step
of a process or WASM plugin, never inline script.

## Extension points

Every kind of extension is a registry entry of a plugin ([plugins.md](../plugins.md)) with a protocol and a version.
Front ends take them from the registry and never special-case a built-in one.

| Extension point | Exists | What a plugin gives | Protocol |
| --- | --- | --- | --- |
| Command | Yes | Name, typed parameters, effect; optional place in the ribbon or a navigator menu; optional `when`, a format expression over the selection and the user's rights that says whether it is enabled and checked ([E-24-156](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md), [E-24-052](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md), [E-23-120](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/23-ui.md)) | `describe`, `run` |
| Check | Yes | Findings with keys and the local or global flag ([queries.md](queries.md#checks)) | `describe`, `check` |
| Report | Yes | Report definition or a summary a format cannot express | `describe`, `report` |
| Exporter | Yes | A file from an object set and an export profile | `describe`, `export` |
| Importer | Yes | Proposed operations from a file with an import scheme ([storage.md](storage.md#interchange)); the converter pair of [E-24-158](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md) is an importer and an exporter | `describe`, `import` |
| Event subscription | New | Filter and interval | `events` |
| Function | New | A pure, costed function of the format language ([properties.md](properties.md#block-properties-and-formats)) | `describe`, `call` |
| Property editor | New | A declarative form (fields, choices, validation) for one property in the editor; a graphical editor is not available to external processes ([E-24-092](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24b-actions.md)) | `describe` |
| View | New | A view definition, ribbon tab or pane contributed as library items ([queries.md](queries.md#views)) | `describe` |
| Operation kind | New ([2.47](../roadmap/phase-2-object-model.md#2-47)) | Operations of the plugin's own kinds with their inverse for undo and redo, and their merge and conflict rules (planned: the inverse derived from the typed operations and the merge rules declared, so without `invert` and `merge`, [plan](../roadmap/plans/2-47-plugin-operations.md)) | `describe`, `apply`, `invert`, `merge` |

Plugins have the powers of built-in features ([D-R6](../roadmap/decisions.md#d-r6)): their own operation and record
kinds, undo and redo, merge rules and every hook, in-process and external alike. Until item 2.47 is merged, the engine
records what a plugin's command changes as typed operations ([P-3](../roadmap/decisions.md#p-3)), so undo, history
and sharing already work, with the built-in merge rules.

**Versions.** `api` in `plugin.json` is the lowest API version the plugin needs; the host advertises its version and
its extension points, as it advertises `project_features` today. Adding an optional field, method or extension point
is compatible and does not change `API_VERSION`; a plugin that declares an extension point the host does not know is
loaded with that part off and a message. A change that breaks a protocol raises `API_VERSION`, and the rules of
[versions.md](versions.md#schema-evolution-and-versions) apply to the library items a plugin ships. `docs/plugins.md`
is updated with every change, and the new `events`, `call` and `when` items need their entries there when built.

## Distribution, rollout, trust and compatibility

What process and WASM plugins get ([2.51](../roadmap/phase-2-object-model.md#2-51): built for process plugins, in the
editor and on the command line; [2.52](../roadmap/phase-2-object-model.md#2-52): not built yet). A code mode program is shared as a
[stored script](#stored-scripts) through the library instead.

- **Distribution.** Install from a folder, a URL or a Git repository (for example
  `openecraft-cli plugin install <repo>[/folder]`), with a version, an update check and uninstall, in the editor and on
  the command line. An index of public plugins can follow. Today the command line and the
  Plugins pane install process plugins and both load them at their start, without a question
  ([plugins.md](../plugins.md#install-update-and-uninstall)).
- **Company rollout.** A company plugin set (plugins and versions at the company settings level) that every
  workstation loads, so a team gets the same tools without installing them one by one.
- **Trust.** Before a plugin first loads, the editor shows its author and what it may do: a process plugin everything
  the user may, a WASM plugin the capabilities it declares. Plugins of the company set, or signed by a key the company
  trusts, load without the question.
- **Compatibility.** `plugin.json` names the highest `API_VERSION` the plugin supports (`api_max`) beside the lowest
  (`api`, see **Versions** above). A plugin outside the range is refused at load with a message that names the range, not
  at its first call ([plugins.md](../plugins.md#api-versions)).

## Stored scripts

A **script** is a library item (`scripts/`): a sequence of registered commands run as one batch
([E-24-001](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md), [E-24-004](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md)).

- **Content.** Typed parameters (the kinds of `openecraft_api::params`); steps, each a command name and its
  parameters as literals or format expressions over the script's parameters and earlier results; `if` on a format
  expression; `for_each` over an object set (always bounded by the project).
- **Registered as a command.** Saving a valid script adds the command `script_<name>`, so the ribbon, the command
  line and MCP get it with its parameters and help, with no front-end code. Validation at save checks that every
  command exists, parameters fit and expressions compile.
- **Runs as one batch:** one recompute, one undo step, a dry-run diff on request, the rights of the invoker (a script
  can call only commands that user may call), and the author field of its operations names the script.
- **Where it lives:** the user's profile, the project (travels with it) or a master library, at the override levels of
  [properties.md](properties.md#property-definitions); schemes of automated actions of a user are the user-level ones.
- **Code in a script runs only in the sandbox of code mode.** A script is either a list of steps (above) or a
  program saved from [code mode](#code-mode), which runs in its sandbox with the same limits. Programs that need
  more than the commands ([E-24-013](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md)), such as files,
  the network or a library of their own, are external or WASM plugins; a script may call their commands.

## Code mode

Agents work better when they write a short program that calls many commands than when they call one tool at a time
(programmatic tool calling, "code mode"): the project data stays in the engine, and only the result goes back to the
model. Code mode builds this on the command registry, so it adds no second API.

- **One tool, `run_code`,** for the command line, MCP, the editor's assistant and the editor's script pane. It takes a
  JavaScript program and returns its result and the changes it made. The ordinary tools stay for single actions and
  for clients without code.
- **A typed API generated from the registry.** Every command is a function (`project.setTerminal({strip, number,
  points})`) with its help text as a doc comment and its parameters typed from `openecraft_api::params`: kinds,
  allowed values, ranges and defaults, taken from the enums and the schema registry (2.6), never typed by hand.
  `find_tools` and `describe_tool` return these signatures, so an agent reads only the ones its task needs.
- **A sandbox inside the engine.** A JavaScript engine written in Rust that also builds for the browser (one engine;
  which one is the first decision of the item). The program sees only the commands: no files, no network, no clock
  beyond the job. A step budget, a memory limit and the job's cancel stop it ([Speed](speed.md#editing-speed)).
- **One batch.** The whole program is one batch ([2.18](../roadmap/phase-2-object-model.md#2-18)): one recompute,
  one undo step, the author field naming the program. On request it runs as a **dry run** and returns the diff as a
  proposal to accept, like an import.
- **Asked once, then beside the window.** The editor asks before each program; the commands in it then run without
  further questions. In the desktop editor it runs on a copy of the project on another thread; the status bar shows it
  with *Pause program* and *Stop program*, and its result is one undo step
  ([ADR 0018](../adr/0018-extensions-and-code-mode.md#consequences)).
- **Rights per command.** Each command inside the program is checked as if it were called alone: the invoker's
  rights per operation ([4.11](../roadmap/phase-4-parity/README.md#4-11), built) and the tool allowlist of the MCP server.
  Code mode never widens what its caller may do.
- **From one run to company automation.** A program the user accepts can be saved as a stored script, registered as
  a command and shared through the library like any other script.

EPLAN's scripting runs C# inside the program with the rights of the program
([E-24-013](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md)). Here a program
uses exactly the commands its caller may use, is one undo step, can be previewed first, and runs the same in the
editor, the command line, MCP and the browser.
