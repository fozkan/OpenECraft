# Plan 3.12: Branches with review and merge

Roadmap item [3.12](../phase-3-project-file.md#3-12) (branches with review and merge; agents work on branches: in the
editor a branch is an operation journal applied to a copy; in git the merge driver merges by line and record). Needs
2.3 (typed operations), 3.2 (stores), 3.25a (readable split files) and 3.26 (operation journal), all merged. Items
that need it: 3.29 (git in the editor), 3.31 (merge analysis) and, through them, the agent and review items of
phases 5 and 6. Claimed by lane C in #1244. Cited code is `master` at `063905c57`.

## Goal and done-when

1. **A branch of the open project.** The editor, the command line and MCP create a named branch of the open project,
   switch to it and back, list and discard branches. Edits on a branch change the branch only; main stays as it was
   (PR 1, PR 2).
2. **Review.** The changes of a branch against the point it started from are shown object by object and property by
   property (the Compare pane's records), and the merge is previewed with its conflicts before anything changes
   (PR 2, PR 3).
3. **Merge.** Merging a branch applies its changes to main as one undo step, also when main changed since the branch
   started; a value both sides changed differently is a conflict that is reported, and the merge is then refused
   unless the user takes one side per conflict (PR 1 to PR 3).
4. **Agents on branches.** An MCP session can be confined to a branch: it edits only that branch and cannot merge;
   the user reviews and merges (PR 2, PR 3).
5. **Git branches.** Two git branches of a project folder that changed different objects of one page merge without a
   conflict through the merge driver, which the command line now registers (`setup_git`); a value changed on both
   is reported. Tested with a real git repository (PR 4).

## Current state (`master`)

- **Three-way merge of files** `crates/openecraft-core/src/storage/merge.rs`: `merge_file` (117) merges one file of a
  project folder by record and field, `merge_files` (731) a whole file set in memory as git with the driver would;
  conflicts are strings `<file>: <place>` and the file keeps ours. 67 tests in `storage/merge/tests.rs`.
- **Project and files** `crates/openecraft-core/src/storage.rs`: `split` (375) writes a project as its canonical
  files, `join` (864) reads them back. Together with `merge_files` this is a three-way merge of two projects.
- **The git driver** is the tool `merge_project_file` (`cli/src/tools/management.rs:124`, 636). Nothing registers it:
  `docs/command-line.md` tells the user to run `git config merge.openecraft.*` by hand. `.gitattributes` is written
  by every save (`store/layout.rs:50`).
- **Comparison** `crates/openecraft-core/src/compare/changes.rs`: `changes(a, b)` (67) lists `ObjectChange`s by id
  with their properties; the Compare pane shows them.
- **Journal** (3.26) `journal/` holds the unfolded operations of the main working copy, local and not in git; replay
  merges per value (`engine::replay`). There is no branch anywhere in the code: no type, no command, no folder.
- **Agents** edit the open project through the MCP server of the command line or the editor's endpoint
  (`openecraft-assistant`); approvals are per tool. Rights per command (4.11, #1240) can refuse changes.

## Decisions (made here, open to the maintainer)

- **One set of merge rules for both kinds.** A branch of the editor merges by the same rules as git with the driver:
  `join(merge_files(split(base), split(main), split(branch)))`. No second merge algorithm, and the 67 tests of the
  driver cover the editor's merge too. The journal's per-value replay stays for its own job (foreign changes on
  open).
- **A branch is a base and its operations.** `branches/<name>/` in the project folder holds `base.oecz` (the project
  when the branch started, as an archive) and `ops.jsonl` (the branch's transactions as journal lines). The branch
  project is the base with its operations applied. `branches/` is local working state like `journal/`: it is added to
  the `.gitignore` the save writes; branches to share are git branches. A project that is not a folder keeps its
  branches in memory for the session.
  - *shortcut:* the base is a whole archive; when branches of large projects are common, the base becomes the
    history position (3.15) and is rebuilt by replay.
- **Switching** replaces the open project with the branch project (as an open does) after main is folded; the title
  bar and the status bar name the branch. Undo on a branch undoes the branch's steps.
- **Conflicts get a type.** `branch::Conflict { file, place, ours, theirs }` instead of strings, from a variant of
  `merge_files` that keeps both values; the existing string list stays for the driver. Taking a side per conflict is a
  list of choices passed to the merge.
- **Rights.** Merging needs *Edit project data* and *Edit pages* (4.11); creating and editing a branch needs only what
  its edits need. An MCP session started with `OPENECRAFT_MCP_BRANCH=<name>` (or `--branch`) works on that branch and
  has no merge tool.

## As built (where the pull requests differ from the text below)

- **Ids.** Master gives devices and cables ids that the journal and the merge go by. A branch therefore gives its ids
  from a block of the counter that the project and the other branches leave free (`ids.json` beside `base.oecz` and
  `ops.jsonl`); a merge that would use an id twice, or that has two devices of one name made on both sides, is refused.
- **A side per file**, not per value: `Conflict { file, place }`, `--take <file>=ours|theirs`. A side per value needs
  the driver to report both values and is a follow-up.
- **`ops.jsonl`** holds the operations from the base to the branch, not transactions: undo does not go on across a
  switch. A branch another program changed meanwhile is not written over.
- **Only project folders** have branches; none are kept in memory for other projects. `--branch` is left out:
  `OPENECRAFT_MCP_BRANCH` keeps an agent on a branch, without the tools that write project files past it.
- **`branch_diff`** is called `branch_changes`; the editor has one command, the pane *Project branches*.
- **The start stays after a merge**, unlike in git, so that an undo of the merge takes nothing from the branch. A branch
  remembers that it was merged; a second merge, which brings back what the project took back since, is asked about. An
  update (`branch_update`, plan 2.39 PR 6) makes the project as it is the start of the branch, and is
  therefore refused while the project may hold what a merge brought from the branch.
- **A renumbering on one side merges.** What the other side did meanwhile to a renamed device under its old name refuses
  the merge.
- **Not built:** the editor's MCP endpoint starts no agent on a new branch.
- **`setup_git`** takes another program than the running one only on the command line, not from an agent.

## Steps (each pull request buildable and tested, in the editor, command line and MCP, in four languages)

**PR 1 (M). Branch model and merge in core.** `openecraft_core::branch`: `Branch { name, base, ops }`, `fork`,
`project()` (base with ops applied), `diff()` (`compare::changes(base, branch)`), `merge(main, &branch, choices) ->
Result<Merged, Vec<Conflict>>` through `split` / `merge_files` / `join`; typed conflicts (`merge_files_typed`);
reading and writing `branches/<name>/`; `.gitignore` gains `/branches/`. Tests: a branch and main change different
symbols of one page and merge clean; the same property changed both ways is a conflict; a choice resolves it; a
deleted object changed on the other side is a conflict; a branch of an unchanged main merges as its own ops.

**PR 2 (M). Commands of the command line and MCP.** Tools in `cli/src/tools/branches.rs` (they need the session and
the folder): `branch_create`, `branch_list`, `branch_switch`, `branch_diff` (records of the review),
`branch_merge` (`--dry_run` previews the conflicts, `--take ours|theirs:<place>,…`), `branch_discard`; the MCP server
offers them; `OPENECRAFT_MCP_BRANCH` / `--branch` confines a session to a branch without `branch_merge`.
Help texts, `docs/command-line.md` and translations.

**PR 3 (M). The editor.** Commands in `openecraft-shell` (`branch_new`, `branch_switch`, `branch_merge`,
`branch_discard`) with places in the ribbon (tab Project) and a pane `Branches` (list with the changes per branch,
review in the Compare pane's records, merge with the conflict list and a side per conflict). The editor's MCP
endpoint can start an agent on a new branch. Texts in four languages, `docs/features/` and translations.

**PR 4 (S). Git branches.** Tool `setup_git` registers the merge driver (`git config merge.openecraft.name` and
`.driver`) and `core.longpaths` for the project folder's repository; the editor offers it when the folder is in a git
work tree (3.29 builds the rest of git in the editor). Test: a real repository, two branches that move different
symbols of one page merge without conflict through the driver; two that change the same property stop with the
driver's report.

## Order and parallelism

PR 1 first; PR 2 and PR 4 in parallel after it; PR 3 after PR 2. 3.29 and 3.31 build on PR 1 (typed conflicts) and
PR 4 (driver set up).

## Open questions for the maintainer

- Should branches of the editor be committed (shared through git as `branches/`) instead of local? This plan keeps
  them local so that git branches stay the one way to share.
- Is a whole-archive base acceptable until 3.15 gives history positions?
