# Plan 2.23: Project options stay on their page

Roadmap item [2.23](../phase-2-object-model.md#2-23) (M, needs [2.3](../phase-2-object-model.md#2-3)). Issue
[#1443](https://github.com/nilres/OpenECraft/issues/1443). Decided in [D-AG05](../decisions.md#d-ag05) on 2026-12-22,
option A: the content of a switched-off option stays on its page, one shared filter leaves it out of the netlist, checks,
reports and exports, a conventions test fails code that reads around the filter, and the editor can show the content faint
or hide it. Gap: [AG-05](../../architecture/coverage.md#ag-05-options-variants-macros-with-value-sets-and-placeholders-adr).

Written by lane A. Cited code is `master` at `2b060bb00`.

## Done-when

1. Switching an option shows or hides its objects in drawings and reports (the roadmap row), covered by tests.
2. While the option is off, its content is on its page: it moves, is copied and is deleted with the page, the editor can
   show it and a search can find it.
3. A project of an older version loses nothing, also where the page of the content is gone.
4. A project without a switched-off option is as fast as before, and its files stay byte for byte.

## What exists today

`openecraft-model`, `options.rs` and `model/options.rs`:

- `ModelOption` has a name, a description, a condition on the configurator options, the flag `active` and its `members`, the
  IDs of pages and page items. An object belongs to one option at most.
- `set_active(false)` takes the members out of the pages into `ModelOption::parked`, each with its page, its position and,
  for a page, the order of all pages. `set_active(true)` puts them back. Every reader of the pages is right without knowing
  about options.
- About twenty places walk `parked` as well: IDs, device names, structure identifiers, terminal order, `verify`, forms, title
  blocks, transfer, subprojects, the format.
- Commands: `list_`, `define_`, `remove_`, `assign_`, `unassign_`, `set_` and `apply_model_option(s)`.

**The gaps.** The content is not with its page. Deleting the page leaves it behind, and switching the option on then drops it
without a word (`put_back`). The editor cannot show it, a search does not see it.

## Design decisions

1. **Each page keeps its switched-off items in a list of its own**, `Page::switched_off`: item and position in its list. The
   ordinary lists (`symbols`, `wires`, …) hold what is in effect.

   *Why not one list with a flag on each object:* 2,500 places outside the tests read `pages` and 2,100 read the item lists.
   Each would need the filter, and one forgotten place prints a switched-off motor in the parts list. The analysis also names
   objects by their position (`page`, `sym`), so a filtered copy of the project would make commands write to the wrong object.
   With two lists a reader that knows nothing about options is right.
2. **A switched-off page keeps its content and leaves the list of pages** for one list, `ModelOptions::switched_off_pages`,
   with its place in the order. It would otherwise be printed, counted and numbered by each reader that was forgotten.
3. **One filter, `options::settle`.** It moves content between the two lists so that they agree with the options: members of
   an inactive option are off, everything else is on. It runs when a project is opened, when an option is switched, assigned
   or removed, and after a merge. It is computed from the members and may run at any time, so a file, a merge or a replayed
   journal that disagrees is put right and not lost.
4. **The guard.** The fields are private. Switched-off content is reached only through `switched_off…` functions, and a
   conventions test lists the files that may call them, each with its reason. A new caller fails the test until it is
   listed. Netlist, checks, reports and exporters are not on the list.
5. **Content without a page is kept**, in `ModelOptions::lost`. `verify` names it with its option and kind. It goes back when
   its page returns (an undo). It no longer comes up: a deleted page takes its switched-off content along, and undo
   brings both back.
6. **Items that follow others stay as they are:** the hidden point of a wire number goes with its wire; a region cannot belong
   to an option.

## Behaviour

| Area | What happens |
| --- | --- |
| Undo | Switching is one step. An item changes its page (`Update` of the page), a page is deleted or created, the flag is in `model_options`. No new operation in PR 1. |
| Operation journal | New lines replay as they are. A line of an older version may hold `model_options` with parked content: the replay takes only what the line parked or put back, then `settle` runs. |
| Copies | Copying or transferring a page takes its switched-off items along with new IDs. The target gets the option, as today. Copied single items are only those in effect. |
| Subprojects, project copy | Switched-off content goes with its page. Today's refusal of a subproject whose pages have parked content is not needed any more (PR 3). |
| Revisions | The comparison looks at what is in effect. A converted project gets no revision marks. |
| Merge in git | An option switched on one side and an item of it changed on the other is a conflict of that item. Different pages merge. |
| Project server | The list is part of the page, the flag part of the project data. If a user switches an option without holding all pages, the other pages follow through `settle` when the server merges. |
| Interchange, external plugins | Exporters get what is in effect. The project JSON for a plugin holds `switched_off` on the page; a plugin returns it as it got it ([plugins.md](../../plugins.md)). |
| Older versions | A project with switched-off content is written in `NEWEST_FORMAT`; 0.1.7 refuses it with its message. Every other project keeps its format. |

## Conversion

`ModelOption::parked` is read and never written. On open, before anything else looks at the pages:

1. Parked pages go to `switched_off_pages` with their order (older files: with the page before them).
2. Parked items go to their page, in the list of pages or switched off. If that page is gone, they go to `lost`.
3. The projects kept in revisions and baselines are converted the same way.
4. An item that is on its page already is not doubled: an equal one is dropped, a different one goes to `lost` with a new ID.

The first save after it writes every file, because the pages now hold what the index held
(`storage::pages_stale`). The conversion is a pure function of the file.

## Speed

- Nothing switched off: one empty list per page (24 bytes), one test per page in `settle` when the project has options, none
  without. Files do not change.
- Switching costs the pages it touches, not the project. Undo keeps two copies of each touched page. For an option with
  items on 500 pages that is large; PR 4 replaces it by an operation that names the option.
- The analysis after a switch computes only the touched pages again (`Input::Page`).

## Pull requests

### PR 1: Model, conversion and filter (M)

- `Page::switched_off`, `switched_off_pages`, `lost`, `options::settle`, the conversion, the replay of old lines. All walkers of
  `parked` moved over. `verify` reports lost content. The guard test.
- The editor behaves as today: switched-off content is hidden.
- Done when: for a mix of switched-off pages and items that lie before others, every check, report and exporter gives the
  same as a project from which these objects were deleted; a project with parked content of each kind converts without
  loss, also with its page gone; switching on gives the project from before; undo, redo and a replay do too.

### PR 2: Faint or hidden in the editor (M)

- A choice in View, *Switched-off options: hidden, faint*, stored for the user, not the project. Faint content is drawn on its page
  and is not printed. Switched-off pages stand faint at their place in the navigator and open read-only.
- A click on faint content names its option and offers to switch it on. It is not edited while it is off.
- Done when: a harness test sees a motor of a switched-off option faint, hidden after the choice, and absent in the PDF both
  times.

### PR 3: Search, lists and lost content (S)

- `find` finds switched-off content on request (`switched_off`) and names the option. `list_model_options` gives the
  members with page and kind.
- `restore_lost_content` puts lost content on a page the user names. Subprojects take switched-off content along.
- Done when: a search finds a text on a switched-off option only when asked, and lost content comes back on another page.

### PR 4: Switching as one operation (S)

- `TypedOp::SwitchOption { option, before, after }`, applied by `settle`. The undo step and the journal line name the option
  and hold no page.
- Done when: switching an option with items on 500 pages writes a journal line below 1 kB, and undo and replay give the
  same project as PR 1.

### PR 5: Every kind of page object (S)

- Structure boxes, macro boxes and reference drawings can belong to an option. Today `assign_model_option` accepts a structure
  box, but it stays on.
- Done when: an area selected with all it holds is gone after switching, except for its regions.

PR 2, PR 3 and PR 5 need PR 1 only. PR 4 comes last if PR 5 is being built, since both change `settle`.

## Not in this item

The row of 2.23 asks for options that switch their content. The structure above them is
[F12.6](../phase-4-parity/12-macros.md#f12-6), report tables of options are [F12.7](../phase-4-parity/12-macros.md#f12-7).

| Work | Where | What this form leaves ready |
| --- | --- | --- |
| Groups with one active option | F12.6 | A group name on `ModelOption`; switching one on switches the others off, then `settle` |
| Sections between an option and its members | F12.6 | Named sets of members; the members of an option are the union. Pages do not change |
| Deleting the content of an inactive option | F12.6 | `switched_off…` finds it, the deletion is an ordinary edit |
| Navigator pane for options, descriptions in several languages | F12.6 | – |
| Report tables of options and members | F12.7 | The list of PR 3 |
| Value sets and placeholders | [2.48](../phase-2-object-model.md#2-48), [2.49](../phase-2-object-model.md#2-49) | Decided apart in [ADR 0017](../../adr/0017-macros-as-component-classes.md) |

## Assumptions

Open for the maintainer. The pull requests take the recommended answer.

1. **Is a list on the page "on the page"?** Example: the motor `-M3` of the option *Heating* is off. The file of page 12 holds it
   under `switched_off`, not among the symbols. Recommended: yes; no reader can print it by mistake.
2. **May a switched-off page stand outside the list of pages?** Example: page 12 belongs to *Heating*. While it is off, the file
   has it in the list of switched-off pages, and the editor shows it faint between 11 and 13. Recommended: yes.
3. **What happens to switched-off content when its page is deleted?** Example: page 12 is deleted while `-M3` is off.
   Recommended: it goes with the page, and undo brings both back. Today it stays behind and is lost later.
4. **What happens to content whose page went earlier?** Example: a project from 0.1.7 holds a parked lamp of a page deleted in
   May. Recommended: it is kept and `verify` names it. It does not come back by itself on another page.
5. **Is switched-off content renamed along?** Example: `-K1` becomes `-K7` while a contact of it is off. Recommended: yes, as
   today, so that it fits when it is switched on.
6. **Is the display a setting of the user?** Example: one user shows options faint, the other hides them, in the same project.
   Recommended: yes.
